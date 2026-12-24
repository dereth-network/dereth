//! The characters of other worlds this world has heard of, what each one's clients here hold of it,
//! and where those clients have it by now.

use std::collections::{BTreeMap, HashMap};

use dereth_network_protocol::limits::Bucket;
use dereth_network_protocol::phase::{
    block_of, Action, Details, HeldItem, Look, PhaseState as State, MAX_HANDED,
};
use dereth_network_protocol::Address;
use dereth_primitives::num::math;
use dereth_primitives::{ObjectId, Position as PPosition};
use empyrean_net::SessionId;

use super::ground::Spot;
use super::motion::{
    arc, heading_of, moved_by, moves, on_ground, rotation_of, spin_of, turned_by, velocity_of,
    LAG_SECS,
};
use super::shown::Shown;
use crate::network::sequence::sequence_manager::SequenceManager;
use crate::network::sequence::sequence_type::SequenceType;
use crate::network::sequence::u_short_sequence::UShortSequence;

/// The most characters of other worlds the world holds at once: what it is told of one more is
/// dropped. A few more than the hub hands it ([`MAX_HANDED`]), since one may come just before the
/// one that made room for it goes.
pub const MAX_PHANTOMS: usize = MAX_HANDED + 500;

/// A phantom is created afresh for the clients that hold it at most this often, in seconds: a look
/// that asks for it waits; and one that faded from sight and is still there this long after is.
pub const AFRESH_SECS: f64 = 5.0;

/// A character of another world, as the hub handed it, and what this world's clients hold of it.
#[derive(Debug)]
pub(super) struct Phantom {
    pub who: Address,
    /// Its identity key.
    pub key: String,
    /// When the hub last said anything of it.
    pub heard: f64,
    /// Its look, what its world shares of it and what it holds, as its world last said them.
    pub look: Option<Look>,
    pub details: Option<Details>,
    pub held: Vec<HeldItem>,
    /// Its latest state, without what it began, and when it came.
    pub state: Option<State>,
    pub state_at: f64,
    /// How late its motion is shown here: the age of the state that began it, as it came (0 when
    /// none was seen begin). Its places are aimed as late, so that it stops where its character did.
    pub motion_lag: f64,
    /// Its character's run rate, as its latest running state gave it.
    pub run_rate: Option<f32>,
    /// Until when it is still coming to a stop: it stopped moving, or landed, since.
    pub settle_until: f64,
    /// Where its latest state puts it here (nowhere, when this world shows it nowhere): worked out
    /// only once there is somebody to see it.
    pub spot: Option<Option<Spot>>,
    /// Not before this is it tried again for an id: its world had brought all the new names it may.
    pub name_again_at: f64,
    /// How often it is heard say something here.
    pub says: Option<Bucket>,
    pub body: Body,
}

/// What the clients that hold a phantom hold of it: one object, the same for each of them. A
/// phantom nobody holds has none, and is a new object when somebody comes near.
#[derive(Debug, Default)]
pub(super) struct Body {
    /// Its stand-in id, once it has been shown.
    pub id: Option<ObjectId>,
    /// The clients that hold it.
    pub viewers: Vec<Viewer>,
    /// Its look as they have it.
    pub shown: Option<Shown>,
    /// What it holds as they have it, by the place it is held.
    pub held: BTreeMap<u32, HeldShown>,
    /// Its own sequences, as any object keeps them.
    pub seq: SequenceManager,
    /// When it was last created afresh for all of them; whether its look changed since so that it
    /// must be again; and when an effect or a motion faded it from sight, until another brings it
    /// back.
    pub made_at: f64,
    pub look_owed: bool,
    pub faded_at: Option<f64>,
    /// When they were last sent a place for it: created, slid or put there, or sent walking.
    pub sent_at: f64,
    /// Where they have it: where they were last told it stands (where it was created, slid or put,
    /// or sent walking to), or where its motion had carried it from there when a state last came;
    /// with when, and the velocity its motion carries it at since, east and north in meters a
    /// second.
    pub reckon_from: Option<PPosition>,
    pub reckon_at: f64,
    pub reckon_v: (f64, f64),
    /// How fast its motion turns it and the way it goes, as they turn it, in degrees a second
    /// clockwise: none while its motion does not turn it.
    pub reckon_spin: f64,
    /// How far its motion, its walks and its flights had carried it by then since the last position
    /// they were sent for it: they carry it only so far from that.
    pub on_leash: f64,
    /// The walk it is on.
    pub walk: Option<Walk>,
    /// Whether it falls where nothing holds it up, as its physics state says: always but on ground
    /// too steep to walk, where it would slide.
    pub falls: bool,
    /// Where they were told it left the ground, and the velocity it left with; and when.
    pub flight: Option<(PPosition, [f64; 3])>,
    pub took_off: f64,
    /// A change of its motion in the air that waits to go: the one-shot motions it began.
    pub owed: Option<Vec<Action>>,
}

impl Body {
    /// When it is to be created afresh for all that hold it, if it is: [`AFRESH_SECS`] after it was
    /// last, when its look asks for that, or after it faded.
    pub fn afresh_at(&self) -> Option<f64> {
        let look = self.look_owed.then_some(self.made_at + AFRESH_SECS);
        let faded = self.faded_at.map(|t| t + AFRESH_SECS);
        look.into_iter().chain(faded).reduce(f64::min)
    }
}

/// A client that holds a phantom.
#[derive(Debug, Clone, Copy)]
pub(super) struct Viewer {
    /// The local character it plays, and its session.
    pub character: u32,
    pub session: SessionId,
    /// It holds the phantom farther from its player than a client moves anything, as its last place
    /// had it: there it stands still, whatever its motion, until it is sent a place.
    pub far: bool,
    /// It was sent a change of the phantom's motion while it held it that far: there the client
    /// plays no motion either, and plays the change only once it comes near, the whole of it, all
    /// but standing still while it does.
    pub unplayed: bool,
}

/// A walk a phantom was sent on, until another motion ends it or its time is up.
#[derive(Debug, Clone, Copy)]
pub(super) struct Walk {
    /// Where it walks to, facing the way it is to end.
    pub to: PPosition,
    /// When it should have arrived, turns and all.
    pub ends_at: f64,
}

/// An item a phantom holds, as its clients have it.
#[derive(Debug)]
pub(super) struct HeldShown {
    /// Its id, of the block kept for held objects.
    pub id: ObjectId,
    pub item: HeldItem,
    /// Its own sequences, as any object keeps them.
    pub seq: SequenceManager,
}

/// Fresh sequences for an object under the stamp `instance`: a client takes an object under a new
/// stamp as a new one, and a message about the one before it as stale. The others start where
/// chance puts them, as those of an object that has moved and changed for a while, so that a client
/// shown it later cannot tell whether another holds it already.
pub(super) fn fresh(instance: u16) -> SequenceManager {
    let mut seq = SequenceManager::new();
    seq.set_sequence(
        SequenceType::ObjectInstance,
        Box::new(UShortSequence::new(instance, u16::MAX)),
    );
    let mut chance = [0u8; 16];
    let _ = getrandom::fill(&mut chance);
    let at = |i: usize| u16::from_le_bytes([chance[2 * i], chance[2 * i + 1]]);
    for (i, kind) in [
        SequenceType::ObjectPosition,
        SequenceType::ObjectMovement,
        SequenceType::ObjectState,
        SequenceType::ObjectVector,
        SequenceType::ObjectTeleport,
        SequenceType::ObjectServerControl,
        SequenceType::ObjectForcePosition,
        SequenceType::ObjectVisualDesc,
    ]
    .into_iter()
    .enumerate()
    {
        seq.set_sequence(kind, Box::new(UShortSequence::new(at(i), u16::MAX)));
    }
    // Not the motion sequence: a client takes a new object's actions from its first, and drops one
    // stamped far ahead of that, so it starts where any object's does.
    seq
}

impl Phantom {
    fn new(who: &Address, key: String, t: f64) -> Self {
        Self {
            who: who.clone(),
            key,
            heard: t,
            look: None,
            details: None,
            held: Vec::new(),
            state: None,
            state_at: t,
            motion_lag: 0.0,
            run_rate: None,
            settle_until: f64::NEG_INFINITY,
            spot: None,
            name_again_at: f64::NEG_INFINITY,
            says: None,
            body: Body::default(),
        }
    }

    /// Whether its character is in the air (a jump or a fall), as its latest state said.
    pub fn airborne(&self) -> bool {
        self.state.as_ref().is_some_and(|s| !s.grounded)
    }

    /// Where its latest state puts it here, once that was worked out and it is anywhere.
    fn stands(&self) -> Option<&Spot> {
        self.spot.as_ref().and_then(Option::as_ref)
    }

    /// Whether it stands on this world's ground where the ground is too steep to walk: the client
    /// moves no body there by its motion, so its motion carries it nowhere.
    pub fn unwalkable(&self) -> bool {
        self.stands().is_some_and(|s| !s.walkable)
    }

    /// The velocity across the ground its motion carries it at, facing `heading`: slower up the
    /// slope of the land it stands on.
    pub fn velocity(&self, heading: f64) -> (f64, f64) {
        self.state.as_ref().map_or((0.0, 0.0), |s| {
            on_ground(
                velocity_of(&s.motion, heading, self.run_rate),
                self.stands().and_then(|s| s.land),
            )
        })
    }

    /// Its state as its clients play it: its motion as the motion table it wears has it.
    pub fn playing(&self) -> Option<State> {
        let state = self.state.as_ref()?;
        Some(match &self.body.shown {
            Some(shown) => shown.playing(state),
            None => state.clone(),
        })
    }

    /// The clients that hold it have it at `at` at `t`: where they have it from then on, carried by
    /// the motion of its state (not on ground too steep to walk).
    pub fn anchor(&mut self, at: PPosition, t: f64) {
        let carried = self
            .state
            .as_ref()
            .is_some_and(|s| s.grounded && !self.unwalkable() && moves(&s.motion));
        let (velocity, spin) = if carried {
            // It goes the way it faces where they have it.
            let heading = heading_of(at.frame.rotation);
            (self.velocity(heading), self.spin())
        } else {
            ((0.0, 0.0), 0.0)
        };
        let on_leash = self.on_leash(t);
        let b = &mut self.body;
        b.on_leash = on_leash;
        b.reckon_from = Some(at);
        b.reckon_at = t;
        b.reckon_v = velocity;
        b.reckon_spin = spin;
    }

    /// How fast its latest state's motion turns it, as the client turns it, in degrees a second
    /// clockwise: its turn's speed (a turn to the left turning it the other way) times its motion
    /// table's rate; none when its motion does not turn it, or stands on ground too steep to walk,
    /// or in the air.
    pub fn spin(&self) -> f64 {
        match &self.state {
            Some(s) if s.grounded && !self.unwalkable() => {
                let shown = self.body.shown.as_ref();
                let rate = shown.map_or(super::motion::TURN_RATE, |l| l.turn_rate(s.motion.stance));
                spin_of(&s.motion, rate)
            }
            _ => 0.0,
        }
    }

    /// The velocity its motion carries it at where the clients have it at `t`, east and north in
    /// meters a second: as it was when they were last told, turned as far as its turn turned it
    /// since.
    pub fn velocity_now(&self, t: f64) -> (f64, f64) {
        let b = &self.body;
        turned_by(b.reckon_v, b.reckon_spin * (t - b.reckon_at).max(0.0))
    }

    /// How long its character has gone on by `t` from the place its latest state gives, as late as
    /// its motion is shown here: the age its world gave that place and the time since the state came,
    /// less the lag of its motion ([`Self::motion_lag`]); none below 0, at most [`LAG_SECS`] (as long
    /// as a place may lag a moving phantom). A world that gives no age gives 0.
    pub fn gone_on(&self, t: f64) -> f64 {
        let age = self.state.as_ref().map_or(0.0, |s| s.age);
        (age + (t - self.state_at) - self.motion_lag).clamp(0.0, LAG_SECS)
    }

    /// How far the clients that hold it have carried it by `t` since the last position they were sent
    /// for it.
    pub fn on_leash(&self, t: f64) -> f64 {
        let b = &self.body;
        let speed = math::hypot(b.reckon_v.0, b.reckon_v.1);
        b.on_leash + speed * (t - b.reckon_at).max(0.0)
    }

    /// The clients that hold it were sent it at `at` at `t` (created, slid or put there):
    /// [`Self::anchor`], and when.
    pub fn sent(&mut self, at: PPosition, t: f64) {
        self.anchor(at, t);
        self.body.sent_at = t;
        self.body.on_leash = 0.0;
    }

    /// Where the clients that hold it have it at `t`: where they were last told it stands, carried
    /// on by its motion since, along the arc its turn carries it on and facing as far round.
    #[allow(clippy::cast_possible_truncation)] // meters
    pub fn reckoned(&self, t: f64) -> Option<PPosition> {
        let b = &self.body;
        let from = b.reckon_from?;
        let secs = (t - b.reckon_at).max(0.0);
        let (de, dn) = arc(b.reckon_v, b.reckon_spin, secs);
        let mut at = moved_by(&from, de as f32, dn as f32);
        if b.reckon_spin != 0.0 {
            at.frame.rotation = rotation_of(
                (heading_of(from.frame.rotation) + b.reckon_spin * secs).rem_euclid(360.0),
            );
        }
        Some(at)
    }
}

/// Where a phantom's latest state puts it, by the block it is in: enough to tell who may see it
/// without looking the phantom up.
#[derive(Debug, Clone, Copy)]
pub(super) struct Near {
    pub slot: usize,
    pub cell: u32,
    pub at: [f32; 3],
}

/// Every phantom the world holds. Each has a slot, the same as long as the world holds it.
#[derive(Debug, Default)]
pub(super) struct Phantoms {
    slots: Vec<Option<Box<Phantom>>>,
    free: Vec<usize>,
    by_key: HashMap<String, usize>,
    /// By the ids their clients know them and what they hold by.
    by_id: HashMap<u32, usize>,
    held_by_id: HashMap<u32, usize>,
    held_next: u32,
    /// Those with a look and a state, by the block they stand in.
    by_block: HashMap<u16, Vec<Near>>,
    /// The stamp of the object last created.
    instance: u16,
}

impl Phantoms {
    /// None, but the stamps and ids of what is held go on from where they were: clients may still
    /// hold what was given them.
    pub fn anew(&self) -> Self {
        Self {
            instance: self.instance,
            held_next: self.held_next,
            ..Self::default()
        }
    }

    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }

    pub fn slot_of(&self, key: &str) -> Option<usize> {
        self.by_key.get(key).copied()
    }

    pub fn get(&self, slot: usize) -> Option<&Phantom> {
        self.slots.get(slot)?.as_deref()
    }

    pub fn iter(&self) -> impl Iterator<Item = (usize, &Phantom)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((i, p.as_deref()?)))
    }

    /// The slots of those `of` picks.
    pub fn slots(&self, of: impl Fn(&Phantom) -> bool) -> Vec<usize> {
        self.iter().filter(|(_, p)| of(p)).map(|(i, _)| i).collect()
    }

    /// The slot of `who`, given one when the world holds it not yet and has room.
    pub fn slot_for(&mut self, who: &Address, t: f64) -> Option<usize> {
        let key = who.key();
        if let Some(slot) = self.slot_of(&key) {
            return Some(slot);
        }
        if self.len() >= MAX_PHANTOMS {
            return None;
        }
        let p = Some(Box::new(Phantom::new(who, key.clone(), t)));
        let slot = match self.free.pop() {
            Some(slot) => {
                self.slots[slot] = p;
                slot
            }
            None => {
                self.slots.push(p);
                self.slots.len() - 1
            }
        };
        self.by_key.insert(key, slot);
        Some(slot)
    }

    /// Takes a phantom out to work on, to be given back with [`Self::give_back`].
    pub fn take(&mut self, slot: usize) -> Option<Box<Phantom>> {
        self.slots.get_mut(slot)?.take()
    }

    pub fn give_back(&mut self, slot: usize, p: Box<Phantom>) {
        self.slots[slot] = Some(p);
    }

    /// Those standing in `block`.
    pub fn standing_in(&self, block: u16) -> &[Near] {
        self.by_block.get(&block).map_or(&[], Vec::as_slice)
    }

    /// The phantom `p` in `slot` stands where its state says now, having stood in the cell `was`.
    #[allow(clippy::cast_possible_truncation)] // meters, within the state's bounds
    pub fn moved(&mut self, slot: usize, was: Option<u32>, p: &Phantom) {
        let now = match (&p.look, &p.state) {
            (Some(_), Some(s)) => Some(Near {
                slot,
                cell: s.cell,
                at: [s.x as f32, s.y as f32, s.z as f32],
            }),
            _ => None,
        };
        let block = now.map(|n| block_of(n.cell));
        let was = was.map(block_of);
        if let Some(n) = now.filter(|_| was == block) {
            let near = self.by_block.entry(block_of(n.cell)).or_default();
            match near.iter_mut().find(|n| n.slot == slot) {
                Some(old) => *old = n,
                None => near.push(n),
            }
            return;
        }
        if let Some(b) = was {
            self.left(slot, b);
        }
        if let Some(n) = now {
            self.by_block.entry(block_of(n.cell)).or_default().push(n);
        }
    }

    fn left(&mut self, slot: usize, block: u16) {
        if let Some(near) = self.by_block.get_mut(&block) {
            near.retain(|n| n.slot != slot);
            if near.is_empty() {
                self.by_block.remove(&block);
            }
        }
    }

    /// The phantom in `slot`, held by nobody by now, is forgotten.
    pub fn forget(&mut self, slot: usize) {
        let Some(p) = self.take(slot) else {
            return;
        };
        self.free.push(slot);
        self.by_key.remove(&p.key);
        if let Some(s) = &p.state {
            self.left(slot, block_of(s.cell));
        }
        self.unname(&p.body);
    }

    /// The ids of a body nobody holds any more name nothing.
    pub fn unname(&mut self, body: &Body) {
        if let Some(id) = body.id {
            self.by_id.remove(&id.0);
        }
        for h in body.held.values() {
            self.held_by_id.remove(&h.id.0);
        }
    }

    /// The id `id` names the phantom in `slot`.
    pub fn name(&mut self, id: ObjectId, slot: usize) {
        self.by_id.insert(id.0, slot);
    }

    /// The phantom an id names: its own, or that of an item it holds.
    pub fn named(&self, id: u32) -> Option<usize> {
        let slot = self.by_id.get(&id).or_else(|| self.held_by_id.get(&id));
        slot.copied()
    }

    /// The stamp of the next object created: each one its own.
    pub fn next_instance(&mut self) -> u16 {
        self.instance = self.instance.wrapping_add(1);
        self.instance
    }

    /// A free id of the block kept for held objects, for an item the phantom in `slot` holds.
    pub fn held_id(&mut self, slot: usize) -> Option<ObjectId> {
        use dereth_network_protocol::standin::{HELD_FIRST, HELD_LAST};
        let span = HELD_LAST - HELD_FIRST + 1;
        for step in 0..span.min(1 << 16) {
            let id = HELD_FIRST + (self.held_next.wrapping_add(step) % span);
            if let std::collections::hash_map::Entry::Vacant(e) = self.held_by_id.entry(id) {
                e.insert(slot);
                self.held_next = (id - HELD_FIRST + 1) % span;
                return Some(ObjectId(id));
            }
        }
        None
    }

    /// An item's id names nothing any more.
    pub fn put_away(&mut self, id: ObjectId) {
        self.held_by_id.remove(&id.0);
    }
}

#[cfg(test)]
mod tests {
    use dereth_network_protocol::phase::Motion;
    use dereth_primitives::space::{Frame, Vec3};
    use dereth_primitives::CellId;

    use super::super::motion::TURN_RATE;
    use empyrean_entity::enums::MotionCommand;

    use super::*;

    fn who(name: &str) -> Address {
        Address::parse(&format!("{name}@frost")).expect("an address")
    }

    fn standing(name: &str, cell: u32, x: f64) -> State {
        State {
            who: who(name),
            cell,
            x,
            y: 110.0,
            z: 94.0,
            heading: 90.0,
            motion: Motion::standing(),
            grounded: true,
            actions: Vec::new(),
            effects: Vec::new(),
            sounds: Vec::new(),
            jump: None,
            age: 0.0,
        }
    }

    fn look(name: &str) -> Look {
        Look {
            who: who(name),
            setup: 0x0200_0001,
            motion_table: 0x0900_0001,
            sound_table: None,
            effect_table: None,
            palette: None,
            subpalettes: Vec::new(),
            textures: Vec::new(),
            parts: Vec::new(),
            scale: None,
        }
    }

    /// Divergence: V-phasing
    ///
    /// A running phantom whose motion turns it is reckoned along its arc and facing as far round,
    /// from where its clients were last told it stands: turning right at 1.5 times a player's rate,
    /// 129 degrees a second; to the left, the other way round. On ground too steep to walk, and in
    /// the air, its motion neither turns nor carries it.
    /// Spec: world behaviour: where it goes: a turn in its motion turns the way it goes as the client
    /// turns it, so that it goes along an arc.
    #[test]
    fn a_running_phantom_that_turns_is_reckoned_along_its_arc() {
        let mut p = Phantom::new(&who("Zed"), "zed@frost".into(), 0.0);
        let mut state = standing("Zed", 0xA9B4_0019, 70.0);
        state.motion = Motion {
            forward: Some(MotionCommand::RunForward.0),
            turn: Some(MotionCommand::TurnRight.0),
            turn_speed: Some(1.5),
            ..Motion::standing()
        };
        p.state = Some(state);
        let spin = 1.5 * TURN_RATE.to_degrees();
        assert!((p.spin() - spin).abs() < 1e-9, "{}", p.spin());
        let from = PPosition::new(
            CellId(0xA9B4_0019),
            Frame::new(Vec3::new(70.0, 110.0, 94.0), rotation_of(90.0)),
        );
        p.anchor(from, 10.0);
        let there = p.reckoned(10.5).expect("reckoned");
        let (e, n) = arc((4.0, 0.0), spin, 0.5);
        let o = there.frame.origin;
        assert!(
            (f64::from(o.x) - (70.0 + e)).abs() < 1e-3
                && (f64::from(o.y) - (110.0 + n)).abs() < 1e-3,
            "{o:?}"
        );
        let facing = heading_of(there.frame.rotation);
        assert!((facing - (90.0 + spin * 0.5)).abs() < 0.01, "{facing}");

        let state = p.state.as_mut().expect("a state");
        state.motion.turn = Some(MotionCommand::TurnLeft.0);
        assert!((p.spin() + spin).abs() < 1e-9, "to the left");
        p.spot = Some(Some(Spot {
            at: from,
            walkable: false,
            land: None,
        }));
        assert!(p.spin() == 0.0, "too steep");
        p.anchor(from, 20.0);
        assert_eq!(p.reckoned(25.0), Some(from));
        p.spot = None;
        p.state.as_mut().expect("a state").grounded = false;
        p.anchor(from, 30.0);
        assert_eq!(p.reckoned(35.0), Some(from), "in the air");
    }

    /// Divergence: V-phasing
    ///
    /// A phantom is found by the block it stands in once it has both a look and a state, once, in
    /// the block of its latest state alone; forgotten, it is found nowhere, no id names it, and its
    /// slot goes to the next one heard of.
    #[test]
    fn a_phantom_is_found_in_the_block_it_stands_in_and_nowhere_once_forgotten() {
        let mut ph = Phantoms::default();
        let slot = ph.slot_for(&who("Ann"), 0.0).expect("room");
        assert_eq!(ph.slot_for(&who("Ann"), 1.0), Some(slot), "the same one");
        let place = |ph: &mut Phantoms, state: Option<State>, seen: bool| {
            let mut p = ph.take(slot).expect("Ann");
            let was = p.state.as_ref().map(|s| s.cell);
            p.state = state.or(p.state);
            if seen {
                p.look = Some(look("Ann"));
            }
            ph.moved(slot, was, &p);
            ph.give_back(slot, p);
        };
        let standing_in = |ph: &Phantoms, block| ph.standing_in(block).len();
        place(&mut ph, Some(standing("Ann", 0xA9B4_0019, 70.0)), false);
        assert_eq!(standing_in(&ph, 0xA9B4), 0, "it has no look yet");
        place(&mut ph, None, true);
        assert_eq!(standing_in(&ph, 0xA9B4), 1);
        place(&mut ph, Some(standing("Ann", 0xA9B4_0019, 75.0)), false);
        assert_eq!(standing_in(&ph, 0xA9B4), 1, "moved, and there once");
        assert!((ph.standing_in(0xA9B4)[0].at[0] - 75.0).abs() < 1e-6);
        place(&mut ph, Some(standing("Ann", 0xAAB4_0001, 1.0)), false);
        assert_eq!((standing_in(&ph, 0xA9B4), standing_in(&ph, 0xAAB4)), (0, 1));

        ph.name(ObjectId(0x6000_0001), slot);
        let item = ph.held_id(slot).expect("an id");
        assert_eq!(ph.named(0x6000_0001), Some(slot));
        assert_eq!(ph.named(item.0), Some(slot));
        let mut p = ph.take(slot).expect("Ann");
        p.body.id = Some(ObjectId(0x6000_0001));
        let seq = fresh(ph.next_instance());
        let held = HeldShown {
            id: item,
            item: HeldItem {
                location: 1,
                placement: 1,
                name: "Sword".into(),
                setup: 0x0200_0001,
                palette: None,
                subpalettes: Vec::new(),
                textures: Vec::new(),
                parts: Vec::new(),
                scale: None,
                translucency: None,
            },
            seq,
        };
        p.body.held.insert(1, held);
        ph.give_back(slot, p);
        ph.forget(slot);
        assert!(ph.is_empty() && ph.get(slot).is_none());
        assert_eq!(standing_in(&ph, 0xAAB4), 0);
        assert_eq!((ph.named(0x6000_0001), ph.named(item.0)), (None, None));
        assert_eq!(ph.slot_for(&who("Bob"), 2.0), Some(slot), "its slot again");
    }

    /// Divergence: V-phasing
    ///
    /// The world holds only so many characters of other worlds: one more has no place until another
    /// is forgotten.
    #[test]
    fn the_world_holds_only_so_many_phantoms() {
        let mut ph = Phantoms::default();
        for i in 0..MAX_PHANTOMS {
            let name: String = format!("{i:04}")
                .bytes()
                .map(|b| char::from(b'a' + b - b'0'))
                .collect();
            assert!(ph.slot_for(&who(&name), 0.0).is_some(), "{name}");
        }
        assert_eq!(ph.slot_for(&who("Zed"), 0.0), None);
        ph.forget(7);
        assert_eq!(ph.slot_for(&who("Zed"), 0.0), Some(7));
    }

    /// Divergence: V-phasing
    ///
    /// Phantoms let go without a word to the clients, which hold them still, are followed by newer
    /// ones: their stamps, and the ids of what they hold, go on from the last given.
    #[test]
    fn phantoms_let_go_without_a_word_are_followed_by_newer_ones() {
        let mut ph = Phantoms::default();
        let slot = ph.slot_for(&who("Ann"), 0.0).expect("room");
        let stamp = [ph.next_instance(), ph.next_instance()][1];
        let held = ph.held_id(slot).expect("an id");
        let mut ph = ph.anew();
        assert!(ph.is_empty() && ph.named(held.0).is_none());
        assert_eq!(ph.next_instance(), stamp + 1);
        let slot = ph.slot_for(&who("Ann"), 1.0).expect("room");
        assert_eq!(ph.held_id(slot).map(|id| id.0), Some(held.0 + 1));
    }
}
