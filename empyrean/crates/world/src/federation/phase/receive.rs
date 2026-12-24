//! What the hub hands of other worlds' characters, and what the clients that hold their phantoms
//! are sent for it.

use std::collections::BTreeMap;

use dereth_network_protocol::limits::{Bucket, Rate};
use dereth_network_protocol::phase::{
    block_of, Action, Details, Effect, Held, HeldItem, Look, PhaseMessage, PhaseState as State,
    Sound as SoundPlayed, Speech, SAYS_PER_CHARACTER, SAYS_PER_WORLD,
};
use dereth_network_protocol::text::sanitize_line;
use dereth_network_protocol::Address;
use dereth_physics::PhysHandle;
use dereth_primitives::Position as PPosition;
use empyrean_entity::enums::{ChatMessageType, MotionCommand, PlayScript};
use empyrean_entity::ObjectGuid;

use super::ground::{aimed, spot_of, Spot};
use super::local::sees_outdoors;
use super::motion::{
    across, between, distance_sq, flight_secs, global, heading_of, in_step, leash, moved_by, moves,
    step, turns, walk_range, Going, Step, ACTIVE_RANGE, IN_AIR_MOTION_SECS, RUN_ANIM, SETTLE_SECS,
    SLIDE, TAKE_OFF_NEAR, TURN, WALK_ANIM, WALK_ARRIVE, WALK_SPARE_SECS, WALK_TURN_SECS,
};
use super::phantom::{fresh, HeldShown, Phantom, Walk, MAX_PHANTOMS};
use super::shown::{other_changes, same_object};
use super::wire::{self, Pen};
use super::{sight, with};
use crate::network::game_messages::game_message::{enqueue_send, GameMessage};
use crate::network::game_messages::game_message_opcode::GameMessageOpcode;
use crate::world_objects::world_object::LOCAL_BROADCAST_RANGE;
use crate::World;

/// How many times the hub's own pace states are taken at: so far over it that the two clocks never
/// disagree, and no farther. One over it is dropped, and the next makes it good.
const OVER: f64 = 1.5;

/// How many times their own pace the lines of another world, and of one character of it, are heard
/// at: a little over, so that the clocks never disagree.
const SAYS_OVER: f64 = 1.1;

/// The most times its own speed a character of another world is taken to go, turn or act at: past
/// the best run a player has.
const MOST_SPEED: f64 = 6.0;

/// How much later than its character a phantom may land by its own flight, in seconds: as late as its
/// jump was told of, say. One with longer to fly is put where its character stands.
const LANDS_LATE_SECS: f64 = 0.3;

/// The heritages of Olthoi players, by the game's numbers, and what the client knows their words by,
/// at the end of the speaker's name.
const OLTHOI: [u8; 2] = [12, 13];
const OLTHOI_MARK: &str = "&";

/// How often the log says that the world holds as many phantoms as it may, and which worlds it
/// phases with, in seconds.
const FULL_LOG_SECS: f64 = 60.0;
const WORLDS_LOG_SECS: f64 = 60.0;

/// The effects that fade a body from sight, and the one that brings it back.
const FADES: [PlayScript; 3] = [PlayScript::Destroy, PlayScript::Hide, PlayScript::Hidden];
const COMES_BACK: PlayScript = PlayScript::UnHide;
/// The one-shot motion that fades a body from sight.
const FADES_AWAY: MotionCommand = MotionCommand::EnterPortal;

fn times(rate: Rate, over: f64) -> Rate {
    Rate {
        burst: rate.burst * over,
        per_sec: rate.per_sec * over,
    }
}

/// One of the phase messages from the hub.
pub(super) fn on_message(w: &mut World, t: f64, m: PhaseMessage) {
    match m {
        PhaseMessage::Watched { blocks, worlds } => {
            let ph = &mut w.federation.phase;
            ph.watched = blocks.into_iter().collect();
            ph.worlds = worlds;
            log_worlds(w, t);
        }
        PhaseMessage::Look { looks } => {
            for look in looks {
                make_room(w, t, &look.who);
                on_phantom(w, t, &look.who.clone(), |w, slot, p| {
                    take_look(w, slot, p, look);
                });
            }
        }
        PhaseMessage::State { states } => {
            let rate = times(w.federation.limits.phase_per_world, OVER);
            let taken = &mut w.federation.phase.taken;
            if taken.get_or_insert_with(|| Bucket::new(rate, t)).take(t) {
                for state in states {
                    on_phantom(w, t, &state.who.clone(), |w, slot, p| {
                        take_state(w, t, slot, p, state);
                    });
                }
            }
        }
        PhaseMessage::Details { details } => {
            for d in details {
                on_phantom(w, t, &d.who.clone(), |_, _, p| take_details(p, d));
            }
        }
        PhaseMessage::Held { held } => {
            for h in held {
                on_phantom(w, t, &h.who.clone(), |w, slot, p| {
                    take_held(w, t, slot, p, h);
                });
            }
        }
        PhaseMessage::Say { who, how, text } => say(w, t, &who, how, &text),
        PhaseMessage::Gone { who } => {
            for a in who {
                if let Some(slot) = w.federation.phase.phantoms.slot_of(&a.key()) {
                    sight::remove(w, slot);
                }
            }
        }
        PhaseMessage::View { .. } => {}
    }
}

/// The log says which worlds this one phases with, as that changes: at most once in
/// [`WORLDS_LOG_SECS`], and then how it stands.
pub(super) fn log_worlds(w: &mut World, t: f64) {
    let ph = &mut w.federation.phase;
    if ph.worlds == ph.worlds_logged || t < ph.worlds_log_at {
        return;
    }
    ph.worlds_log_at = t + WORLDS_LOG_SECS;
    ph.worlds_logged.clone_from(&ph.worlds);
    if ph.worlds.is_empty() {
        log::info!("Dereth Network: phasing with no other world now");
    } else {
        log::info!("Dereth Network: phasing with {}", ph.worlds.join(", "));
    }
}

/// Room for the phantom of `who`, whose look has come: a character of another world, not of one the
/// operator blocks wholly, while the world has room for one more. A character's look comes before
/// anything else of it, and one with no look is shown to nobody, so nothing else makes room for it.
fn make_room(w: &mut World, t: f64, who: &Address) {
    let own = who.world() == w.federation.settings.slug;
    if own || w.federation.store.blocked.contains(who.world()) {
        return;
    }
    let ph = &mut w.federation.phase;
    if ph.phantoms.slot_for(who, t).is_none() && t >= ph.full_log_at {
        ph.full_log_at = t + FULL_LOG_SECS;
        log::warn!(
            "Dereth Network: {MAX_PHANTOMS} characters of other worlds stand where this world's players do, as many as it holds: others are not shown"
        );
    }
}

/// Works on the phantom of `who`, which the hub has just said something of.
fn on_phantom(
    w: &mut World,
    t: f64,
    who: &Address,
    f: impl FnOnce(&mut World, usize, &mut Phantom),
) {
    let Some(slot) = w.federation.phase.phantoms.slot_of(&who.key()) else {
        return;
    };
    with(w, slot, |w, p| {
        p.heard = t;
        f(w, slot, p);
    });
}

/// Sends `msgs` to each client that holds `p`.
fn send_all(w: &mut World, p: &Phantom, msgs: &[GameMessage]) {
    for v in &p.body.viewers {
        for m in msgs {
            enqueue_send(w, v.session, m.clone());
        }
    }
}

/// A body of this world that a drop to find what `p` stands on is made for: that of a player whose
/// client holds it.
fn mover_of(w: &World, p: &Phantom) -> Option<PhysHandle> {
    let mut viewers = p.body.viewers.iter();
    viewers.find_map(|v| w.objects.get(ObjectGuid::new(v.character))?.phys)
}

// ---- how it looks --------------------------------------------------------------------------------

/// A phantom's look: a new one is shown to each client that holds it, by its description alone when
/// only that changed, else by creating it afresh, which is owed until it may be ([`wake`]).
fn take_look(w: &mut World, slot: usize, p: &mut Phantom, look: Look) {
    if p.look.as_ref() == Some(&look) {
        return;
    }
    let shown = (!p.body.viewers.is_empty()).then(|| {
        let ph = &mut w.federation.phase;
        ph.files.look(&w.dats, &look)
    });
    p.look = Some(look);
    let stood = p.state.as_ref().map(|s| s.cell);
    w.federation.phase.phantoms.moved(slot, stood, p);
    let (Some(shown), Some(had)) = (shown, &p.body.shown) else {
        return;
    };
    let (new, old) = (&shown.look, &had.look);
    let same_body = new.setup == old.setup
        && new.motion_table == old.motion_table
        && new.sound_table == old.sound_table
        && new.effect_table == old.effect_table
        && new.scale == old.scale;
    p.body.look_owed = !same_body;
    if !same_body {
        wake_for(w, p);
    } else if new != old {
        p.body.shown = Some(shown);
        let msgs: Vec<GameMessage> = wire::obj_desc(p).into_iter().collect();
        send_all(w, p, &msgs);
    }
}

/// A phantom is created again for everybody that holds it, as a new object in its look as it is now,
/// where its character is by now.
fn make_afresh(w: &mut World, t: f64, slot: usize, p: &mut Phantom) {
    p.body.look_owed = false;
    p.body.faded_at = None;
    p.body.made_at = t;
    let Some(mover) = mover_of(w, p) else {
        return;
    };
    let Some(spot) = spot_of(w, t, p, mover) else {
        return;
    };
    let mut msgs = wire::deletes(p);
    sight::dress(w, slot, p);
    let at = aimed(w, t, p, spot, mover);
    p.body.walk = None;
    p.body.falls = p.airborne() || spot.walkable;
    p.sent(at.at, t);
    for v in &mut p.body.viewers {
        (v.far, v.unplayed) = (false, false);
    }
    msgs.extend(wire::creates(p, &Pen::of(w), &at.at));
    send_all(w, p, &msgs);
}

fn take_details(p: &mut Phantom, details: Details) {
    p.details = Some(details);
}

/// What a phantom holds now: each client that holds the phantom is shown the change, item by item,
/// by the place it is held. An item put away is deleted; one taken up is created; one drawn as
/// another object is deleted and created again under a new id; one held another way, or the same
/// object with the same look at another place, goes with `Item_ParentEvent` (`0xF749`); one whose
/// other changes changed with `Item_ObjDescEvent` (`0xF625`).
fn take_held(w: &mut World, t: f64, slot: usize, p: &mut Phantom, held: Held) {
    if p.held == held.items {
        return;
    }
    p.held = held.items;
    if p.body.viewers.is_empty() {
        return;
    }
    let ph = &mut w.federation.phase;
    let wanted: BTreeMap<u32, HeldItem> = ph
        .files
        .held(&w.dats, &p.held)
        .into_iter()
        .map(|i| (i.location, i))
        .collect();
    let at = p.reckoned(t);
    let pen = Pen::of(w);
    let mut msgs = Vec::new();
    // What it no longer holds as it did: put away, or drawn as another object.
    let gone_at: Vec<u32> = p
        .body
        .held
        .iter()
        .filter(|(l, h)| wanted.get(l).is_none_or(|i| !same_object(&h.item, i)))
        .map(|(l, _)| *l)
        .collect();
    let mut gone: Vec<HeldShown> = gone_at
        .iter()
        .filter_map(|l| p.body.held.remove(l))
        .collect();
    // What it holds as before, held another way, or moved from another place.
    let mut parent = Vec::new();
    let mut describe = Vec::new();
    let mut new = Vec::new();
    for (&l, item) in &wanted {
        if let Some(h) = p.body.held.get_mut(&l) {
            if h.item.placement != item.placement {
                parent.push(l);
            }
            if other_changes(&h.item, item) {
                describe.push(l);
            }
            h.item = item.clone();
        } else if let Some(i) = gone
            .iter()
            .position(|h| same_object(&h.item, item) && !other_changes(&h.item, item))
        {
            let mut h = gone.remove(i);
            h.item = item.clone();
            p.body.held.insert(l, h);
            parent.push(l);
        } else {
            new.push(l);
        }
    }
    for h in &mut gone {
        msgs.push(wire::held_delete(h));
        w.federation.phase.phantoms.put_away(h.id);
    }
    for l in parent {
        msgs.extend(wire::held_parent(p, l));
    }
    for l in describe {
        msgs.extend(wire::held_obj_desc(p, l));
    }
    for l in new {
        let phantoms = &mut w.federation.phase.phantoms;
        let Some(id) = phantoms.held_id(slot) else {
            continue;
        };
        let seq = fresh(phantoms.next_instance());
        let item = wanted[&l].clone();
        p.body.held.insert(l, HeldShown { id, item, seq });
        if let Some(at) = &at {
            msgs.extend(wire::held_create(p, &pen, l, at));
        }
    }
    send_all(w, p, &msgs);
}

// ---- where it is and how it moves ----------------------------------------------------------------

/// What a state began, which is played once.
#[derive(Debug)]
struct Begun {
    actions: Vec<Action>,
    effects: Vec<Effect>,
    sounds: Vec<SoundPlayed>,
    jump: Option<[f64; 3]>,
}

/// A state as this world takes it, and what it began: nothing in it faster or louder than a player's
/// is, whatever its world says; a motion at no speed is none, and one that stands on the ground has
/// jumped nowhere.
fn at_the_door(mut s: State) -> (State, Begun) {
    let within = |v: Option<f64>| v.map(|v| v.clamp(-MOST_SPEED, MOST_SPEED));
    let m = &mut s.motion;
    for (command, speed) in [
        (&mut m.forward, &mut m.forward_speed),
        (&mut m.side, &mut m.side_speed),
        (&mut m.turn, &mut m.turn_speed),
    ] {
        *speed = within(*speed);
        if *speed == Some(0.0) {
            (*command, *speed) = (None, None);
        }
    }
    let mut actions = std::mem::take(&mut s.actions);
    actions.retain(|a| a.speed != Some(0.0));
    for a in &mut actions {
        a.speed = within(a.speed);
    }
    let mut effects = std::mem::take(&mut s.effects);
    for e in &mut effects {
        e.intensity = e.intensity.map(|v| v.clamp(0.0, 1.0));
    }
    let mut sounds = std::mem::take(&mut s.sounds);
    for a in &mut sounds {
        a.volume = a.volume.map(|v| v.clamp(0.0, 1.0));
    }
    let begun = Begun {
        actions,
        effects,
        sounds,
        jump: s.jump.take().filter(|_| !s.grounded),
    };
    (s, begun)
}

/// A phantom's state: kept, and shown to each client that holds the phantom.
fn take_state(w: &mut World, t: f64, slot: usize, p: &mut Phantom, state: State) {
    let (state, begun) = at_the_door(state);
    let was = p.state.take();
    let was_airborne = was.as_ref().is_some_and(|s| !s.grounded);
    let changed = was.as_ref().is_none_or(|s| s.motion != state.motion);
    if was.is_some() && changed {
        // Its new motion is shown as late as this state came.
        p.motion_lag = state.age;
    }
    if state.motion.forward == Some(MotionCommand::RunForward.0) {
        #[allow(clippy::cast_possible_truncation)] // within the speed bounds
        let rate = state.motion.forward_speed.unwrap_or(1.0).abs() as f32;
        p.run_rate = Some(rate);
    }
    if was.as_ref().is_some_and(|s| moves(&s.motion)) {
        // Should it stop now, its stop carries it on a little, wherever its place says it stopped.
        p.settle_until = t + SETTLE_SECS;
    }
    let left = !was_airborne && !state.grounded;
    let landed = was_airborne && state.grounded;
    p.state = Some(state);
    p.state_at = t;
    let last = p.spot.take().flatten().map(|s| s.at);
    let ph = &mut w.federation.phase;
    ph.phantoms.moved(slot, was.map(|s| s.cell), p);
    // Nothing more is done for one nobody holds.
    let Some(mover) = mover_of(w, p) else {
        return;
    };
    let Some(at) = spot_of(w, t, p, mover) else {
        // It stands where this world shows it nowhere.
        sight::hide_all(w, slot, p);
        return;
    };
    fades(t, p, &begun);
    // Moving on the ground, it is measured where its character is by now.
    let to = aimed(w, t, p, at, mover);
    let pen = Pen::of(w);
    let went = Went {
        moved: changed || !begun.actions.is_empty(),
        actions: &begun.actions,
        left,
        last,
    };
    let mut msgs = Vec::new();
    let falls = p.airborne() || at.walkable;
    if p.body.falls != falls {
        p.body.falls = falls;
        msgs.extend(wire::set_state(p));
    }
    if let Some(v) = begun.jump {
        take_off(p, &pen, &at.at, v, &went, t, &mut msgs);
    } else if p.airborne() {
        fly(p, &pen, &went, t, &mut msgs);
    } else if landed {
        land(p, &pen, &at.at, &went, t, &mut msgs);
    } else {
        go_to(p, &pen, &to.at, &went, t, &mut msgs);
    }
    let motion = msgs.iter().any(|m| m.opcode == GameMessageOpcode::Motion);
    let played = wire::played(p, &begun.effects, &begun.sounds);
    let there = p.reckoned(t).unwrap_or(at.at);
    for i in 0..p.body.viewers.len() {
        let v = p.body.viewers[i];
        for m in msgs.iter().chain(&played) {
            enqueue_send(w, v.session, m.clone());
        }
        if motion && stands(w, v.character).is_some_and(|body| out_of_reach(&body, &there)) {
            p.body.viewers[i].unplayed = true;
        }
    }
    let state = p.state.as_ref();
    if state.is_some_and(|s| s.grounded && moves(&s.motion)) {
        reach_far(w, t, p, &pen, &to);
    }
    wake_for(w, p);
}

/// Whether an effect or a motion a state began fades the phantom from its clients' sight, or brings
/// it back.
fn fades(t: f64, p: &mut Phantom, begun: &Begun) {
    if begun.actions.iter().any(|a| a.command == FADES_AWAY.0) {
        p.body.faded_at = Some(t);
    }
    for e in &begun.effects {
        if e.script == COMES_BACK.0 {
            p.body.faded_at = None;
        } else if FADES.iter().any(|f| f.0 == e.script) {
            p.body.faded_at = Some(t);
        }
    }
}

/// What a new state changed of how a phantom goes.
struct Went<'a> {
    /// Its motion changed, or it began one-shot motions: those are `actions`.
    moved: bool,
    actions: &'a [Action],
    /// It left the ground.
    left: bool,
    /// Where its state before put it.
    last: Option<PPosition>,
}

/// A phantom leaves the ground from `at`, at `velocity`: put there first when the clients have it
/// more than [`TAKE_OFF_NEAR`] from it (a glide would wait for its landing), then standing still in
/// its stance, so that the client keeps the velocity it is given, then that velocity; the client
/// flies it, and brings it down. The one-shot motions it began as it left go with its next motion
/// ([`fly`], [`land`]).
fn take_off(
    p: &mut Phantom,
    pen: &Pen,
    at: &PPosition,
    velocity: [f64; 3],
    went: &Went<'_>,
    t: f64,
    out: &mut Vec<GameMessage>,
) {
    let off = p
        .reckoned(t)
        .is_some_and(|r| across(&r, at) > TAKE_OFF_NEAR);
    p.sent(*at, t);
    let b = &mut p.body;
    b.walk = None;
    b.took_off = t;
    // Its takeoff shows it standing; its own motion is owed, and goes a moment later ([`wake`]),
    // for the client to play as it lands.
    b.owed = Some(went.actions.to_vec());
    b.flight = Some((*at, velocity));
    if off {
        out.extend(wire::position(p, at, true));
    }
    out.extend(wire::takeoff(p, pen));
    out.extend(wire::vector(p, velocity));
}

/// A phantom is in the air: no place on the ground, but its motion as it changes, which the client
/// plays once it lands. One that left the ground with no jump stays where it is until it lands; a
/// walk it was on ends with its landing. A change is not sent with its takeoff (the client keeps the
/// velocity only once it has left the ground): it goes with the next, the actions it began with it.
fn fly(p: &mut Phantom, pen: &Pen, went: &Went<'_>, t: f64, out: &mut Vec<GameMessage>) {
    if went.left {
        p.body.walk = None;
    }
    if went.moved {
        let owed = p.body.owed.get_or_insert_default();
        owed.extend_from_slice(went.actions);
    }
    if p.body.owed.is_some() && t - p.body.took_off >= IN_AIR_MOTION_SECS {
        out.extend(wire::motion(p, pen, &[]));
    }
}

/// A phantom lands at `at`: it takes its motion, and slides to its place, from where its own flight
/// brings it down. A client glides nothing in the air: it plays that motion and glides once it has
/// landed. It is put there instead, with none of its velocity left, when that flight has longer to
/// go than [`LANDS_LATE_SECS`], or never comes to that height (its character met something that this
/// world, or a body everything passes through, does not have in its way), and when its place is
/// farther than a walk from where it comes down, or, for one that fell with no jump, higher or lower
/// than a body walks. Its next places, while it comes to a stop, slide.
fn land(
    p: &mut Phantom,
    pen: &Pen,
    at: &PPosition,
    went: &Went<'_>,
    t: f64,
    out: &mut Vec<GameMessage>,
) {
    let near = |from: &PPosition| across(from, at) <= walk_range(at);
    let glides = match p.body.flight.take() {
        Some((from, v)) => {
            let below = global(&from).2 - global(at).2;
            flight_secs(v[2], below).is_some_and(|secs| {
                #[allow(clippy::cast_possible_truncation)] // a jump's few meters
                let (dx, dy) = ((v[0] * secs) as f32, (v[1] * secs) as f32);
                let left = p.body.took_off + secs - t;
                left <= LANDS_LATE_SECS && near(&moved_by(&from, dx, dy))
            })
        }
        None => p
            .body
            .reckon_from
            .is_none_or(|from| in_step(&from, at) && near(&from)),
    };
    if !glides {
        out.extend(wire::vector(p, [0.0; 3]));
    }
    out.extend(wire::motion(p, pen, went.actions));
    p.settle_until = t + SETTLE_SECS;
    p.sent(*at, t);
    out.extend(wire::position(p, at, !glides));
}

/// A phantom on the ground comes to stand at `at` (see [`step`]). A walk under way that this place
/// is not the end of is ended first, by its motion, unless a new walk takes its place (any movement
/// cancels a move-to). One on its way that its motion carries another way than its character's by
/// now, and does not turn, slides to its place, facing its way.
fn go_to(
    p: &mut Phantom,
    pen: &Pen,
    at: &PPosition,
    went: &Went<'_>,
    t: f64,
    out: &mut Vec<GameMessage>,
) {
    let Some(state) = p.state.clone() else {
        return;
    };
    let mut ending = false;
    if let Some(walk) = p.body.walk.as_mut() {
        if !went.moved && distance_sq(&walk.to, at) <= WALK_ARRIVE * WALK_ARRIVE {
            // Where it walks to already: it ends facing the newest way.
            walk.to.frame.rotation = at.frame.rotation;
            return;
        }
        p.body.walk = None;
        ending = true;
    }
    let from = went.last.or(p.body.reckon_from).unwrap_or(*at);
    let mut reckoned = p.reckoned(t).unwrap_or(*at);
    let going = if moves(&state.motion) && !p.unwalkable() {
        // The way the clients carry it: along its turn's arc while a turn turns it there.
        if p.body.reckon_spin == 0.0 {
            Going::Moving {
                velocity: p.velocity(state.heading),
                spin: 0.0,
            }
        } else {
            Going::Moving {
                velocity: p.velocity_now(t),
                spin: p.body.reckon_spin,
            }
        }
    } else if went.moved || p.unwalkable() || t < p.settle_until {
        // On ground too steep to walk, its motion carries it nowhere, nor would a walk: each place
        // slides it.
        Going::Settling
    } else {
        Going::Standing
    };
    // Its motion carries it on the way the clients have it facing, which only a turn of its motion
    // turns.
    let astray = matches!(going, Going::Moving { .. })
        && !turns(&state.motion)
        && between(heading_of(reckoned.frame.rotation), state.heading) > TURN;
    // How fast it went: from where the clients were last sent it, since then.
    let secs = t - p.body.sent_at;
    let on_leash = p.on_leash(t);
    let how = match step(&from, &reckoned, at, on_leash, going, secs, p.run_rate) {
        Step::Stay if astray => Step::Slide,
        how => how,
    };
    let motion_sent = ending && !matches!(how, Step::Walk { .. });
    if motion_sent {
        out.extend(wire::motion(p, pen, went.actions));
    }
    match how {
        Step::Stay => {
            // Carried on, at the height of its place: the client keeps it on the ground.
            reckoned.frame.origin.z = at.frame.origin.z;
            p.anchor(reckoned, t);
        }
        Step::Slide | Step::Place => {
            p.sent(*at, t);
            out.extend(wire::position(p, at, how == Step::Place));
        }
        Step::Walk { run_rate } => {
            let gap = across(&reckoned, at);
            let speed = run_rate.map_or(WALK_ANIM, |r| RUN_ANIM * f64::from(r));
            // Its clients carry it the whole way only from a position near enough.
            let near_enough = on_leash + gap <= leash(at);
            if !near_enough {
                out.extend(wire::position(p, &reckoned, false));
            }
            p.sent(*at, t);
            p.body.on_leash = if near_enough { on_leash + gap } else { gap };
            p.body.walk = Some(Walk {
                to: *at,
                ends_at: t + WALK_TURN_SECS + gap / speed + WALK_SPARE_SECS,
            });
            out.extend(wire::walk(p, pen, at, run_rate, state.heading, gap));
        }
    }
    if went.moved && !motion_sent {
        out.extend(wire::motion(p, pen, went.actions));
    }
}

// ---- clients that hold it far off ----------------------------------------------------------------

/// Where the local character `v`'s body stands, in its cell.
fn stands(w: &World, v: u32) -> Option<PPosition> {
    sight::stands(w, ObjectGuid::new(v)).map(|(_, at)| at)
}

/// Whether a client whose player stands at `body` has a phantom at `at` farther off than it moves
/// anything, or within [`SLIDE`] of that.
fn out_of_reach(body: &PPosition, at: &PPosition) -> bool {
    let reach = ACTIVE_RANGE - SLIDE;
    distance_sq(body, at) > reach * reach
}

/// Each client that holds a moving phantom farther from its player than the client moves anything
/// ([`ACTIVE_RANGE`]), by its new place `to` or by where the clients have it, or that had it that far
/// at its last place, is sent `to`: its client puts it there, as it puts any object that far off, and
/// it moves on by its motion from there once it is near enough. None is, when every client was sent a
/// place for it just now. But a client that `to` brings near enough, which has a change of its motion
/// still to play, has it created there again instead ([`renew`]).
fn reach_far(w: &mut World, t: f64, p: &mut Phantom, pen: &Pen, to: &Spot) {
    #[allow(clippy::float_cmp)] // the same moment, as it was stored
    let sent_now = p.body.sent_at == t;
    let reckoned = p.reckoned(t).unwrap_or(to.at);
    let mut place = None;
    for i in 0..p.body.viewers.len() {
        let v = p.body.viewers[i];
        let Some(body) = stands(w, v.character) else {
            continue;
        };
        let far = out_of_reach(&body, &to.at);
        let was_far = v.far || out_of_reach(&body, &reckoned);
        p.body.viewers[i].far = far;
        if !far {
            // A client that has it near plays its motion as it comes.
            p.body.viewers[i].unplayed = false;
            if was_far && v.unplayed && renew(w, p, pen, i, to) {
                continue;
            }
        }
        if !sent_now && (far || was_far) {
            if place.is_none() {
                place = wire::position(p, &to.at, false);
            }
            if let Some(m) = &place {
                enqueue_send(w, v.session, m.clone());
            }
        }
    }
}

/// A phantom deleted from the client of its viewer `i` and created there again at `at`, with what it
/// holds; false when the client's player has it selected (which would be lost), and nothing is sent.
/// A client plays a change of motion it was sent for an object too far off to move only once the
/// object comes near, the whole of it, all but standing still while it does: a phantom that starts
/// to run far off and runs in would come in that much late. A create starts it in its motion at
/// once, with nothing of the change left to play.
fn renew(w: &mut World, p: &mut Phantom, pen: &Pen, i: usize, at: &Spot) -> bool {
    let v = p.body.viewers[i];
    if sight::has_selected(w, v.character, p) {
        return false;
    }
    let creates = wire::creates(p, pen, &at.at);
    for m in wire::deletes(p).into_iter().chain(creates) {
        enqueue_send(w, v.session, m);
    }
    true
}

// ---- in time -------------------------------------------------------------------------------------

/// When `p` next has something due, if it has: a walk to end; in the air, the motion it owes since it
/// left the ground ([`IN_AIR_MOTION_SECS`] after); or, on the ground, to be created afresh.
fn due_at(p: &Phantom) -> Option<f64> {
    let walk = p.body.walk.map(|walk| walk.ends_at);
    let owed = owed_at(p);
    let afresh = p.body.afresh_at().filter(|_| !p.airborne());
    walk.into_iter().chain(owed).chain(afresh).reduce(f64::min)
}

/// When the motion `p` owes since it left the ground goes, while it is in the air.
fn owed_at(p: &Phantom) -> Option<f64> {
    let owes = p.airborne() && p.body.owed.is_some();
    owes.then_some(p.body.took_off + IN_AIR_MOTION_SECS)
}

/// The world looks at its phantoms again by the time `p` has something due.
pub(super) fn wake_for(w: &mut World, p: &Phantom) {
    let wake = &mut w.federation.phase.wake;
    *wake = due_at(p).map_or(*wake, |at| wake.min(at));
}

/// What is due by `t`: a phantom that faded and is still there, or whose look asks for it, is created
/// afresh; one in the air is sent the motion it owes, which its clients play as it lands; and a walk
/// whose time is up with no other motion since is ended, wherever it got to, by the phantom's motion
/// and a slide to its place, facing its way.
pub(super) fn wake(w: &mut World, t: f64) {
    if t < w.federation.phase.wake {
        return;
    }
    let is_due = |p: &Phantom| due_at(p).is_some_and(|at| t >= at);
    for slot in w.federation.phase.phantoms.slots(is_due) {
        with(w, slot, |w, p| {
            if owed_at(p).is_some_and(|at| t >= at) {
                let pen = Pen::of(w);
                let msgs: Vec<GameMessage> = wire::motion(p, &pen, &[]).into_iter().collect();
                send_all(w, p, &msgs);
            } else if !p.airborne() && p.body.afresh_at().is_some_and(|at| t >= at) {
                // Never in the air: one in the air is created afresh once it has landed.
                make_afresh(w, t, slot, p);
            } else if let Some(walk) = p.body.walk.take() {
                p.sent(walk.to, t);
                let pen = Pen::of(w);
                let msgs: Vec<GameMessage> = wire::motion(p, &pen, &[])
                    .into_iter()
                    .chain(wire::position(p, &walk.to, false))
                    .collect();
                send_all(w, p, &msgs);
            }
        });
    }
    let ph = &mut w.federation.phase;
    let next = ph.phantoms.iter().filter_map(|(_, p)| due_at(p));
    ph.wake = next.fold(f64::INFINITY, f64::min);
}

// ---- what it says --------------------------------------------------------------------------------

/// A line the character of `who` said where it stands: each player whose client holds its phantom
/// (none's does of a character its player squelches or the operator blocks), within local hearing of
/// it (96 meters; in a dungeon, its block), hears it from the phantom. A character, and a world, that
/// say more than their pace are not heard for it.
fn say(w: &mut World, t: f64, who: &Address, how: Speech, text: &str) {
    let ph = &w.federation.phase;
    let Some(slot) = ph.phantoms.slot_of(&who.key()) else {
        return;
    };
    let text = sanitize_line(text);
    if text.is_empty() {
        return;
    }
    with(w, slot, |w, p| {
        let (Some(id), Some(there)) = (p.body.id, p.reckoned(t)) else {
            return;
        };
        let own = p
            .says
            .get_or_insert_with(|| Bucket::new(times(SAYS_PER_CHARACTER, SAYS_OVER), t));
        let world = w
            .federation
            .phase
            .says
            .entry(who.world().to_owned())
            .or_insert_with(|| Bucket::new(times(SAYS_PER_WORLD, SAYS_OVER), t));
        if !own.has(t) || !world.take(t) {
            return;
        }
        own.take(t);
        let heritage = p.details.as_ref().and_then(|d| d.heritage);
        let olthoi = heritage.is_some_and(|h| OLTHOI.contains(&h));
        let msg = line(id.0, &who.to_string(), how, &text, olthoi);
        let dungeon = !sees_outdoors(w, there.cell.0);
        let range = f64::from(LOCAL_BROADCAST_RANGE);
        for v in &p.body.viewers {
            let hears = stands(w, v.character).is_some_and(|here| {
                distance_sq(&here, &there) <= range * range
                    && (!dungeon || block_of(here.cell.0) == block_of(there.cell.0))
            });
            if hears {
                enqueue_send(w, v.session, msg.clone());
            }
        }
    });
}

/// A line as any player's nearby is shown: `Communication_HearSpeech` (`0x02BB`),
/// `Communication_HearEmote` (`0x01E0`) or `Communication_HearSoulEmote` (`0x01E2`). What an Olthoi
/// player says and does goes with [`OLTHOI_MARK`] after its name, as on its own world: the client
/// takes the mark off, and shows the words only to a player of its kind, any other garbled ones (a
/// soul emote everybody understands, and the client marks it so itself).
fn line(id: u32, name: &str, how: Speech, text: &str, olthoi: bool) -> GameMessage {
    use crate::network::game_messages::messages::{
        game_message_emote_text::game_message_emote_text,
        game_message_hear_speech::game_message_hear_speech,
        game_message_soul_emote::game_message_soul_emote,
    };
    let mark = if olthoi { OLTHOI_MARK } else { "" };
    let marked = format!("{name}{mark}");
    match how {
        Speech::Say => game_message_hear_speech(text, &marked, id, ChatMessageType::Speech),
        Speech::Emote => game_message_emote_text(id, &marked, text),
        Speech::SoulEmote => game_message_soul_emote(id, name, text),
    }
}
