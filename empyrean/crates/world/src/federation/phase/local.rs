//! This world's own characters: which of them other worlds are told of, where each stands, and when
//! what is told of it goes.

use std::collections::{BTreeSet, HashMap, VecDeque};

use dereth_network_protocol::limits::Bucket;
use dereth_network_protocol::phase::{
    block_of, is_outdoors, moving_every_secs, Action, Details, Effect, Held, Look, Motion,
    PhaseState as State, Sound as SoundPlayed, Speech, LOOK_AGAIN_SECS, MAX_ACTIONS, MAX_EFFECTS,
    MAX_JUMP_SPEED, MAX_SAY_CHARS, MAX_SOUNDS, MAX_SPEED, MOST_STATES_PER_SEC, MOVING_EVERY_SECS,
    OFF_COURSE, OFF_HEADING, SAYS_PER_CHARACTER, STATES_PER_SEC, STATE_EVERY_SECS,
};
use dereth_network_protocol::Address;
use dereth_primitives::num::math;
use dereth_primitives::space::{Quat, Vec3};
use dereth_primitives::{CellId, Position as PPosition};
use empyrean_entity::enums::{CloakStatus, MotionCommand, PhysicsState};
use empyrean_entity::ObjectGuid;

use super::describe::{details_of, held_of, look_of, motion_of, strength};
use super::motion::{
    across, arc, ballistic, between, distance_sq, east_north, flight_secs, heading_of, moves,
    on_ground, spin_of, velocity_of, Place, STAY, TURN, TURN_RATE,
};
use super::{commands, keep_latest, now, own_address, tell_player, POLL_SECS};
use crate::network::game_messages::game_message::GameMessage;
use crate::network::game_messages::game_message_opcode::GameMessageOpcode;
use crate::network::motion::interpreted_motion_state::InterpretedMotionState;
use crate::network::motion::movement_data::MovementData;
use crate::physics::phys_ext;
use crate::world_objects::player_tick::server_moves;
use crate::world_objects::world_object::WorldObject;
use crate::World;

/// How often a character's look is worked out again when nothing said it changed, in seconds.
pub const LOOK_EVERY_SECS: f64 = 10.0;

/// How many looks are worked out in one pass of the world at most: the others wait for the next.
const LOOKS_A_PASS: usize = 8;

/// Farther than this from where the world has a character, in meters, its client's own word of
/// where it stands is not told to other worlds: past what a client runs ahead of its server, that
/// is no place it can be in.
const CLAIM: f64 = 20.0;

/// A character whose motion moves it on the ground is taken to run against something, and told of as
/// standing, once it comes less than this share of the way that motion carries it, until it comes
/// the larger one again.
const GETS_NOWHERE: f64 = 1.0 / 3.0;
const GETS_ON: f64 = 0.5;
/// How long that way is measured over, in seconds: half a second where the world moves its body
/// itself, and half a second more than the second between a moving client's reports where only those
/// say where it is.
const AGAINST_SECS: f64 = 0.5;
const AGAINST_REPORTED_SECS: f64 = 1.5;

/// How long after its jump's time a character whose client has not said that it stands again is
/// taken to have landed: once its body here is on the ground, and in any case.
const LANDED_ON_GROUND_SECS: f64 = 0.5;
const LANDED_ANYWAY_SECS: f64 = 2.0;

/// The state bits of a body its own world draws nowhere.
const UNDRAWN: i32 = PhysicsState::Hidden.0 | PhysicsState::NoDraw.0 | PhysicsState::Cloaked.0;

/// This world's characters, by character id.
#[derive(Debug, Default)]
pub(super) struct Locals {
    /// What is kept of each while it is in the world, seen elsewhere or not.
    of: HashMap<u32, Local>,
    /// Those seen in other worlds, as the hub was told of them.
    told: HashMap<u32, Told>,
    /// Those of them with something to tell before their next turn.
    due: BTreeSet<u32>,
    /// How many looks may still be worked out in this pass.
    looks_left: usize,
}

/// What is kept of one character of this world.
#[derive(Debug, Default)]
struct Local {
    /// The motion the players around it were last shown.
    motion: Option<Motion>,
    /// When its client last said where it stands.
    reported_at: Option<f64>,
    /// Whether it said that it is in the air.
    in_air: bool,
    /// Its jump, until it landed and, where others see it, its landing went.
    flight: Option<Flight>,
    /// Its run rate, as it last ran.
    run_rate: Option<f32>,
    /// Where it has been of late while its motion moves it, and when, the latest last; and whether
    /// it runs against something.
    trail: VecDeque<(PPosition, f64)>,
    against: bool,
    /// How often it may say something elsewhere.
    says: Option<Bucket>,
}

impl Local {
    /// Whether it runs against something, now that it is at `here` at `t` and its motion moves it at
    /// `speed` meters a second: whether it came too little of the way that motion carries it, over
    /// the last `span` seconds.
    fn runs_against(&mut self, here: PPosition, t: f64, speed: f64, span: f64) -> bool {
        self.trail.push_back((here, t));
        while self.trail.get(1).is_some_and(|(_, at)| t - at >= span) {
            self.trail.pop_front();
        }
        if let Some((from, at)) = self.trail.front().filter(|(_, at)| t - at >= span) {
            let share = across(from, &here) / (speed * (t - at));
            self.against = share < if self.against { GETS_ON } else { GETS_NOWHERE };
        }
        self.against
    }

    /// It begins to move, or stops: how far it gets is measured from now.
    fn sets_out(&mut self) {
        self.trail.clear();
        self.against = false;
    }
}

/// A character of this world seen in others, as the hub was last told of it.
#[derive(Debug)]
struct Told {
    who: Address,
    /// Its look, when it was last worked out, and whether it is known to have changed since.
    look: Look,
    look_at: f64,
    look_due: bool,
    /// What the world shares of it.
    details: Option<Details>,
    /// What it holds, and whether that is known to have changed since.
    held: Held,
    held_due: bool,
    /// When all of that goes again, changed or not.
    again_at: f64,
    /// Its state, without what it began, when it went, and how its motion carries it on from there.
    state: Option<State>,
    state_at: f64,
    course: Course,
    /// What it began since.
    begun: Begun,
}

/// How the motion of a character's last state carries it on, as the worlds that show it reckon.
#[derive(Debug, Clone, Copy, Default)]
struct Course {
    /// When it stood where that state says.
    at: f64,
    /// Whether its motion moves it on the ground at all: how fast then, east and north in meters a
    /// second, and how fast it turns it, in degrees a second clockwise.
    moves: bool,
    velocity: (f64, f64),
    spin: f64,
}

/// What a character began since its last state: one-shot motions, effects and sounds, the latest
/// within the bounds, and its latest jump.
#[derive(Debug, Default)]
struct Begun {
    actions: Vec<Action>,
    effects: Vec<Effect>,
    sounds: Vec<SoundPlayed>,
    jump: Option<[f64; 3]>,
}

/// A character's jump, from the moment it left the ground.
#[derive(Debug, Clone, Copy)]
struct Flight {
    /// Where it left the ground, and when.
    from: Place,
    at: f64,
    /// The velocity it left with, east, north and up, in meters a second.
    velocity: [f64; 3],
    /// Where its client says it stands on the ground again, once it has.
    down: Option<Place>,
}

impl Flight {
    /// How long it takes to come down to the height it left from, in seconds.
    fn secs(&self) -> f64 {
        flight_secs(self.velocity[2], 0.0).unwrap_or_default()
    }

    /// Whether it is over by `t`, though its character's client has not said so: the character's
    /// body here stands on the ground (`on_ground`) by now, or its time is long up.
    fn over(&self, t: f64, on_ground: bool) -> bool {
        let late = t - self.at - self.secs();
        late >= LANDED_ANYWAY_SECS || (on_ground && late >= LANDED_ON_GROUND_SECS)
    }
}

impl Locals {
    /// A pass of the world begins.
    pub fn begin_pass(&mut self) {
        self.looks_left = LOOKS_A_PASS;
    }

    /// The hub has been told of nobody: the link is new, or phasing starts.
    pub fn untold(&mut self) {
        self.told.clear();
        self.due.clear();
    }

    /// How many of this world's characters are seen in other worlds.
    pub fn told(&self) -> usize {
        self.told.len()
    }

    /// Whether nothing is kept of any character.
    pub fn is_empty(&self) -> bool {
        self.of.is_empty() && self.told.is_empty()
    }
}

// ---- who takes part ------------------------------------------------------------------------------

/// Whether a local character takes part in phasing standing in `cell`: on the network, phased, told
/// of it, and not standing where phasing is kept out ([`kept_out`]).
pub(super) fn phased_at(w: &World, character: u32, cell: u32) -> bool {
    w.federation
        .record(character)
        .is_some_and(|r| r.settings.phased() && r.phase_told)
        && !kept_out(w, cell)
}

/// Whether phasing is kept out of `cell`: a block its operator keeps out, or a cell a house fences.
pub(super) fn kept_out(w: &World, cell: u32) -> bool {
    let off = &w.federation.settings.phasing.off_blocks;
    off.contains(&block_of(cell)) || super::ground::fenced(w, cell)
}

/// Whether a local character sees outdoors from `cell`: outdoors, or in a room seen from outside.
pub(super) fn sees_outdoors(w: &World, cell: u32) -> bool {
    is_outdoors(cell) || phys_ext::seen_outside(w, CellId(cell))
}

/// A character on the network that would take part in phasing is told so once, before it does: at
/// its login, or as soon as phasing starts while it is in the world.
fn tell_once(w: &mut World, player: ObjectGuid) {
    let c = player.full();
    let untold = w
        .federation
        .record(c)
        .is_some_and(|r| r.settings.phased() && !r.phase_told);
    let here = w
        .objects
        .get(player)
        .is_some_and(|o| o.phys.is_some() && !o.wo.world_object.teleporting);
    if untold && here {
        commands::set_phase_told(w, c);
        tell_player(w, player, commands::PHASED_ON);
    }
}

/// A position of the game's as a place.
fn place_of(at: &empyrean_entity::Position) -> Option<Place> {
    let (p, r) = (at.pos(), at.rotation());
    Place::new(
        at.cell(),
        Vec3::new(p.x, p.y, p.z),
        Quat::new(r.w, r.x, r.y, r.z),
    )
}

/// Where the world has a local character: where its body is by now, when the world moves its players
/// itself between their reports ([`server_moves`]); else its location, where its client last said it
/// stands.
fn kept(w: &World, o: &WorldObject) -> Option<Place> {
    let body = || {
        let moved = server_moves(w, o.guid);
        Place::at(&phys_ext::position(w, o.phys.filter(|_| moved)?)?)
    };
    body().or_else(|| place_of(&o.location()?))
}

/// `claim`, a place a character's client gives, when it is one the character can be in: near where
/// the world has it.
fn believed(w: &World, o: &WorldObject, claim: &empyrean_entity::Position) -> Option<Place> {
    let claim = place_of(claim)?;
    let own = kept(w, o)?;
    (distance_sq(&own.position(), &claim.position()) <= CLAIM * CLAIM).then_some(claim)
}

/// Where a local character stands, if it stands anywhere: as its client has just said (the place its
/// latest movement or position asks for, until the world has moved it there), while that is a place
/// it can be in; else where the world has it.
fn standing(w: &World, o: &WorldObject) -> Option<Place> {
    let claim = o.wo.world_object.requested_location;
    claim
        .and_then(|claim| believed(w, o, &claim))
        .or_else(|| kept(w, o))
}

/// Why other worlds don't see a local character that takes part in phasing, if they don't, as
/// `/dn phase` and `/dn` say it: it stands where phasing is kept out ([`kept_out`]), its own world
/// shows it to nobody, or it appears offline (in that order).
pub(super) fn not_seen(w: &World, player: ObjectGuid) -> Option<super::NotSeen> {
    let o = w.objects.get(player)?;
    if standing(w, o).is_some_and(|p| kept_out(w, p.cell)) {
        Some(super::NotSeen::KeptOut)
    } else if unseen(w, player) {
        Some(super::NotSeen::Hidden)
    } else if crate::world_objects::player_character::get_appear_offline(w, player) {
        Some(super::NotSeen::Offline)
    } else {
        None
    }
}

/// Whether a local character in the world is one its own world shows to nobody: cloaked (or disguised
/// as a creature, which other worlds would show as the player it is), invisible, hidden or undrawn;
/// one on its way to another place, hidden only until it arrives, is not.
pub(super) fn unseen(w: &World, player: ObjectGuid) -> bool {
    let Some(o) = w.objects.get(player) else {
        return true;
    };
    let body = o.phys.and_then(|h| w.physics.get(h));
    let drawn = body.is_some_and(|b| b.state.0.cast_signed() & UNDRAWN == 0);
    o.visibility()
        || matches!(o.cloak_status(), CloakStatus::On | CloakStatus::Creature)
        || !(drawn || o.wo.world_object.teleporting)
}

/// Where other worlds may see a local character, if they may: the one test every look, state and
/// line of it passes. It takes part in phasing, it stands in the world as its own world's players
/// see it (not between places, not cloaked, hidden or undrawn, and not appearing offline), and
/// another world watches the block it stands in.
fn seen_at(w: &World, player: ObjectGuid) -> Option<Place> {
    let o = w.objects.get(player)?;
    if o.wo.world_object.teleporting
        || unseen(w, player)
        || crate::world_objects::player_character::get_appear_offline(w, player)
    {
        return None;
    }
    let place = standing(w, o)?;
    (phased_at(w, player.full(), place.cell)
        && w.federation.phase.watched.contains(&block_of(place.cell)))
    .then_some(place)
}

// ---- what goes, and when -------------------------------------------------------------------------

/// A local character's turn, every [`POLL_SECS`]: what the hub is to be told of it goes, or that it
/// is gone.
pub(super) fn look_over(w: &mut World, t: f64, player: ObjectGuid) {
    tell_once(w, player);
    tell_of(w, t, player);
}

/// The characters with something to tell before their next turn, once each may tell it.
pub(super) fn hurry(w: &mut World, t: f64) {
    let locals = &w.federation.phase.locals;
    let waits = |c: &u32| {
        locals.told.get(c).is_some_and(|told| {
            !told.look_due && !told.held_due && t - told.state_at < 1.0 / MOST_STATES_PER_SEC
        })
    };
    let due: Vec<u32> = locals.due.iter().copied().filter(|c| !waits(c)).collect();
    for c in due {
        tell_of(w, t, ObjectGuid::new(c));
    }
}

/// What the hub is to be told of a local character now.
fn tell_of(w: &mut World, t: f64, player: ObjectGuid) {
    let c = player.full();
    let seen = seen_at(w, player).and_then(|place| Some((own_address(w, player)?, place)));
    let Some((who, place)) = seen else {
        withdraw(w, c);
        return;
    };
    let told = w.federation.phase.locals.told.get(&c);
    if told.is_some_and(|told| !told.who.same(&who)) {
        withdraw(w, c);
    }
    let locals = &mut w.federation.phase.locals;
    let (look, held) = locals.told.get(&c).map_or((true, true), |told| {
        let look = told.look_due || t - told.look_at >= LOOK_EVERY_SECS;
        (look, look || told.held_due)
    });
    if held && locals.looks_left > 0 {
        locals.looks_left -= 1;
        if look {
            look_again(w, t, player, &who);
        }
        held_again(w, player, &who);
    }
    say_again(w, t, c);
    consider(w, t, player, &who, place);
}

/// A character left the world: it is as one never seen.
pub(super) fn forget(w: &mut World, character: u32) {
    withdraw(w, character);
    w.federation.phase.locals.of.remove(&character);
}

/// A character is not seen elsewhere any more: the worlds that saw it are told so.
fn withdraw(w: &mut World, character: u32) {
    let ph = &mut w.federation.phase;
    ph.locals.due.remove(&character);
    if let Some(told) = ph.locals.told.remove(&character) {
        ph.out.goes(character, told.who);
    }
}

/// Works out a character's look and what the world shares of it; each goes when it changed. One
/// with no look to be drawn with is not told of.
fn look_again(w: &mut World, t: f64, player: ObjectGuid, who: &Address) {
    let c = player.full();
    let Some(look) = look_of(w, who, player) else {
        return;
    };
    let details = details_of(w, who, player);
    let ph = &mut w.federation.phase;
    let new = !ph.locals.told.contains_key(&c);
    let told = ph.locals.told.entry(c).or_insert_with(|| Told {
        who: who.clone(),
        look: look.clone(),
        look_at: t,
        look_due: false,
        details: None,
        held: Held {
            who: who.clone(),
            items: Vec::new(),
        },
        held_due: true,
        // Spread over the minute, so that a world's characters never all go at once.
        again_at: t + LOOK_AGAIN_SECS * (0.5 + f64::from(c % 32) / 64.0),
        state: None,
        state_at: f64::NEG_INFINITY,
        course: Course::default(),
        begun: Begun::default(),
    });
    (told.look_at, told.look_due) = (t, false);
    if new {
        // A jump of long ago, whose landing its client never spoke of, is over.
        let l = ph.locals.of.entry(c).or_default();
        if l.flight.is_some_and(|f| f.over(t, false)) {
            (l.flight, l.in_air) = (None, false);
        }
    }
    if new || told.look != look {
        told.look = look.clone();
        ph.out.look(c, look);
    }
    if told.details != details {
        told.details.clone_from(&details);
        if let Some(d) = details {
            ph.out.details(c, d);
        }
    }
}

/// Works out what a character holds, which goes when it changed.
fn held_again(w: &mut World, player: ObjectGuid, who: &Address) {
    let held = held_of(w, who, player);
    let ph = &mut w.federation.phase;
    if let Some(told) = ph.locals.told.get_mut(&player.full()) {
        told.held_due = false;
        if told.held != held {
            told.held = held.clone();
            ph.out.held(player.full(), held);
        }
    }
}

/// What the hub was told of a character's look goes again every [`LOOK_AGAIN_SECS`], changed or
/// not, so that one lost on the way is made good.
fn say_again(w: &mut World, t: f64, character: u32) {
    let ph = &mut w.federation.phase;
    let told = ph.locals.told.get_mut(&character);
    let Some(told) = told.filter(|told| t >= told.again_at) else {
        return;
    };
    told.again_at = t + LOOK_AGAIN_SECS;
    ph.out.look(character, told.look.clone());
    ph.out.held(character, told.held.clone());
    if let Some(d) = &told.details {
        ph.out.details(character, d.clone());
    }
}

/// Whether a character's state goes now, and if it does, it waits for the link: at once when its
/// motion changed (it started, stopped, turned, changed stance or speed), it left the ground or
/// landed, it began a one-shot motion, an effect, a sound or a jump, or it is not where its last
/// state has it by now ([`off_course`]); while it is, every second, or in a building or a dungeon
/// every half second ([`moving_every_secs`]); when it only moved
/// or turned with no motion of its own, at most [`STATES_PER_SEC`] times a second; and at least every
/// [`STATE_EVERY_SECS`]; never more than [`MOST_STATES_PER_SEC`] times a second, all told, what it
/// began waiting for the next.
fn consider(w: &mut World, t: f64, player: ObjectGuid, who: &Address, place: Place) {
    let c = player.full();
    let locals = &mut w.federation.phase.locals;
    let Some(told) = locals.told.get_mut(&c) else {
        return;
    };
    let since = t - told.state_at;
    if since < 1.0 / MOST_STATES_PER_SEC {
        return;
    }
    let begun = std::mem::take(&mut told.begun);
    locals.due.remove(&c);
    let Some((state, course)) = state_of(w, t, who, player, place, begun) else {
        return;
    };
    let ph = &mut w.federation.phase;
    let Some(told) = ph.locals.told.get_mut(&c) else {
        return;
    };
    let send = told.state.as_ref().is_none_or(|was| {
        let pause = if !was.grounded {
            // In the air, once a second wherever it is.
            MOVING_EVERY_SECS
        } else if told.course.moves {
            moving_every_secs(state.cell)
        } else {
            1.0 / STATES_PER_SEC
        };
        since >= STATE_EVERY_SECS - POLL_SECS
            || was.motion != state.motion
            || was.grounded != state.grounded
            || state.begins()
            || off_course(was, &told.course, &state, course.at)
            || (since >= pause && changed(was, &state))
    });
    if !send {
        return;
    }
    told.state = Some(state.settled());
    (told.state_at, told.course) = (t, course);
    if let Some(l) = ph.locals.of.get_mut(&c).filter(|_| state.grounded) {
        // Its landing goes: the jump is over.
        l.flight = None;
    }
    ph.out.state(c, state, course.at);
}

/// Whether a character its motion moves is, at `t`, not where its last state, `was`, has it by then,
/// carried on along its course: more than [`OFF_COURSE`] from there across the ground, turned more
/// than [`OFF_HEADING`] from the way it would face, or gone into a building or out of one. The worlds
/// that show it reckon it so, and would have it there.
fn off_course(was: &State, course: &Course, now: &State, t: f64) -> bool {
    if !course.moves {
        return false;
    }
    let secs = t - course.at;
    let (de, dn) = arc(course.velocity, course.spin, secs);
    let (from, to) = (east_north(was), east_north(now));
    math::hypot(to.0 - from.0 - de, to.1 - from.1 - dn) > OFF_COURSE
        || between(now.heading, was.heading + course.spin * secs) > OFF_HEADING
        || is_outdoors(was.cell) != is_outdoors(now.cell)
}

/// A local character's state as the phase messages carry it at `t`, with what it began since its
/// last: its place, `place` (a jump's, where it left the ground; a landing's, where its client says
/// it stands again), on the ground unless it jumped or its client says it is in the air, and the
/// motion the world last showed of it, standing while it runs against something. With it, how that
/// motion carries it on, and since when it stood there: now, when the world moves its players
/// itself; else when its client last said where it stands.
fn state_of(
    w: &mut World,
    t: f64,
    who: &Address,
    player: ObjectGuid,
    place: Place,
    begun: Begun,
) -> Option<(State, Course)> {
    use crate::world_objects::world_object_networking::shims::current_motion_state;
    let o = w.objects.get(player)?;
    let on_walkable = o.phys.is_none_or(|h| phys_ext::on_walkable(w, h));
    let ground = o
        .phys
        .filter(|_| on_walkable)
        .and_then(|h| w.physics.get(h));
    let ground = ground.map(|body| body.contact_plane.normal);
    let moved = server_moves(w, player);
    let shown = || {
        current_motion_state(o)
            .map_or_else(Motion::standing, |m| motion_of(m.stance, &m.motion_state).0)
    };
    let l = w
        .federation
        .phase
        .locals
        .of
        .entry(player.full())
        .or_default();
    let (place, grounded) = match l.flight {
        Some(f) if begun.jump.is_some() => (f.from, false),
        Some(Flight {
            down: Some(down), ..
        }) => (down, true),
        Some(f) if f.over(t, on_walkable) => {
            l.in_air = false;
            let lands = ballistic(f.from, f.velocity, f.secs());
            (lands.unwrap_or(place), true)
        }
        Some(_) => (place, false),
        None => (place, !l.in_air),
    };
    let mut motion = l.motion.clone().unwrap_or_else(shown);
    let (at, span) = if moved {
        (t, AGAINST_SECS)
    } else {
        (l.reported_at.unwrap_or(t), AGAINST_REPORTED_SECS)
    };
    let heading = heading_of(place.rotation);
    let run_rate = l.run_rate;
    let carries = |m: &Motion| on_ground(velocity_of(m, heading, run_rate), ground);
    let (east, north) = carries(&motion);
    let speed = math::hypot(east, north);
    if !grounded || speed < f64::EPSILON {
        l.sets_out();
    } else if l.runs_against(place.position(), t, speed, span) {
        stand_against(&mut motion);
    }
    let moves = grounded && moves(&motion);
    let course = Course {
        at,
        moves,
        velocity: if moves { carries(&motion) } else { (0.0, 0.0) },
        spin: if moves {
            spin_of(&motion, TURN_RATE)
        } else {
            0.0
        },
    };
    let state = State {
        who: who.clone(),
        cell: place.cell,
        x: f64::from(place.at.x),
        y: f64::from(place.at.y),
        z: f64::from(place.at.z),
        heading,
        motion,
        grounded,
        actions: begun.actions,
        effects: begun.effects,
        sounds: begun.sounds,
        jump: begun.jump,
        age: 0.0,
    };
    Some((state, course))
}

/// The motion of a character that runs against something: it goes nowhere by it, and still turns.
fn stand_against(m: &mut Motion) {
    let goes = |c: u32| {
        [
            MotionCommand::WalkForward,
            MotionCommand::RunForward,
            MotionCommand::WalkBackwards,
        ]
        .iter()
        .any(|g| g.0 == c)
    };
    if m.forward.is_some_and(goes) {
        (m.forward, m.forward_speed) = (None, None);
    }
    (m.side, m.side_speed) = (None, None);
}

/// Whether a state differs from the one sent before it in more than rounding: a move, a turn or a
/// change of motion.
fn changed(was: &State, now: &State) -> bool {
    let moved = math::hypot(math::hypot(was.x - now.x, was.y - now.y), was.z - now.z);
    was.cell != now.cell
        || moved > STAY
        || between(was.heading, now.heading) > TURN
        || was.motion != now.motion
        || was.grounded != now.grounded
        || now.begins()
}

// ---- what happens to a character -----------------------------------------------------------------

/// What the hub was told of a local character that is seen elsewhere, which has something more to
/// tell at once.
fn due(w: &mut World, player: ObjectGuid) -> Option<&mut Told> {
    let c = player.full();
    let locals = &mut w.federation.phase.locals;
    let told = locals.told.get_mut(&c)?;
    locals.due.insert(c);
    Some(told)
}

/// The world showed the players around a local character its motion (`Movement_SetObjectMovement`,
/// `0xF74C`): its client's movement, or a motion the world plays for it (a stance, an emote, a
/// cast's gesture). Its state's motion is the one shown: a forward command the body holds (moving,
/// or a gesture played for its length) stays its motion, and one that is an action (an emote, a
/// cast's windup) goes, with the actions the motion lists, as the one-shot motions it began. A move
/// to an object or a place is no motion of its own: it stands in its stance, and its places carry
/// it. While it is seen elsewhere its state goes at once.
pub(super) fn showed(w: &mut World, player: ObjectGuid, data: &MovementData) {
    let still = InterpretedMotionState::new();
    let state = data.invalid.as_ref().map_or(&still, |own| &own.state);
    let (motion, began) = motion_of(data.current_style, state);
    let locals = &mut w.federation.phase.locals;
    let l = locals.of.entry(player.full()).or_default();
    let goes = |m: &Motion| (m.forward, m.forward_speed, m.side, m.side_speed);
    if l.motion
        .as_ref()
        .is_none_or(|was| goes(was) != goes(&motion))
    {
        l.sets_out();
    }
    if motion.forward == Some(MotionCommand::RunForward.0) {
        #[allow(clippy::cast_possible_truncation)] // within the speed bounds
        let rate = motion.forward_speed.unwrap_or(1.0).abs() as f32;
        l.run_rate = Some(rate);
    }
    l.motion = Some(motion);
    let Some(told) = due(w, player) else {
        return;
    };
    let actions = &mut told.begun.actions;
    actions.extend(began.into_iter().map(|(command, speed)| {
        let speed = f64::from(speed);
        Action {
            command: command.0,
            speed: (speed.is_finite() && (speed - 1.0).abs() > f64::EPSILON)
                .then(|| speed.clamp(-MAX_SPEED, MAX_SPEED)),
        }
    }));
    keep_latest(actions, MAX_ACTIONS);
}

/// A local character jumped, leaving the ground with its body's velocity now (east, north and up,
/// meters a second): it is in the air until its client says it stands again ([`reported`]), or its
/// flight's time is up. While it is seen elsewhere its next state, which goes at once, carries the
/// jump.
pub(super) fn jumped(w: &mut World, player: ObjectGuid) {
    let leaves = w.objects.get(player).and_then(|o| {
        let body = w.physics.get(o.phys?)?;
        Some((standing(w, o)?, body.velocity_vector))
    });
    let Some((from, v)) = leaves else {
        return;
    };
    let velocity = [v.x, v.y, v.z].map(jump_speed);
    let flight = Flight {
        from,
        at: now(w),
        velocity,
        down: None,
    };
    let of = &mut w.federation.phase.locals.of;
    of.entry(player.full()).or_default().flight = Some(flight);
    if let Some(told) = due(w, player) {
        told.begun.jump = Some(velocity);
    }
}

/// A jump's speed one way, in meters a second, within the bounds: its client gives it, and may give
/// anything.
fn jump_speed(v: f32) -> f64 {
    let v = f64::from(v);
    if v.is_finite() {
        v.clamp(-MAX_JUMP_SPEED, MAX_JUMP_SPEED)
    } else {
        0.0
    }
}

/// A local character was put somewhere (a portal, a recall, a teleport): it is gone from where it
/// was, to be seen again where it arrives, standing there in its stance until its client says
/// anything else.
pub(super) fn was_put(w: &mut World, player: ObjectGuid) {
    let c = player.full();
    withdraw(w, c);
    if let Some(l) = w.federation.phase.locals.of.get_mut(&c) {
        (l.reported_at, l.in_air, l.flight) = (None, false, None);
        if let Some(m) = &mut l.motion {
            *m = Motion {
                stance: m.stance,
                ..Motion::standing()
            };
        }
    }
}

/// The place a local character's client says it left the ground from, in its jump
/// (`Movement_Jump`, `0xF61B`): its jump's place, when it can be in it.
pub(super) fn jumped_from(w: &mut World, player: ObjectGuid, from: &empyrean_entity::Position) {
    let t = now(w);
    let from = w.objects.get(player).and_then(|o| believed(w, o, from));
    let of = &mut w.federation.phase.locals.of;
    let l = of.entry(player.full()).or_default();
    l.reported_at = Some(t);
    if let (Some(f), Some(from)) = (&mut l.flight, from) {
        f.from = from;
    }
}

/// A local character's client said where it stands (`Movement_MoveToState`, `0xF61C`, or
/// `Movement_AutonomousPosition`, `0xF753`), and whether it has ground under it (`contact`): one that
/// falls or stands again is told of at once, and after a jump that is where it landed, when it can be
/// in it.
pub(super) fn reported(
    w: &mut World,
    player: ObjectGuid,
    at: &empyrean_entity::Position,
    contact: bool,
) {
    let t = now(w);
    let stands = w.objects.get(player).filter(|_| contact);
    let down = stands.and_then(|o| believed(w, o, at));
    let locals = &mut w.federation.phase.locals;
    let told = locals.told.contains_key(&player.full());
    let l = locals.of.entry(player.full()).or_default();
    l.reported_at = Some(t);
    let changed = l.in_air == contact;
    l.in_air = !contact;
    let lands = down.is_some() && l.flight.is_some();
    if lands && told {
        // Until its landing goes.
        l.flight = l.flight.map(|f| Flight { down, ..f });
    } else if lands {
        l.flight = None;
    }
    if changed || lands {
        due(w, player);
    }
}

/// A local character's held items changed (an item wielded or put away): while it is seen
/// elsewhere, what it holds goes at once.
pub(super) fn held_changed(w: &mut World, player: ObjectGuid) {
    if let Some(told) = due(w, player) {
        told.held_due = true;
    }
}

/// Messages the world broadcast: each effect (`Effects_PlayScriptType`, `0xF755`) and sound
/// (`Effects_SoundEvent`, `0xF750`) played on a character seen elsewhere goes with its next state,
/// which goes at once, and a new look of one (`Item_ObjDescEvent`, `0xF625`) goes as soon as it is
/// worked out.
pub(super) fn played(w: &mut World, msgs: &[GameMessage]) {
    for m in msgs {
        if !matches!(
            m.opcode,
            GameMessageOpcode::PlayEffect
                | GameMessageOpcode::Sound
                | GameMessageOpcode::ObjDescEvent
        ) {
            continue;
        }
        // A message's data starts with its opcode: then the object, the type and the intensity or
        // volume.
        let word = |at: usize| {
            let bytes = m.data.get(at..at + 4)?;
            Some(u32::from_le_bytes(bytes.try_into().ok()?))
        };
        let Some(told) = word(4).and_then(|id| due(w, ObjectGuid::new(id))) else {
            continue;
        };
        if m.opcode == GameMessageOpcode::ObjDescEvent {
            told.look_due = true;
            continue;
        }
        let (Some(kind), Some(power)) = (word(8).filter(|&k| k != 0), word(12)) else {
            continue;
        };
        let power = strength(f32::from_bits(power));
        if m.opcode == GameMessageOpcode::PlayEffect {
            told.begun.effects.push(Effect {
                script: kind,
                intensity: power,
            });
            keep_latest(&mut told.begun.effects, MAX_EFFECTS);
        } else {
            told.begun.sounds.push(SoundPlayed {
                sound: kind,
                volume: power,
            });
            keep_latest(&mut told.begun.sounds, MAX_SOUNDS);
        }
    }
}

/// A local character said `text` where it stands (aloud, or as an emote): while it is seen
/// elsewhere, the line goes to the hub as said, cut to [`MAX_SAY_CHARS`], as fast as one character
/// may ([`SAYS_PER_CHARACTER`]).
pub(super) fn said(w: &mut World, player: ObjectGuid, how: Speech, text: &str) {
    if text.trim().is_empty() || seen_at(w, player).is_none() {
        return;
    }
    let t = now(w);
    let c = player.full();
    let ph = &mut w.federation.phase;
    let Some(told) = ph.locals.told.get(&c) else {
        return;
    };
    let says = &mut ph.locals.of.entry(c).or_default().says;
    let pace = says.get_or_insert_with(|| Bucket::new(SAYS_PER_CHARACTER, t));
    if pace.take(t) {
        let text = text.chars().take(MAX_SAY_CHARS).collect();
        ph.out.says(t, told.who.clone(), how, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State {
            who: Address::parse("Ann@frost").expect("an address"),
            cell: 0xA9B4_0019,
            x: 84.25,
            y: 12.5,
            z: 94.0,
            heading: 270.0,
            motion: Motion::standing(),
            grounded: true,
            actions: Vec::new(),
            effects: Vec::new(),
            sounds: Vec::new(),
            jump: None,
            age: 0.0,
        }
    }

    /// Divergence: V-phasing
    ///
    /// A character that only moved goes when it moved more than 0.05 m or turned more than half a
    /// degree since its last state sent; less is no change.
    #[test]
    fn a_state_that_only_moved_goes_past_five_centimeters_or_half_a_degree() {
        let was = state();
        let moved = |dx: f64, turn: f64| State {
            x: was.x + dx,
            heading: was.heading + turn,
            ..was.clone()
        };
        assert!(!changed(&was, &moved(0.04, 0.0)), "4 cm");
        assert!(changed(&was, &moved(0.06, 0.0)), "6 cm");
        assert!(!changed(&was, &moved(0.0, 0.4)), "0.4 degrees");
        assert!(changed(&was, &moved(0.0, 0.6)), "0.6 degrees");
    }

    /// Divergence: V-phasing
    ///
    /// A character its motion moves is on its course while it is within half a meter of where that
    /// motion has carried it since its last state, over a block's edge too and along the arc its
    /// turn carries it on, facing within ten degrees of the way that turn has it facing by then; one
    /// that went into a building is not. One its motion does not move has no course to leave.
    #[test]
    fn a_character_is_on_its_course_while_it_is_where_its_last_state_has_it() {
        // West at 4 m a second since 10 seconds, looked at half a second later.
        let west = Course {
            at: 10.0,
            moves: true,
            velocity: (-4.0, 0.0),
            spin: 0.0,
        };
        let was = state();
        let at = |x: f64, y: f64, turn: f64| State {
            x: was.x + x,
            y: was.y + y,
            heading: was.heading + turn,
            ..was.clone()
        };
        let off = |now: &State| off_course(&was, &west, now, 10.5);
        assert!(!off(&at(-2.0, 0.0, 0.0)), "two meters on");
        assert!(!off(&at(-1.6, 0.0, 0.0)) && off(&at(-1.4, 0.0, 0.0)));
        assert!(!off(&at(-2.0, 0.4, 0.0)) && off(&at(-2.0, 0.6, 0.0)));
        assert!(!off(&at(-2.0, 0.0, 9.0)) && off(&at(-2.0, 0.0, -11.0)));
        let indoors = State {
            cell: 0xA9B4_0150,
            ..at(-2.0, 0.0, 0.0)
        };
        assert!(off(&indoors), "into a building");
        let edge = State {
            cell: 0xA9B4_0001,
            x: 0.5,
            ..was.clone()
        };
        let over = State {
            cell: 0xA8B4_0039,
            x: 190.5,
            ..was.clone()
        };
        assert!(!off_course(&edge, &west, &over, 10.5), "the next block");
        // Turning right a quarter turn a second, so that it faces north-west by now.
        let turning = Course { spin: 90.0, ..west };
        let (e, n) = arc((-4.0, 0.0), 90.0, 0.5);
        assert!(!off_course(&was, &turning, &at(e, n, 45.0), 10.5));
        assert!(off_course(&was, &turning, &at(e, n, 0.0), 10.5));
        assert!(off_course(&was, &turning, &at(-2.6, 0.0, 45.0), 10.5));
        let still = Course::default();
        assert!(!off_course(&was, &still, &at(9.0, 9.0, 90.0), 10.5));
    }

    /// Divergence: V-phasing
    ///
    /// How far a character's motion gets it is measured over the last while, not from where it set
    /// out: one that slides along slowly runs against something the whole time, one that comes free
    /// runs again once it makes half of its way, and one that slows to less than half of it still
    /// runs until it makes less than a third.
    #[test]
    fn a_character_that_slides_along_slowly_runs_against_something_the_whole_time() {
        #[allow(clippy::cast_possible_truncation)]
        let at = |y: f64| {
            Place::of(&State { y, ..state() })
                .expect("a place")
                .position()
        };
        let mut l = Local::default();
        // A run of 4 m a second, looked at every quarter second over the last half.
        let (mut t, mut y) = (0.0, 12.5);
        let mut goes = |l: &mut Local, speed: f64, times: u32| {
            let mut against = Vec::new();
            for _ in 0..times {
                against.push(l.runs_against(at(y), t, 4.0, 0.5));
                t += 0.25;
                y += speed * 0.25;
            }
            against
        };
        assert_eq!(goes(&mut l, 4.0, 4), [false; 4], "it runs");
        assert_eq!(goes(&mut l, 0.8, 4), [false, false, true, true]);
        assert_eq!(goes(&mut l, 0.8, 12), [true; 12], "it slides along");
        assert_eq!(goes(&mut l, 3.0, 4), [true, true, false, false]);
        assert_eq!(goes(&mut l, 1.7, 8), [false; 8], "slower, on its way");
        l.sets_out();
        assert_eq!(goes(&mut l, 0.0, 3), [false, false, true]);
    }

    /// Divergence: V-phasing
    ///
    /// A jump whose client says nothing more is over half a second after its time once the body here
    /// stands on the ground, and two seconds after it in any case.
    #[test]
    fn a_jump_nothing_is_said_of_is_over_soon_after_its_time() {
        // Up for half a second and down for as long.
        let f = Flight {
            from: Place::of(&state()).expect("a place"),
            at: 10.0,
            velocity: [3.0, 0.0, 4.9],
            down: None,
        };
        assert!(!f.over(11.4, true) && f.over(11.6, true), "on the ground");
        assert!(!f.over(12.9, false) && f.over(13.1, false), "in any case");
    }

    /// Divergence: V-phasing
    ///
    /// A jump's speed goes as its client gave it, no faster than the messages carry; one that is no
    /// number at all is none.
    #[test]
    fn a_jump_goes_no_faster_than_the_messages_carry() {
        assert!((jump_speed(-12.5) + 12.5).abs() < 1e-9);
        assert!((jump_speed(1e9) - MAX_JUMP_SPEED).abs() < 1e-9);
        assert!((jump_speed(-1e9) + MAX_JUMP_SPEED).abs() < 1e-9);
        assert!(jump_speed(f32::NAN) == 0.0 && jump_speed(f32::INFINITY) == 0.0);
    }

    /// Divergence: V-phasing
    ///
    /// A character that runs against something is told of as standing in its stance, still turning;
    /// a gesture it holds is no running, and stays.
    #[test]
    fn running_against_something_leaves_only_the_turn() {
        let mut m = Motion {
            stance: 0x8000_003E,
            forward: Some(MotionCommand::RunForward.0),
            forward_speed: Some(2.5),
            side: Some(MotionCommand::SideStepLeft.0),
            side_speed: Some(1.2),
            turn: Some(MotionCommand::TurnRight.0),
            turn_speed: Some(1.5),
        };
        stand_against(&mut m);
        assert_eq!(
            m,
            Motion {
                stance: 0x8000_003E,
                turn: Some(MotionCommand::TurnRight.0),
                turn_speed: Some(1.5),
                ..Motion::standing()
            }
        );
        let mut gesture = Motion {
            forward: Some(MotionCommand::MagicHeal.0),
            ..Motion::standing()
        };
        let was = gesture.clone();
        stand_against(&mut gesture);
        assert_eq!(gesture, was);
    }
}
