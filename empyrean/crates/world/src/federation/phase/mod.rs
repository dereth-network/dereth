//! Not ACE (V-phasing): phasing. Where the operator turns it on (`[federation] phasing`), the
//! characters of other phasing worlds who stand where this world's players stand are shown here as
//! **phantoms**, at their own place in this world, moving and animating as their characters do but
//! untouchable; and this world's characters are shown in theirs
//! (`docs/network/02-link-protocol.md` section 11, `03-world-behaviour.md` section 11).
//!
//! **This world's characters** ([`local`]). The hub says which blocks other worlds watch
//! (`phase.watched`). Of each character standing in one, it is told how the character looks
//! (`phase.look`, `phase.details`, `phase.held`), where it stands and how it moves (`phase.state`)
//! and what it says there (`phase.say`), each as it changes and at the protocol's pace
//! ([`outbox`]); one that is seen there no more is gone (`phase.gone`). One test decides whether a
//! character is seen elsewhere, for all of these.
//!
//! **Other worlds' characters** ([`receive`]). The world tells the hub which blocks its players see
//! (`phase.view`, [`sight`]), and is handed the characters standing there. A phantom is no object of
//! the world: it never enters physics or the object maps, nothing can collide with it, attack it or
//! target it, and it is never saved. It is kept in memory ([`phantom`]) and sent to each player whose
//! sight takes in its place, at most [`PhasingSettings::most`] of them, as a player is sent
//! ([`wire`]): created under its character's stand-in id and address, ethereal and not attackable,
//! then its places and motions as its states come, in this world's own command numbering. Where it
//! stands is worked out from what this world has there ([`ground`]). Each new place is measured from
//! where the clients have it, its last place carried on by the motion they play ([`motion`]): a
//! moving phantom is corrected only when it strays, one that stops slides, one standing still is
//! walked a few steps ahead, and it is put there at once when it is farther. What it wears and plays
//! is what this world's files have ([`shown`]).
//!
//! **The world comes first.** Every way in here is guarded ([`safely`]): a fault in phasing is
//! logged, takes the phantoms down and pauses phasing, and never reaches the world's own work or the
//! rest of the network.

mod describe;
mod examine;
mod ground;
mod local;
mod motion;
mod outbox;
mod phantom;
mod receive;
mod shown;
mod sight;
mod wire;

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

use dereth_network_protocol::limits::Bucket;
use dereth_network_protocol::phase::{PhaseMessage, Speech, VIEW_EVERY_SECS};
use empyrean_entity::ObjectGuid;

use super::{blocks, commands, enabled, now, own_address, stand_in_shown, tell_player};
use crate::managers::player_manager;
use crate::network::game_messages::game_message::GameMessage;
use crate::network::motion::movement_data::MovementData;
use crate::World;

pub use motion::{heading_of, rotation_of};
pub use shown::{PLAIN_MOTION_TABLE, PLAIN_SETUP};

/// How often each character is looked over, and its player's sight brought up to date, in seconds.
pub const POLL_SECS: f64 = 0.25;

/// A phantom nothing has been heard of for this long, in seconds, is forgotten. The hub says which
/// characters are gone; this is for a hub that did not.
pub const FORGET_SECS: f64 = 60.0;

/// How often phantoms are looked over for that, and their ids marked as used, in seconds.
const SWEEP_SECS: f64 = 5.0;

/// How long phasing pauses after a fault, in seconds; and the faults, within how many seconds, that
/// stop it until the server starts again.
const PAUSE_SECS: f64 = 10.0;
const MOST_FAULTS: usize = 3;
const FAULTS_WITHIN_SECS: f64 = 3_600.0;

/// What a player who reaches for a phantom is told.
pub const ON_ANOTHER_WORLD: &str = "That player is on another world.";

/// The first line of the text an examined phantom shows.
pub const EXAMINE_TEXT: &str = "This player is on another world.";

/// What starts the second line of that text, before its world's name.
pub const EXAMINE_WORLD: &str = "World: ";

/// The operator's phasing settings (`[federation] phasing`, `phasing_translucency`,
/// `phasing_radar_color`, `phasing_most`, `phasing_off_blocks`).
#[derive(Debug, Clone, PartialEq)]
pub struct PhasingSettings {
    /// The world phases.
    pub on: bool,
    /// How translucent a phantom is drawn: 0, solid, to 1, unseen.
    pub translucency: f32,
    /// A phantom's radar color, one of the radar's ten (1 to 10).
    pub radar_color: u8,
    /// The most phantoms one player is shown at once, the nearest first.
    pub most: usize,
    /// Blocks kept out of phasing: a character standing in one neither sees nor is seen.
    pub off_blocks: BTreeSet<u16>,
    /// What is wrong with the settings, when phasing cannot be served with them: it stays off.
    pub wrong: Option<String>,
}

impl Default for PhasingSettings {
    fn default() -> Self {
        Self {
            on: false,
            translucency: 0.0,
            radar_color: 7,
            most: 30,
            off_blocks: BTreeSet::new(),
            wrong: None,
        }
    }
}

/// Phasing's state, in memory only.
#[derive(Debug, Default)]
pub struct Phasing {
    /// The blocks other worlds see their phantoms in, as the hub last said, and those worlds.
    watched: BTreeSet<u16>,
    worlds: Vec<String>,
    /// This world's own characters, and what waits to go to the hub of them.
    locals: local::Locals,
    out: outbox::Outbox,
    view: View,
    /// Other worlds' characters, and what each local player's client holds of them, by the player's
    /// character id.
    phantoms: phantom::Phantoms,
    seen: HashMap<u32, sight::Sight>,
    round: Round,
    /// The states taken from the hub, the lines heard of each other world, and the new names each
    /// brings, at their paces; and when the log may next say that a world brings too many.
    taken: Option<Bucket>,
    says: HashMap<String, Bucket>,
    names: HashMap<String, Bucket>,
    names_log_at: f64,
    /// When the log may next say that the world holds as many phantoms as it may, and that its
    /// players see more blocks than the hub takes.
    full_log_at: f64,
    view_log_at: f64,
    /// The worlds it phases with as the log last said, and when it may next say so.
    worlds_logged: Vec<String>,
    worlds_log_at: f64,
    files: shown::Files,
    look_down: ground::LookDown,
    /// When a phantom next has something due, and when they are next looked over.
    wake: f64,
    sweep_at: f64,
    faults: Faults,
}

/// What the hub was last told this world sees (`phase.view`).
#[derive(Debug, Default)]
struct View {
    sent: Option<(Vec<u16>, Vec<String>)>,
    sent_at: f64,
    /// When it is next worked out.
    look_at: f64,
    /// Phasing stopped since it went, though the link stays up: the hub is still to be told, before
    /// it is told anything else.
    off_owed: bool,
}

impl View {
    /// Phasing stops: what the hub was told holds no more.
    fn stops(&mut self) {
        self.off_owed |= self.sent.take().is_some();
    }
}

/// Whose turn it is: the players online, a few in each pass of the world, so that each has its turn
/// every [`POLL_SECS`] and no pass has them all.
#[derive(Debug, Default)]
struct Round {
    /// Those online when the round began, and those of them who still wait for their turn in it.
    all: usize,
    waiting: Vec<ObjectGuid>,
    /// Turns owed, a part of one kept for the next pass.
    owed: f64,
    at: f64,
}

impl Round {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )] // as many turns as there are players, at most
    fn turns(&mut self, t: f64, online: impl FnOnce() -> Vec<ObjectGuid>) -> Vec<ObjectGuid> {
        let elapsed = (t - self.at).clamp(0.0, POLL_SECS);
        self.at = t;
        if self.waiting.is_empty() {
            self.waiting = online();
            // The same order each time, so that everybody's turns come evenly.
            self.waiting.sort_unstable_by_key(|p| p.full());
            self.all = self.waiting.len();
        }
        let all = self.all as f64;
        self.owed = (self.owed + all * elapsed / POLL_SECS).min(all);
        let turns = (self.owed as usize).min(self.waiting.len());
        self.owed -= turns as f64;
        self.waiting.split_off(self.waiting.len() - turns)
    }
}

/// The faults phasing has had.
#[derive(Debug, Default)]
struct Faults {
    at: Vec<f64>,
    paused_until: Option<f64>,
    stopped: bool,
}

impl Phasing {
    /// How many phantoms the world holds.
    #[must_use]
    pub fn phantom_count(&self) -> usize {
        self.phantoms.len()
    }

    /// The stand-in ids of the phantoms a local character's client holds, in their order.
    #[must_use]
    pub fn shown_to(&self, character: u32) -> Vec<u32> {
        let held = self.seen.get(&character).into_iter();
        let mut ids: Vec<u32> = held
            .flat_map(sight::Sight::slots)
            .filter_map(|slot| Some(self.phantoms.get(slot)?.body.id?.0))
            .collect();
        ids.sort_unstable();
        ids
    }

    /// The worlds the hub says this one phases with now, by their slugs.
    #[must_use]
    pub fn worlds(&self) -> &[String] {
        &self.worlds
    }

    /// How many of this world's characters are seen in other worlds now.
    #[must_use]
    pub fn seen_elsewhere(&self) -> usize {
        self.locals.told()
    }

    /// How many characters of each other world stand where this world's players do, by its slug.
    #[must_use]
    pub fn phantoms_by_world(&self) -> BTreeMap<String, usize> {
        let mut by_world = BTreeMap::new();
        for (_, p) in self.phantoms.iter() {
            *by_world.entry(p.who.world().to_owned()).or_default() += 1;
        }
        by_world
    }

    /// Whether nothing of phasing is kept.
    fn idle(&self) -> bool {
        self.phantoms.is_empty()
            && self.watched.is_empty()
            && self.locals.is_empty()
            && self.view.sent.is_none()
    }
}

// ---- whether the world phases --------------------------------------------------------------------

/// How phasing stands in this world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    On,
    /// The network is off for this world.
    NoNetwork,
    /// The settings do not turn it on.
    Off,
    /// The settings turn it on but cannot be served, and why.
    Wrong(String),
    /// Its operator switched it off (`/dn admin phase off`).
    SwitchedOff,
    /// It stopped after a fault, and goes on in a moment.
    Paused,
    /// It stopped after faults, until the server starts again or its operator switches it on.
    Stopped,
}

/// How phasing stands in this world, and why when it is not on.
#[must_use]
pub fn standing(w: &World) -> Standing {
    let settings = &w.federation.settings.phasing;
    let faults = &w.federation.phase.faults;
    if !enabled(w) {
        Standing::NoNetwork
    } else if !settings.on {
        Standing::Off
    } else if let Some(wrong) = &settings.wrong {
        Standing::Wrong(wrong.clone())
    } else if w.federation.store.phasing_off {
        Standing::SwitchedOff
    } else if faults.stopped {
        Standing::Stopped
    } else if faults.paused_until.is_some_and(|until| now(w) < until) {
        Standing::Paused
    } else {
        Standing::On
    }
}

/// Why other worlds don't see a character of this world that takes part in phasing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSeen {
    /// It stands in a block the operator keeps out of phasing, or in a cell the game fences for a
    /// house.
    KeptOut,
    /// Its own world shows it to nobody: cloaked, invisible, hidden or undrawn.
    Hidden,
    /// It appears offline.
    Offline,
}

/// Why other worlds don't see `player` where it stands, if they don't ([`NotSeen`]).
pub fn not_seen(w: &World, player: ObjectGuid) -> Option<NotSeen> {
    local::not_seen(w, player)
}

/// Whether this world phases.
#[must_use]
pub fn phases(w: &World) -> bool {
    let settings = &w.federation.settings.phasing;
    // Asked at every message the world broadcasts: a world that does not phase has its answer at
    // once.
    settings.on && standing(w) == Standing::On
}

/// Its operator switches phasing off, or on again: at once, and kept across restarts. Its faults
/// are counted afresh.
pub fn switch(w: &mut World, on: bool) {
    if w.federation.store.phasing_off == on {
        w.federation.store.phasing_off = !on;
        w.federation.dirty = true;
    }
    w.federation.phase.faults = Faults::default();
    tick(w);
}

// ---- guarding the world --------------------------------------------------------------------------

/// Does `f`, a part of phasing (`doing`, for the log). A fault in it takes everything phasing holds
/// down and pauses phasing [`PAUSE_SECS`]; the third within an hour stops it.
fn safely<R: Default>(w: &mut World, doing: &str, f: impl FnOnce(&mut World) -> R) -> R {
    match catch_unwind(AssertUnwindSafe(|| f(w))) {
        Ok(r) => r,
        Err(fault) => {
            faulted(w, doing, fault.as_ref());
            R::default()
        }
    }
}

fn faulted(w: &mut World, doing: &str, fault: &(dyn Any + Send)) {
    let what = fault
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| fault.downcast_ref::<&str>().copied())
        .unwrap_or("no message");
    let t = now(w);
    let faults = &mut w.federation.phase.faults;
    faults.at.retain(|at| t - at < FAULTS_WITHIN_SECS);
    faults.at.push(t);
    faults.paused_until = Some(t + PAUSE_SECS);
    faults.stopped = faults.at.len() >= MOST_FAULTS;
    if faults.stopped {
        log::error!(
            "Dereth Network: phasing failed while {doing}: {what}. It is off now, after {MOST_FAULTS} faults within an hour: type `dn admin phase on` to turn it on again"
        );
    } else {
        log::error!(
            "Dereth Network: phasing failed while {doing}: {what}. It goes on in {PAUSE_SECS} seconds"
        );
    }
    if catch_unwind(AssertUnwindSafe(|| clear(w))).is_err() {
        // What was left is let go without another word to the clients. They still hold it, so what
        // they are sent next is newer than that.
        let mut ph = std::mem::take(&mut w.federation.phase);
        ph.view.stops();
        w.federation.phase = Phasing {
            phantoms: ph.phantoms.anew(),
            faults: ph.faults,
            view: ph.view,
            ..Phasing::default()
        };
    }
}

/// Works on the phantom in `slot`, which is given back whatever happens.
fn with<R>(
    w: &mut World,
    slot: usize,
    f: impl FnOnce(&mut World, &mut phantom::Phantom) -> R,
) -> Option<R> {
    let mut p = w.federation.phase.phantoms.take(slot)?;
    let done = catch_unwind(AssertUnwindSafe(|| f(w, &mut p)));
    w.federation.phase.phantoms.give_back(slot, p);
    match done {
        Ok(r) => Some(r),
        Err(fault) => resume_unwind(fault),
    }
}

/// Everything phasing holds goes: each phantom from every client, and what the hub was told is as
/// never told. While the world does not phase it hears nothing of its characters either, so what it
/// knew of them goes too.
fn clear(w: &mut World) {
    for slot in w.federation.phase.phantoms.slots(|_| true) {
        sight::remove(w, slot);
    }
    let on = phases(w);
    let ph = &mut w.federation.phase;
    ph.watched.clear();
    ph.worlds.clear();
    if on {
        ph.locals.untold();
    } else {
        ph.locals = local::Locals::default();
        ph.view.stops();
    }
    ph.out = outbox::Outbox::default();
    ph.taken = None;
}

/// Keeps the last `most` of `v`.
fn keep_latest<T>(v: &mut Vec<T>, most: usize) {
    let over = v.len().saturating_sub(most);
    v.drain(..over);
}

// ---- the link ------------------------------------------------------------------------------------

/// The link is welcomed: the view goes again, and the hub, which forgot this world's characters
/// when the link went, is told of them afresh.
pub(super) fn welcomed(w: &mut World) {
    link_down(w);
    if phases(w) {
        log::info!(
            "Dereth Network: phasing is on: players of other worlds are shown where they stand"
        );
    } else if standing(w) == Standing::SwitchedOff {
        log::info!("Dereth Network: phasing is switched off until dn admin phase on");
    }
}

/// The link went: every phantom goes from every client at once, and what the hub was told is
/// forgotten.
pub(super) fn link_down(w: &mut World) {
    w.federation.phase.view = View::default();
    safely(w, "the link changed", clear);
}

/// A world went offline: its phantoms go at once.
pub(super) fn world_gone(w: &mut World, slug: &str) {
    safely(w, "a world left", |w| {
        for slot in w.federation.phase.phantoms.slots(|p| p.who.world() == slug) {
            sight::remove(w, slot);
        }
    });
}

/// One of the phase messages from the hub, as it came: nothing to a world that does not phase.
pub(super) fn on_frame(w: &mut World, text: &str) {
    if !phases(w) {
        return;
    }
    match PhaseMessage::read(text) {
        Ok(read) => {
            if let Some(e) = read.left_out {
                log::debug!("Dereth Network: left out of a phase frame from the hub: {e}");
            }
            let t = now(w);
            safely(w, "taking a message", |w| {
                receive::on_message(w, t, read.message);
            });
        }
        Err(e) => log::debug!("Dereth Network: skipped a phase frame from the hub: {e}"),
    }
}

/// The phase frames to send at `t` over a link that is up and takes `room` bytes more: this world's
/// view after each welcome and as it changes, at most once a second, then what waits of its
/// characters. A world that phases no more though its link stays up says so once, also when it
/// phases again by now: it forgot what it was handed, and the hub hands it all anew.
pub(super) fn take(w: &mut World, t: f64, room: usize, out: &mut Vec<String>) {
    let on = phases(w);
    let view = &mut w.federation.phase.view;
    if !on {
        view.stops();
    }
    let mut room = room;
    if std::mem::take(&mut view.off_owed) {
        let (blocks, blocked) = (Vec::new(), Vec::new());
        let off = PhaseMessage::View {
            blocks,
            blocked,
            off: true,
        }
        .to_json();
        room = room.saturating_sub(off.len());
        out.push(off);
    }
    if !on || room == 0 {
        return;
    }
    let frames = safely(w, "telling the hub", |w| {
        let mut out = Vec::new();
        tell_view(w, t, &mut out);
        // What waits of its characters takes the room the view leaves.
        let room = room.saturating_sub(out.iter().map(String::len).sum());
        let rate = w.federation.limits.phase_per_world;
        w.federation.phase.out.take(t, rate, room, &mut out);
        out
    });
    out.extend(frames);
}

fn tell_view(w: &mut World, t: f64, out: &mut Vec<String>) {
    let view = &mut w.federation.phase.view;
    if t < view.look_at || (view.sent.is_some() && t - view.sent_at < VIEW_EVERY_SECS) {
        return;
    }
    view.look_at = t + POLL_SECS;
    let wanted = sight::view(w, t);
    let view = &mut w.federation.phase.view;
    if view.sent.as_ref() != Some(&wanted) {
        let (blocks, blocked) = wanted.clone();
        out.push(
            PhaseMessage::View {
                blocks,
                blocked,
                off: false,
            }
            .to_json(),
        );
        view.sent = Some(wanted);
        view.sent_at = t;
    }
}

// ---- in time -------------------------------------------------------------------------------------

/// The passage of time: each player has its turn every [`POLL_SECS`] (its character is told of, and
/// its sight brought up to date), what cannot wait for one goes, and phantoms nothing has been heard
/// of go.
pub(super) fn tick(w: &mut World) {
    if !phases(w) {
        if !w.federation.phase.idle() {
            safely(w, "stopping", clear);
        }
        return;
    }
    safely(w, "looking around", |w| {
        let t = now(w);
        w.federation.phase.locals.begin_pass();
        let mut round = std::mem::take(&mut w.federation.phase.round);
        let turns = round.turns(t, || player_manager::get_all_online(w));
        w.federation.phase.round = round;
        for player in turns {
            its_turn(w, t, player);
        }
        local::hurry(w, t);
        receive::wake(w, t);
        if t >= w.federation.phase.sweep_at {
            w.federation.phase.sweep_at = t + SWEEP_SECS;
            sweep(w, t);
        }
    });
}

fn its_turn(w: &mut World, t: f64, player: ObjectGuid) {
    local::look_over(w, t, player);
    sight::refresh(w, t, player);
}

/// Forgets the phantoms nothing has been heard of for [`FORGET_SECS`], keeps the ids of those held
/// in use, forgets the paces that have refilled, and says in the log what it held back.
fn sweep(w: &mut World, t: f64) {
    let silent = |p: &phantom::Phantom| t - p.heard >= FORGET_SECS;
    for slot in w.federation.phase.phantoms.slots(silent) {
        sight::remove(w, slot);
    }
    receive::log_worlds(w, t);
    let f = &mut w.federation;
    for (_, p) in f.phase.phantoms.iter() {
        // Only an id only phasing has given lives by being shown: a named one lives by its names.
        if let Some(id) = p.body.id.filter(|id| f.store.phantom_only.contains(&id.0)) {
            f.stand_ins_used.insert(id.0, t);
        }
    }
    f.phase.says.retain(|_, b| !b.full_at(t));
    f.phase.names.retain(|_, b| !b.full_at(t));
}

/// A character left the world: it is seen nowhere, and its client holds no phantom.
pub(super) fn left(w: &mut World, player: ObjectGuid) {
    safely(w, "a character left", |w| {
        local::forget(w, player.full());
        sight::forget(w, player.full());
    });
}

// ---- what happens to this world's characters -----------------------------------------------------

/// The world showed the players around a local character its motion (`Movement_SetObjectMovement`,
/// `0xF74C`).
pub fn showed(w: &mut World, player: ObjectGuid, data: &MovementData) {
    if phases(w) {
        safely(w, "a character moved", |w| local::showed(w, player, data));
    }
}

/// A local character jumped.
pub fn jumped(w: &mut World, player: ObjectGuid) {
    if phases(w) {
        safely(w, "a character jumped", |w| local::jumped(w, player));
    }
}

/// The place a local character's client says it left the ground from (`Movement_Jump`, `0xF61B`).
pub fn jumped_from(w: &mut World, player: ObjectGuid, from: &empyrean_entity::Position) {
    if phases(w) {
        safely(w, "a character jumped", |w| {
            local::jumped_from(w, player, from);
        });
    }
}

/// A local character's client said where it stands (`Movement_MoveToState`, `0xF61C`, or
/// `Movement_AutonomousPosition`, `0xF753`), and whether it stands on the ground.
pub fn reported(w: &mut World, player: ObjectGuid, at: &empyrean_entity::Position, contact: bool) {
    if phases(w) {
        safely(w, "a character said where it stands", |w| {
            local::reported(w, player, at, contact);
        });
    }
}

/// A local character was put somewhere (a portal, a recall, a teleport).
pub fn was_put(w: &mut World, player: ObjectGuid) {
    if phases(w) {
        safely(w, "a character was put elsewhere", |w| {
            local::was_put(w, player);
        });
    }
}

/// A local character's held items changed.
pub fn held_changed(w: &mut World, player: ObjectGuid) {
    if phases(w) {
        safely(w, "a character's hands changed", |w| {
            local::held_changed(w, player);
        });
    }
}

/// Messages the world broadcast to the players around an object.
pub fn played(w: &mut World, msgs: &[GameMessage]) {
    if phases(w) && w.federation.phase.locals.told() > 0 {
        safely(w, "something was played", |w| local::played(w, msgs));
    }
}

/// A local character said `text` where it stands.
pub fn said(w: &mut World, player: ObjectGuid, how: Speech, text: &str) {
    if phases(w) {
        safely(w, "a character spoke", |w| {
            local::said(w, player, how, text);
        });
    }
}

// ---- what a player may do ------------------------------------------------------------------------

/// Whether `character`'s client was shown the phantom of stand-in id `id` since its player came
/// into the world.
pub(super) fn was_shown(w: &World, character: u32, id: u32) -> bool {
    sight::was_shown(w, character, id)
}

/// The character of the phantom `id` names, when `character`'s client holds it.
pub(super) fn held_character(
    w: &World,
    character: u32,
    id: u32,
) -> Option<dereth_network_protocol::Address> {
    sight::held_character(w, character, id)
}

/// `player`'s client asked for the object `id` again (`Object_SendForceObjdesc`, `0xF6EA`), as a
/// client does for one it lacks: a phantom it holds, or what one holds, is created for it again.
/// False when `id` names no phantom its client holds.
pub fn describe_again(w: &mut World, player: ObjectGuid, id: u32) -> bool {
    let t = now(w);
    safely(w, "a client asked for a phantom again", |w| {
        sight::describe_again(w, t, player, id)
    })
}

/// Whether `id` names a phantom: its stand-in id, or the id of an item it holds.
#[must_use]
pub fn is_phantom(w: &World, id: u32) -> bool {
    examine::is_phantom(w, id)
}

/// A request of `player`'s naming `id` (use it, use something on it, give it something, attack
/// it, cast at it, trade with it, recruit it, swear to it), answered by `ace`, the world's own
/// handler. A phantom, or an item one holds, is no object of this world's, so the request is
/// answered as one naming an object the world has none of; then, where `player`'s client holds it,
/// the player is told it is on another world.
pub fn answered(w: &mut World, player: ObjectGuid, id: u32, ace: impl FnOnce(&mut World)) {
    let held = safely(w, "a player reached for a phantom", |w| {
        examine::shown_to(w, player, id).is_some()
    });
    ace(w);
    if held {
        examine::on_another_world(w, player);
    }
}

/// `player` examined a phantom (`Item_Appraise`, `0x00C8`): it is answered with an appraisal
/// (`Item_SetAppraiseInfo`, game event `0x00C9`) under the id it named, successful and with no
/// creature profile, so that the client shows an item's page: titled with its character's name
/// (`GearPlatingName`), its text two lines, [`EXAMINE_TEXT`] and its world's name after
/// [`EXAMINE_WORLD`] (`ShortDesc`). What its world shares of it goes where that page never looks:
/// its level and gender, its title as the character's own, its heritage group by this world's
/// name for it, and its face as the game keeps a character's (the textures of its eyes, nose and
/// mouth and the palettes of its eyes, hair and skin); its heritage group's number is left out, as
/// that page reads it as a requirement. An item it holds is answered for the phantom. False when
/// `id` names no phantom `player`'s client holds.
pub fn appraise(w: &mut World, player: ObjectGuid, id: u32) -> bool {
    safely(w, "a player examined a phantom", |w| {
        examine::appraise(w, player, id)
    })
}

/// `player` selected `id`. A phantom: the target it selected before is let go, as for any selection
/// the world holds no creature for, and it is answered as for a player at full health. False when
/// `id` is no phantom's that `player`'s client holds.
pub fn health(w: &mut World, player: ObjectGuid, id: u32) -> bool {
    safely(w, "a player selected something", |w| {
        examine::health(w, player, id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Divergence: V-phasing
    ///
    /// Each player has its turn once every quarter second, whatever the world's pace; no pass has
    /// all of them while the world runs faster than that; and one that came during a round has its
    /// turn in the next.
    #[test]
    fn every_player_has_its_turn_each_quarter_second_and_no_pass_has_them_all() {
        let online: Vec<ObjectGuid> = (1..=100)
            .map(|i| ObjectGuid::new(0x5000_0000 + i))
            .collect();
        let mut round = Round::default();
        let mut turns: BTreeMap<u32, usize> = BTreeMap::new();
        let mut most = 0;
        for pass in 1..=1_000_u32 {
            let its = round.turns(f64::from(pass) * 0.01, || online.clone());
            most = most.max(its.len());
            for p in its {
                *turns.entry(p.full()).or_default() += 1;
            }
        }
        assert_eq!(turns.len(), 100, "every player has its turn");
        let (few, many) = (turns.values().min(), turns.values().max());
        assert!(
            few >= Some(&38) && many <= Some(&41),
            "ten seconds are forty turns each: {few:?} to {many:?}"
        );
        assert!(most <= 5, "at most a few in one pass: {most}");
        let mut round = Round::default();
        assert!(round.turns(0.0, || online.clone()).is_empty(), "none owed");
        let slow = round.turns(10.0, || online.clone());
        assert_eq!(slow.len(), 100, "a pass that took long has each once");
    }
}
