//! Phasing: the hub's routing of the phase messages (`docs/network/02-link-protocol.md` section
//! 11, `05-hub.md` section 3).
//!
//! Each phasing world (one whose link sent a view) names the blocks its phased characters can see.
//! Two phasing worlds see each other when they run the same game, are in one phase group (the
//! hub's operator puts a world in one; every world in none is in one together) and neither keeps
//! the other apart. A world is told which blocks of its own view another world that sees it views
//! too, its *watched* blocks, and which worlds those it sees are, and sends where its characters
//! stand there; the hub hands each world the states in the blocks it views, each character's look
//! first (and what its world shares of it and what it holds after the look), and tells it when a
//! character it was handed is no longer in its view.
//!
//! It hands a world at most [`MAX_PER_BLOCK`] characters standing in one block, and [`MAX_HANDED`]
//! in all, and the worlds they are of share those places: a free one goes to a character of the
//! world with the fewest there, and one that waits takes the place of the latest comer of the world
//! with the most.
//!
//! What goes to a world goes at its pace and as its link has room, each message as full as what
//! waits makes it: nothing is put together before a message may go, so a world that is sent all it
//! can take costs the hub no more than one that is not. When more waits than the pace carries, the
//! kinds of message take turns, and within a kind so do the worlds its characters are of
//! ([`Line`]), each character's latest in the place its first took. Local lines go ahead of
//! everything else, held to a pace of their own. A state goes on as old as its place is when it
//! goes: the time it waited here is added to the age its world gave it.
//!
//! The hub keeps, in memory alone and while each world's link lasts, its view and each of its
//! characters' latest state, look, details and held items: never a place a character stood before,
//! never a line once handed on, never written, never logged. Nothing here reads a clock: each call
//! passes the time.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

use dereth_network_protocol::limits::{Bucket, Rate};
use dereth_network_protocol::phase::{
    age_of, Details, Filling, Held, Look, PhaseMessage, PhaseState, FORGET_SECS, MAX_BLOCKED,
    MAX_HANDED, PACE, SAYS_PER_CHARACTER, SAYS_PER_WORLD, SAY_WAITS_SECS, VIEW_EVERY_SECS,
    WATCHED_EVERY_SECS,
};
use dereth_network_protocol::wire::ErrorCode;
use dereth_network_protocol::{Address, Game};
use serde::Serialize;

use crate::turns::{world_of, ByKey, ByWorld, Key, Line, WorldMark};

/// The most characters the hub keeps for one world: a state or a look of one more is dropped.
pub const MAX_CHARACTERS: usize = 2_000;
/// The most characters standing in one block the hub hands one world: one more waits for a place
/// there.
pub const MAX_PER_BLOCK: usize = 50;
/// The messages of looks, details and held items a world may send at once, apart from its states:
/// one that comes up sends every character's, and none is lost. Past it they come at its pace.
pub const LOOKS_AT_ONCE: f64 = 200.0;
/// The most local lines waiting for one world: past it, the oldest goes nowhere.
pub const MAX_LINES_WAITING: usize = 200;
/// A world sent nothing of a character for this long, in seconds, is sent its look again before
/// its next state, as it may have forgotten the character.
pub const LOOK_AFTER_SILENCE_SECS: f64 = 25.0;
/// A block stays watched for this long, in seconds, after the last other world viewing it leaves
/// it: one who walks back and forth over a block's edge has no look sent again and again.
pub const LINGER_SECS: f64 = 30.0;
/// How often the hub hands a world one character's look, its details and its held items, each
/// apart: a few changes in a row at once (a weapon put away and another drawn), and past them the
/// latest alone as its time comes.
pub const CHANGES: Rate = Rate {
    burst: 3.0,
    per_sec: 1.0,
};
/// Two states of one character go to one world no closer together than this, in seconds: the later
/// waits, and takes in what comes meanwhile. A world sends them a little farther apart itself, so
/// this holds back only one that does not, or two that caught up with each other on the way.
pub const STATES_APART_SECS: f64 = 0.15;
/// How often a world is handed again a character that went from it by its own doing or its world's
/// (said went, walked out of the view, gave up its place, or its world stopped phasing, kept the
/// world apart, changed its game or lost its link), making its phantom there afresh: twice at once,
/// and past that once every five seconds, as a world makes a phantom afresh at most, so that no world
/// can make its phantoms blink in another by going and coming back.
pub const AFRESH: Rate = Rate {
    burst: 2.0,
    per_sec: 0.2,
};
/// How long, in seconds, the paces of what a character begins and says are kept after it goes: one
/// that comes back meanwhile takes them up where it left them.
const PACES_KEPT_SECS: f64 = 60.0;
/// The actions, effects and sounds one character's states begin, all together, at most: those
/// past it are left out. A character in the thick of a fight begins fewer.
pub const BEGINS: Rate = Rate {
    burst: 30.0,
    per_sec: 10.0,
};
/// The watched blocks are worked out again at most this often, in seconds, however many views
/// change.
const WORK_OUT_EVERY_SECS: f64 = 0.25;
/// Characters nothing is heard of are looked for this often, in seconds.
const SWEEP_EVERY_SECS: f64 = 1.0;

/// The phase routing.
#[derive(Debug)]
pub struct Phasing {
    worlds: BTreeMap<String, World>,
    seeing: Seeing,
    /// The pace of each world's messages, each way; and the pace each linked world was told it may
    /// send at, which it keeps while its link lasts.
    pace: Rate,
    told: HashMap<String, Rate>,
    /// Some world's view changed: every world's watched blocks are to be worked out again.
    views_changed: bool,
    worked_out_at: Option<f64>,
    /// When a block some world still watches for a while is watched no longer.
    lingers_until: Option<f64>,
    swept_at: Option<f64>,
    /// What characters that went had left of what they begin and say, and when they went
    /// ([`PACES_KEPT_SECS`]): kept by the hub, past their world's link and its phasing, at most
    /// [`MAX_CHARACTERS`] of one world's ([`Self::keep_pace`]).
    paces: ByKey<(Bucket, Bucket, f64)>,
    /// How many of [`Self::paces`] are of each world.
    paces_of: HashMap<String, usize>,
}

/// Which of the worlds the hub holds see one of them, each in its place among them, while none
/// comes or goes.
#[derive(Debug, Default)]
struct Seers(Vec<bool>);

/// The key of the character `who`.
fn key_of(who: &Address) -> Key {
    Key::from(who.key().as_str())
}

/// What the hub's operator has set that decides which worlds see each other.
#[derive(Debug, Default)]
struct Seeing {
    /// Phasing is off for the whole hub: no world sees another.
    off: bool,
    /// The phase group of each world in one, as the registry names it.
    groups: HashMap<String, String>,
}

/// A world's phase group, as the registry has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Group {
    /// In none: in one together with every other world in none.
    None,
    In(String),
    /// The registry could not be read: what was known last holds, and a world of which nothing is
    /// known sees nobody until it can be.
    Unread,
}

/// What the hub's operator has set of phasing, as the registry has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Set {
    /// Whether the hub phases at all.
    pub on: bool,
    /// The pace of each world's phase messages, each way: of what the hub sends it at once, and of
    /// what it sends from its next link on, whose `welcome` tells it.
    pub pace: Rate,
}

/// The pace of `per_sec` messages a second, four seconds' worth of them at once, as [`PACE`].
#[must_use]
pub fn pace_of(per_sec: f64) -> Rate {
    Rate {
        burst: per_sec * PACE.burst / PACE.per_sec,
        per_sec,
    }
}

/// What phasing carries for one world now, for the hub's operator: numbers alone, never who or
/// where.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Figures {
    /// The other worlds it sees and is seen by.
    pub worlds: usize,
    /// The players it last said it has online, when it said.
    pub players: Option<u32>,
    /// The blocks its phased characters can see, and those of them it is told are watched.
    pub blocks: usize,
    pub watched: usize,
    /// Its characters the hub holds: those standing where another world's can see.
    pub characters: usize,
    /// The characters of other worlds handed to it, and those waiting for a place.
    pub handed: usize,
    pub waiting: usize,
    /// Since its link came up: its messages dropped, over its pace, and the bytes sent to it.
    pub dropped: u64,
    pub sent_bytes: u64,
}

/// A phasing world, as the hub holds it while its link lasts.
#[derive(Debug)]
struct World {
    game: Game,
    /// It sees nobody and nobody sees it: no view of it was applied yet, or its last said that it
    /// phases no more.
    off: bool,
    view: BTreeSet<u16>,
    blocked: BTreeSet<String>,
    /// When the view was last applied, or it last left off.
    view_at: f64,
    /// A view that came within [`VIEW_EVERY_SECS`] of the last, applied once that is up.
    waiting_view: Option<(Vec<u16>, Vec<String>, Game)>,
    /// Its watched blocks and the worlds it sees, as worked out last; and those of the blocks
    /// nobody views any more, each with when it is watched no longer ([`LINGER_SECS`]).
    watched: BTreeSet<u16>,
    sees: BTreeSet<String>,
    lingering: HashMap<u16, f64>,
    /// What it was last told of both, and when; and whether that is no longer so.
    told: Option<(BTreeSet<u16>, BTreeSet<String>)>,
    told_at: f64,
    to_tell: bool,
    /// What it sends, held to its pace: its states, then its looks, details and held items, then
    /// its characters' lines; and how many of its messages were over one of them, and dropped.
    states: Bucket,
    looks: Bucket,
    lines: Bucket,
    dropped: u64,
    /// Its characters.
    characters: ByKey<Character>,
    /// What goes to it.
    out: Outbox,
}

/// One of a world's characters, as its world last said: its state beginning nothing, and when the
/// place in it was given, on the hub's clock (when it came, less its age).
#[derive(Debug)]
struct Character {
    state: Option<Arc<PhaseState>>,
    given: f64,
    look: Option<Arc<Look>>,
    details: Option<Arc<Details>>,
    held: Option<Arc<Held>>,
    heard: f64,
    /// What its states begin ([`BEGINS`]), and the lines it says ([`SAYS_PER_CHARACTER`]).
    begins: Bucket,
    lines: Bucket,
}

/// A character as it is offered to a world that sees its own: its state, when the place in it was
/// given, and the rest its world said of it.
#[derive(Debug)]
struct Offer {
    key: Key,
    state: Arc<PhaseState>,
    given: f64,
    look: Option<Arc<Look>>,
    details: Option<Arc<Details>>,
    held: Option<Arc<Held>>,
}

/// What goes to one world: the characters of other worlds handed to it, those that wait to be, and
/// what waits to go of them.
#[derive(Debug)]
struct Outbox {
    /// The messages handed to it, and the bytes they were.
    given: Bucket,
    sent: u64,
    handed: ByKey<Handed>,
    /// The characters handed to it that stand in each block, in the order they came there; and
    /// those of each world, in the order they were handed.
    standing: HashMap<u16, Vec<Key>>,
    of: ByWorld<BTreeMap<u64, Key>>,
    /// The characters in its view that wait for a place, each with its block and its place in the
    /// line; and the lines, each block's by world.
    waiting: ByKey<(u16, u64)>,
    places: HashMap<u16, ByWorld<BTreeMap<u64, Key>>>,
    joined: u64,
    /// Somebody waits though its block has a place, since the world was handed [`MAX_HANDED`].
    short: bool,
    /// The blocks where a place freed, or somebody came to stand or to wait: who has the places
    /// there is to be looked at again ([`Phasing::settle`]).
    touched: Vec<u16>,
    /// The pace of each character's looks to it ([`CHANGES`]), kept past the character's going: one
    /// that goes and comes back over and over waits as one that changes does.
    looks_pace: ByKey<Bucket>,
    /// The pace each character is made in it at, a look of it going while it showed none
    /// ([`AFRESH`]); and those of them that their own world then said went, which wait for it.
    made: ByKey<Bucket>,
    went: ByKey<()>,
    /// The local lines that wait to go to it, each with when it came.
    says: VecDeque<(f64, PhaseMessage)>,
    /// The characters it shows that are gone for it, which it is still to be told.
    gone: ByKey<Address>,
    /// Who waits for a message of each kind: those gone, and those handed to it with a look,
    /// details, held items or a state to go.
    gone_line: Line,
    look_line: Line,
    details_line: Line,
    held_line: Line,
    state_line: Line,
    /// The kind of message whose turn it is, of [`KINDS`].
    turn: usize,
}

/// The places in one block of what a world is handed: how many each other world's characters have,
/// and where in the order they came there the latest of them is.
struct Shares(ByWorld<(usize, usize)>);

/// A character handed to a world, and what waits to go to the world of it: the latest of each.
#[derive(Debug)]
struct Handed {
    who: Address,
    /// Its place among those of its world, in [`Outbox::of`].
    place: u64,
    /// The block it stands in.
    block: u16,
    /// Whether the world was sent a look of it, and so shows it.
    shown: bool,
    /// Whether anything else of it may go: its look went first.
    ready: bool,
    /// When anything of it last went.
    went: Option<f64>,
    look: Option<Arc<Look>>,
    details: Option<Arc<Details>>,
    held: Option<Arc<Held>>,
    /// Its latest state, with what the states it replaced began, and when the place in it was
    /// given, on the hub's clock; and when a state of it last went.
    state: Option<(Arc<PhaseState>, f64)>,
    state_went: Option<f64>,
    /// The pace of its details and of its held items to the world ([`CHANGES`]), once any went.
    details_pace: Option<Bucket>,
    held_pace: Option<Bucket>,
}

/// The kinds of message that wait for a world's pace, in the order they go while it lasts.
const KINDS: [Kind; 5] = [
    Kind::Gone,
    Kind::Look,
    Kind::Details,
    Kind::Held,
    Kind::State,
];

#[derive(Debug, Clone, Copy)]
enum Kind {
    Gone,
    Look,
    Details,
    Held,
    State,
}

impl Character {
    /// One its world has said nothing of yet but now.
    fn new(now: f64) -> Self {
        Self {
            state: None,
            given: now,
            look: None,
            details: None,
            held: None,
            heard: now,
            begins: Bucket::new(BEGINS, now),
            lines: Bucket::new(SAYS_PER_CHARACTER, now),
        }
    }

    /// It as `key`, offered with its latest state, beginning nothing; none while its world has not
    /// said where it stands.
    fn offer(&self, key: &Key) -> Option<Offer> {
        Some(Offer {
            key: key.clone(),
            state: Arc::clone(self.state.as_ref()?),
            given: self.given,
            look: self.look.clone(),
            details: self.details.clone(),
            held: self.held.clone(),
        })
    }

    /// Takes in `state`, come at `now`: what it begins past [`BEGINS`] is left out. The state as
    /// it goes on, with what it begins.
    fn stand(&mut self, mut state: PhaseState, now: f64) -> Arc<PhaseState> {
        let begins = &mut self.begins;
        state.actions.retain(|_| begins.take(now));
        state.effects.retain(|_| begins.take(now));
        state.sounds.retain(|_| begins.take(now));
        // Its age is counted from here on by when its place was given.
        self.given = now - state.age;
        let state = Arc::new(state);
        self.state = Some(if state.begins() {
            Arc::new(state.settled())
        } else {
            Arc::clone(&state)
        });
        state
    }
}

impl Handed {
    /// `state`, its place given at `given`, waits to go, in place of any that waits, keeping what
    /// that one began.
    fn wait_state(&mut self, state: &Arc<PhaseState>, given: f64) {
        let mut state = Arc::clone(state);
        if let Some((earlier, _)) = self.state.take() {
            if earlier.begins() {
                Arc::make_mut(&mut state).take_in(Arc::unwrap_or_clone(earlier));
            }
        }
        self.state = Some((state, given));
    }
}

/// What one message takes of those waiting in a line.
struct Filled<T> {
    entries: Vec<(Key, T)>,
    /// How long the message is, at most.
    bytes: usize,
}

/// As many of those waiting in `line` as one message holds, in their turns, each with what `of`
/// says of it; one it says nothing of now waits on, and those taken wait no more. (The bounds of
/// the protocol keep every entry within a message of its own.)
fn fill<T: Serialize>(line: &mut Line, of: impl Fn(&Key) -> Option<T>) -> Filled<T> {
    let mut filling = Filling::default();
    let mut entries = Vec::new();
    for key in line.iter() {
        let Some(entry) = of(key) else {
            continue;
        };
        if !filling.add(&entry) {
            break;
        }
        entries.push((key.clone(), entry));
    }
    for (key, _) in &entries {
        line.serve(key);
    }
    Filled {
        entries,
        bytes: filling.bytes(),
    }
}

impl<T> Filled<T> {
    /// The message, with how long it is at most; none when nothing was taken.
    fn message(self, make: impl Fn(Vec<T>) -> PhaseMessage) -> Option<(PhaseMessage, usize)> {
        (!self.entries.is_empty()).then(|| {
            let entries = self.entries.into_iter().map(|(_, entry)| entry).collect();
            (make(entries), self.bytes)
        })
    }
}

impl Outbox {
    fn new(pace: Rate, now: f64) -> Self {
        Self {
            given: Bucket::new(pace, now),
            sent: 0,
            handed: ByKey::default(),
            standing: HashMap::new(),
            of: ByWorld::default(),
            waiting: ByKey::default(),
            places: HashMap::new(),
            joined: 0,
            short: false,
            touched: Vec::new(),
            looks_pace: ByKey::default(),
            made: ByKey::default(),
            went: ByKey::default(),
            says: VecDeque::new(),
            gone: ByKey::default(),
            gone_line: Line::default(),
            look_line: Line::default(),
            details_line: Line::default(),
            held_line: Line::default(),
            state_line: Line::default(),
            turn: 0,
        }
    }

    /// How many characters handed to it stand in `block`.
    fn standing(&self, block: u16) -> usize {
        self.standing.get(&block).map_or(0, Vec::len)
    }

    /// Whether anyone waits for a place in `block`.
    fn waits(&self, block: u16) -> bool {
        self.places.contains_key(&block)
    }

    /// Who has the places in `block`, by world.
    fn shares(&self, block: u16) -> Shares {
        let mut worlds: ByWorld<(usize, usize)> = ByWorld::default();
        for (i, key) in self.standing.get(&block).into_iter().flatten().enumerate() {
            let of = worlds.entry(key.world()).or_default();
            *of = (of.0 + 1, i);
        }
        Shares(worlds)
    }

    /// The character waiting for a place in `block` whose turn it is, and how many of the places
    /// there are its world has, as `has` says: of the world with the fewest, the longest waiting.
    fn next_waiting(&self, block: u16, has: impl Fn(&WorldMark) -> usize) -> Option<(Key, usize)> {
        self.places
            .get(&block)?
            .iter()
            .filter_map(|(world, own)| {
                let (place, key) = own.first_key_value()?;
                Some((has(world), *place, key))
            })
            .min_by_key(|(n, place, _)| (*n, *place))
            .map(|(n, _, key)| (key.clone(), n))
    }

    /// The character that gives up its place in `block` when one must, and how many of its world
    /// stand there: the latest comer of the world with the most.
    fn first_to_go(&self, block: u16, shares: &Shares) -> Option<(Key, usize)> {
        let (n, latest) = *shares.0.values().max()?;
        let key = self.standing.get(&block)?.get(latest)?;
        Some((key.clone(), n))
    }

    /// Whether it is handed as many characters as a world may be.
    fn full(&self) -> bool {
        self.handed.len() >= MAX_HANDED
    }

    /// How many of the characters handed to it are of `world`.
    fn handed_of(&self, world: &WorldMark) -> usize {
        self.of.get(world).map_or(0, BTreeMap::len)
    }

    /// The character that gives up its place among all it is handed when one must, and how many of
    /// its world there are: the latest handed of the world with the most.
    fn first_to_go_of_all(&self) -> Option<(Key, usize)> {
        let lasts = self.of.values().filter_map(|own| {
            let (place, key) = own.last_key_value()?;
            Some((own.len(), *place, key))
        });
        let (n, _, key) = lasts.max_by_key(|(n, place, _)| (*n, *place))?;
        Some((key.clone(), n))
    }

    /// Whether nothing waits to go to it.
    fn idle(&self) -> bool {
        self.says.is_empty()
            && self.gone_line.is_empty()
            && self.look_line.is_empty()
            && self.details_line.is_empty()
            && self.held_line.is_empty()
            && self.state_line.is_empty()
    }

    /// The character offered stands somewhere, `now`. Where the world's `view` holds its block it
    /// is handed still, wherever it walks; or handed anew, once its look is known, while a place
    /// is free in its block, or waits for one. Where it does not, it is gone.
    ///
    /// Every state of every character comes by here once for each world that sees it, and most
    /// change nothing of who is handed what: those are done with after one look-up, or two.
    fn offer(&mut self, view: &BTreeSet<u16>, o: &Offer, now: f64) {
        let block = o.state.block();
        let Some(h) = self.handed.get_mut(&o.key) else {
            self.offer_new(view, o);
            return;
        };
        let from = h.block;
        if from != block && !view.contains(&block) {
            self.went_away(&o.key);
            return;
        }
        h.wait_state(&o.state, o.given);
        // When nothing of it went for a while the world may have forgotten it: its look goes again
        // before anything else.
        let again = h.ready && h.went.is_some_and(|at| now - at >= LOOK_AFTER_SILENCE_SECS);
        if again {
            h.ready = false;
            h.look.clone_from(&o.look);
            h.details.clone_from(&o.details);
            h.held.clone_from(&o.held);
            self.details_line.leave(&o.key);
            self.held_line.leave(&o.key);
            self.state_line.leave(&o.key);
            self.look_line.join(&o.key);
        } else if h.ready {
            self.state_line.join(&o.key);
        }
        if from != block {
            h.block = block;
            self.leave(from, &o.key);
            self.stand(block, &o.key);
            self.touched.extend([from, block]);
        }
    }

    /// [`Self::offer`] of one not handed to it.
    fn offer_new(&mut self, view: &BTreeSet<u16>, o: &Offer) {
        let block = o.state.block();
        if self.waiting.get(&o.key).is_some_and(|(b, _)| *b == block) {
            return;
        }
        if !view.contains(&block) {
            self.wait_no_more(&o.key);
        } else if o.look.is_some() {
            if self.standing(block) < MAX_PER_BLOCK && !self.full() {
                self.hand(o);
            } else {
                self.wait(&o.key, block);
            }
        }
    }

    /// [`Self::offer`] as what decides what the world is handed changes, the character's own world
    /// sending nothing new: one it was handed that still stands in its view has its latest state
    /// already, or has it waiting, and is handed nothing again.
    fn offer_anew(&mut self, view: &BTreeSet<u16>, o: &Offer) {
        if !view.contains(&o.state.block()) {
            self.gone(&o.key);
        } else if !self.handed.contains_key(&o.key) {
            self.offer_new(view, o);
        }
    }

    /// Hands it the character offered, as it was not handed before: its look first, then what its
    /// world shares of it, what it holds and its state. A going of it that still waits goes before
    /// them all: the character was put somewhere else, or went and came back.
    fn hand(&mut self, o: &Offer) {
        self.wait_no_more(&o.key);
        let block = o.state.block();
        self.stand(block, &o.key);
        let place = self.joined;
        self.joined += 1;
        let own = self.of.entry(o.key.world()).or_default();
        own.insert(place, o.key.clone());
        self.handed.insert(
            o.key.clone(),
            Handed {
                who: o.state.who.clone(),
                place,
                block,
                shown: false,
                ready: false,
                went: None,
                look: o.look.clone(),
                details: o.details.clone(),
                held: o.held.clone(),
                state: Some((Arc::clone(&o.state), o.given)),
                state_went: None,
                details_pace: None,
                held_pace: None,
            },
        );
        self.look_line.join(&o.key);
    }

    /// What waits of `key`, handed to it, besides its look, may go from now on.
    fn join_rest(&mut self, key: &Key) {
        let Some(h) = self.handed.get(key) else {
            return;
        };
        if h.details.is_some() {
            self.details_line.join(key);
        }
        if h.held.is_some() {
            self.held_line.join(key);
        }
        if h.state.is_some() {
            self.state_line.join(key);
        }
    }

    /// `key` waits for a place in `block`, keeping its place in the line when it waits there
    /// already.
    fn wait(&mut self, key: &Key, block: u16) {
        if self.waiting.get(key).is_some_and(|(b, _)| *b == block) {
            return;
        }
        self.wait_no_more(key);
        let place = self.joined;
        self.joined += 1;
        self.waiting.insert(key.clone(), (block, place));
        self.places
            .entry(block)
            .or_default()
            .entry(key.world())
            .or_default()
            .insert(place, key.clone());
        self.touched.push(block);
    }

    /// `key` waits for a place no more.
    fn wait_no_more(&mut self, key: &Key) {
        let Some((block, place)) = self.waiting.remove(key) else {
            return;
        };
        let Entry::Occupied(mut worlds) = self.places.entry(block) else {
            return;
        };
        if let Some(own) = worlds.get_mut().get_mut(&key.world()) {
            own.remove(&place);
            if own.is_empty() {
                worlds.get_mut().remove(&key.world());
            }
        }
        if worlds.get().is_empty() {
            worlds.remove();
        }
    }

    /// `key` neither waits nor is handed to it any more: a going waits for it, when it was sent a
    /// look of `key`.
    fn gone(&mut self, key: &Key) {
        let Some((key, h)) = self.unhand(key) else {
            return;
        };
        if h.shown {
            self.gone_line.join(&key);
            self.gone.insert(key, h.who);
        }
    }

    /// `key` gives up its place: it is gone for the world, and waits for a place again.
    fn put_by(&mut self, key: &Key) {
        if let Some(block) = self.handed.get(key).map(|h| h.block) {
            self.went_away(key);
            self.wait(key, block);
        }
    }

    /// `key` is gone for the world by its own doing or its world's (it went, walked out of the
    /// view, or gave up its place), not by the world's view: one made in it a moment ago is made
    /// again only at its pace ([`AFRESH`]).
    fn went_away(&mut self, key: &Key) {
        if self.made.contains_key(key) {
            self.went.insert(key.clone(), ());
        }
        self.gone(key);
    }

    /// `key` neither waits nor is handed to it any more, and nothing of it waits to go: what was
    /// handed, when it was.
    fn unhand(&mut self, key: &Key) -> Option<(Key, Handed)> {
        self.wait_no_more(key);
        let (key, h) = self.handed.remove_entry(key)?;
        self.leave(h.block, &key);
        self.touched.push(h.block);
        if let Some(own) = self.of.get_mut(&key.world()) {
            own.remove(&h.place);
            if own.is_empty() {
                self.of.remove(&key.world());
            }
        }
        self.look_line.leave(&key);
        self.details_line.leave(&key);
        self.held_line.leave(&key);
        self.state_line.leave(&key);
        Some((key, h))
    }

    /// `key`, handed to it, stands in `block` now, the latest to come there.
    fn stand(&mut self, block: u16, key: &Key) {
        self.standing.entry(block).or_default().push(key.clone());
    }

    /// `key` no longer stands in `block`.
    fn leave(&mut self, block: u16, key: &Key) {
        if let Entry::Occupied(mut there) = self.standing.entry(block) {
            there.get_mut().retain(|k| k != key);
            if there.get().is_empty() {
                there.remove();
            }
        }
    }

    /// The characters of `world` handed to it or waiting to be.
    fn of_world(&self, world: &str) -> Vec<Key> {
        self.handed
            .keys()
            .chain(self.waiting.keys())
            .filter(|key| world_of(key) == world)
            .cloned()
            .collect()
    }

    /// Everything of `world`'s characters goes, the world told nothing: the hub says apart that
    /// `world` is offline.
    fn forget(&mut self, world: &str) {
        for key in self.of_world(world) {
            // Made a moment ago, it is made again at its pace when its world comes back.
            if self.made.contains_key(&key) {
                self.went.insert(key.clone(), ());
            }
            self.unhand(&key);
        }
        self.says
            .retain(|(_, m)| m.characters().iter().all(|who| who.world() != world));
        let gone: Vec<Key> = self
            .gone
            .keys()
            .filter(|key| world_of(key) == world)
            .cloned()
            .collect();
        for key in gone {
            self.gone.remove(&key);
            self.gone_line.leave(&key);
        }
    }

    /// `line`, one `key` said where it stands at `now`, goes to it when it shows `key`.
    fn say(&mut self, key: &Key, line: &PhaseMessage, now: f64) {
        if !self.handed.get(key).is_some_and(|h| h.shown) {
            return;
        }
        if self.says.len() >= MAX_LINES_WAITING {
            self.says.pop_front();
        }
        self.says.push_back((now, line.clone()));
    }

    /// `key` looks as `look` from now on.
    fn new_look(&mut self, key: &Key, look: &Arc<Look>) {
        if let Some(h) = self.handed.get_mut(key) {
            h.look = Some(Arc::clone(look));
            self.look_line.join(key);
        }
    }

    /// `key`'s world shares `details` of it from now on.
    fn new_details(&mut self, key: &Key, details: &Arc<Details>) {
        if let Some(h) = self.handed.get_mut(key) {
            h.details = Some(Arc::clone(details));
            if h.ready {
                self.details_line.join(key);
            }
        }
    }

    /// `key` holds `held` from now on.
    fn new_held(&mut self, key: &Key, held: &Arc<Held>) {
        if let Some(h) = self.handed.get_mut(key) {
            h.held = Some(Arc::clone(held));
            if h.ready {
                self.held_line.join(key);
            }
        }
    }

    /// What goes to it now, while its link has `room` for it, in bytes: the local lines first, held
    /// to no pace but their characters', then what its pace lets go, the kinds in their order and
    /// in turn from where the pace or the room last ran out.
    fn send(&mut self, now: f64, mut room: usize) -> Vec<PhaseMessage> {
        let mut out = Vec::new();
        while room > 0 {
            let Some((at, line)) = self.says.pop_front() else {
                break;
            };
            if now - at > SAY_WAITS_SECS {
                continue;
            }
            let mut filling = Filling::default();
            filling.add(&line);
            self.sent += filling.bytes() as u64;
            room = room.saturating_sub(filling.bytes());
            out.push(line);
        }
        let mut empty = 0;
        while empty < KINDS.len() && room > 0 && self.given.has(now) {
            let kind = KINDS[self.turn];
            self.turn = (self.turn + 1) % KINDS.len();
            if let Some((m, bytes)) = self.next(kind, now) {
                self.given.take(now);
                self.sent += bytes as u64;
                room = room.saturating_sub(bytes);
                out.push(m);
                empty = 0;
            } else {
                empty += 1;
            }
        }
        if empty == KINDS.len() {
            self.turn = 0;
        }
        out
    }

    /// The next message of `kind` to go to it, when anything of it waits that may go now, and how
    /// long it is at most.
    fn next(&mut self, kind: Kind, now: f64) -> Option<(PhaseMessage, usize)> {
        let may_go = |pace: &Option<Bucket>| pace.is_none_or(|p| p.has(now));
        let paced = |pace: &mut Option<Bucket>| {
            pace.get_or_insert_with(|| Bucket::new(CHANGES, now))
                .take(now)
        };
        let handed = &self.handed;
        match kind {
            Kind::Gone => {
                let gone = &self.gone;
                let taken = fill(&mut self.gone_line, |key| gone.get(key).cloned());
                for (key, _) in &taken.entries {
                    self.gone.remove(key);
                }
                taken.message(|who| PhaseMessage::Gone { who })
            }
            Kind::Look => {
                let (paces, gone, went, made) =
                    (&self.looks_pace, &self.gone, &self.went, &self.made);
                let afresh = |key: &Key| went.contains_key(key) && !may_go(&made.get(key).copied());
                let taken = fill(&mut self.look_line, |key| {
                    let h = handed
                        .get(key)
                        .filter(|_| !gone.contains_key(key) && may_go(&paces.get(key).copied()))
                        .filter(|h| h.shown || !afresh(key))?;
                    h.look.as_deref().cloned()
                });
                for (key, _) in &taken.entries {
                    self.looks_pace
                        .entry(key.clone())
                        .or_insert_with(|| Bucket::new(CHANGES, now))
                        .take(now);
                    if self.handed.get(key).is_some_and(|h| !h.shown) {
                        self.made
                            .entry(key.clone())
                            .or_insert_with(|| Bucket::new(AFRESH, now))
                            .take(now);
                        self.went.remove(key);
                    }
                    if let Some(h) = self.handed.get_mut(key) {
                        h.look = None;
                        h.shown = true;
                        h.ready = true;
                        h.went = Some(now);
                    }
                    self.join_rest(key);
                }
                taken.message(|looks| PhaseMessage::Look { looks })
            }
            Kind::Details => {
                let taken = fill(&mut self.details_line, |key| {
                    let h = handed.get(key).filter(|h| may_go(&h.details_pace))?;
                    h.details.as_deref().cloned()
                });
                for (key, _) in &taken.entries {
                    if let Some(h) = self.handed.get_mut(key) {
                        h.details = None;
                        h.went = Some(now);
                        paced(&mut h.details_pace);
                    }
                }
                taken.message(|details| PhaseMessage::Details { details })
            }
            Kind::Held => {
                let taken = fill(&mut self.held_line, |key| {
                    let h = handed.get(key).filter(|h| may_go(&h.held_pace))?;
                    h.held.as_deref().cloned()
                });
                for (key, _) in &taken.entries {
                    if let Some(h) = self.handed.get_mut(key) {
                        h.held = None;
                        h.went = Some(now);
                        paced(&mut h.held_pace);
                    }
                }
                taken.message(|held| PhaseMessage::Held { held })
            }
            Kind::State => {
                let apart = |went: Option<f64>| went.is_none_or(|t| now - t >= STATES_APART_SECS);
                let taken = fill(&mut self.state_line, |key| {
                    let h = handed.get(key).filter(|h| apart(h.state_went))?;
                    let (state, given) = h.state.as_ref()?;
                    // As old as its place is now: the time it waited here counts.
                    Some(PhaseState {
                        age: age_of(now - given),
                        ..PhaseState::clone(state)
                    })
                });
                for (key, _) in &taken.entries {
                    if let Some(h) = self.handed.get_mut(key) {
                        h.state = None;
                        h.state_went = Some(now);
                        h.went = Some(now);
                    }
                }
                taken.message(|states| PhaseMessage::State { states })
            }
        }
    }
}

/// The pace of a world's looks, details and held items, when the pace of its messages is `pace`.
fn looks_rate(pace: Rate) -> Rate {
    Rate {
        burst: LOOKS_AT_ONCE,
        per_sec: pace.per_sec,
    }
}

impl World {
    /// A world that may send at the pace `sends`, and is sent at `given`.
    fn new(sends: Rate, given: Rate, now: f64) -> Self {
        Self {
            game: Game::default(),
            off: true,
            view: BTreeSet::new(),
            blocked: BTreeSet::new(),
            view_at: f64::NEG_INFINITY,
            waiting_view: None,
            watched: BTreeSet::new(),
            sees: BTreeSet::new(),
            lingering: HashMap::new(),
            told: None,
            told_at: f64::NEG_INFINITY,
            to_tell: false,
            states: Bucket::new(sends, now),
            looks: Bucket::new(looks_rate(sends), now),
            lines: Bucket::new(SAYS_PER_WORLD, now),
            dropped: 0,
            characters: ByKey::default(),
            out: Outbox::new(given, now),
        }
    }

    /// Whether its pace takes `m`, come at `now`; one over it counts as dropped. Views and goings
    /// are held to none.
    fn takes(&mut self, m: &PhaseMessage, now: f64) -> bool {
        let bucket = match m {
            PhaseMessage::State { .. } => &mut self.states,
            PhaseMessage::Look { .. }
            | PhaseMessage::Details { .. }
            | PhaseMessage::Held { .. } => &mut self.looks,
            PhaseMessage::Say { who, .. } => {
                // A line of one the hub holds nothing of is for nobody: no world shows it.
                let Some(c) = self.characters.get_mut(&key_of(who)) else {
                    return false;
                };
                if !c.lines.take(now) {
                    self.dropped += 1;
                    return false;
                }
                &mut self.lines
            }
            PhaseMessage::View { .. }
            | PhaseMessage::Watched { .. }
            | PhaseMessage::Gone { .. } => return true,
        };
        let taken = bucket.take(now);
        self.dropped += u64::from(!taken);
        taken
    }
}

impl Seeing {
    /// Whether worlds `a` and `b` see each other, while the hub's phasing is on: two worlds that
    /// phase, of one game and one phase group (every world in none is in one together), neither
    /// keeping the other apart.
    fn sees(&self, a: (&str, &World), b: (&str, &World)) -> bool {
        !self.off
            && !a.1.off
            && !b.1.off
            && a.0 != b.0
            && a.1.game == b.1.game
            && self.groups.get(a.0) == self.groups.get(b.0)
            && !a.1.blocked.contains(b.0)
            && !b.1.blocked.contains(a.0)
    }
}

impl Phasing {
    /// No world phases yet; each will at `pace`.
    #[must_use]
    pub fn new(pace: Rate) -> Self {
        Self {
            worlds: BTreeMap::new(),
            seeing: Seeing::default(),
            pace,
            told: HashMap::new(),
            views_changed: false,
            worked_out_at: None,
            lingers_until: None,
            swept_at: None,
            paces: ByKey::default(),
            paces_of: HashMap::new(),
        }
    }

    /// Whether `slug` phases: its link sent a view, and has not said since that it phases no more.
    #[must_use]
    pub fn phases(&self, slug: &str) -> bool {
        self.worlds.get(slug).is_some_and(|w| !w.off)
    }

    /// Whether a view `slug` sends at `now` is taken in at once, rather than waiting for its second
    /// ([`VIEW_EVERY_SECS`]).
    #[must_use]
    pub fn view_due(&self, slug: &str, now: f64) -> bool {
        self.worlds
            .get(slug)
            .is_none_or(|w| now - w.view_at >= VIEW_EVERY_SECS)
    }

    /// How many characters of other worlds `slug` was handed, and holds now.
    #[must_use]
    pub fn handed(&self, slug: &str) -> usize {
        self.worlds.get(slug).map_or(0, |w| w.out.handed.len())
    }

    /// How many characters the hub holds for `slug`.
    #[must_use]
    pub fn characters(&self, slug: &str) -> usize {
        self.worlds.get(slug).map_or(0, |w| w.characters.len())
    }

    /// Each phasing world, and what phasing carries for it now.
    #[must_use]
    pub fn figures(&self) -> BTreeMap<String, Figures> {
        self.worlds
            .iter()
            .filter(|(_, w)| !w.off)
            .map(|(slug, w)| {
                let figures = Figures {
                    worlds: self.seers(slug).0.iter().filter(|sees| **sees).count(),
                    players: None,
                    blocks: w.view.len(),
                    watched: w.watched.len(),
                    characters: w.characters.len(),
                    handed: w.out.handed.len(),
                    waiting: w.out.waiting.len(),
                    dropped: w.dropped,
                    sent_bytes: w.out.sent,
                };
                (slug.clone(), figures)
            })
            .collect()
    }

    /// A phase message from `slug`'s greeted link, whose game, read with a view alone, is `game`.
    /// The error to answer, when it breaks the protocol: a message only the hub sends, or one
    /// speaking for another world's character, which goes nowhere.
    ///
    /// # Errors
    /// [`ErrorCode::Malformed`] for a `phase.watched`, [`ErrorCode::Identity`] for a character of
    /// another world.
    pub fn receive(
        &mut self,
        slug: &str,
        game: Game,
        m: PhaseMessage,
        now: f64,
    ) -> Result<(), ErrorCode> {
        if m.hub_only() {
            return Err(ErrorCode::Malformed);
        }
        if m.characters().iter().any(|who| who.world() != slug) {
            return Err(ErrorCode::Identity);
        }
        if let PhaseMessage::View {
            blocks,
            blocked,
            off,
        } = m
        {
            if off {
                self.leave(slug, now);
            } else {
                let sends = self.told.get(slug).copied().unwrap_or(self.pace);
                let w = self
                    .worlds
                    .entry(slug.to_owned())
                    .or_insert_with(|| World::new(sends, self.pace, now));
                // One that waited for its second and was not yet taken in is replaced, and counted
                // with what goes nowhere.
                if w.waiting_view.replace((blocks, blocked, game)).is_some() {
                    w.dropped += 1;
                }
                self.apply_views(now);
            }
            return Ok(());
        }
        // What is over its pace goes nowhere, and so does what a world that does not phase sends.
        if !self
            .worlds
            .get_mut(slug)
            .is_some_and(|w| !w.off && w.takes(&m, now))
        {
            return Ok(());
        }
        let seers = self.seers(slug);
        match m {
            PhaseMessage::Gone { who } => {
                for who in who {
                    self.drop_character(slug, &key_of(&who), now);
                }
            }
            PhaseMessage::State { states } => {
                for s in states {
                    self.state(slug, &seers, s, now);
                }
            }
            PhaseMessage::Look { looks } => {
                for l in looks {
                    self.look(slug, &seers, l, now);
                }
            }
            PhaseMessage::Details { details } => {
                for d in details {
                    self.details(slug, &seers, d, now);
                }
            }
            PhaseMessage::Held { held } => {
                for h in held {
                    self.held(slug, &seers, h, now);
                }
            }
            PhaseMessage::Say { ref who, .. } => {
                let key = key_of(who);
                self.each(&seers, |r| r.out.say(&key, &m, now));
            }
            PhaseMessage::View { .. } | PhaseMessage::Watched { .. } => {}
        }
        Ok(())
    }

    /// `slug` phases no more, though its link stays up: every world shown its characters is told
    /// they are gone, and the hub forgets them, its view and what it was handed. Its next view
    /// begins afresh, no sooner than [`VIEW_EVERY_SECS`] from now; its paces go on as they are.
    fn leave(&mut self, slug: &str, now: f64) {
        let pace = self.pace;
        let Some(w) = self.worlds.get_mut(slug).filter(|w| !w.off) else {
            return;
        };
        let characters = std::mem::take(&mut w.characters);
        *w = World {
            view_at: now,
            game: w.game,
            states: w.states,
            looks: w.looks,
            lines: w.lines,
            dropped: w.dropped,
            out: Outbox {
                given: w.out.given,
                sent: w.out.sent,
                ..Outbox::new(pace, now)
            },
            ..World::new(pace, pace, now)
        };
        self.views_changed = true;
        // What its characters had left of their paces stays with them, as for any that goes.
        self.keep_paces(&characters, now);
        for key in characters.keys() {
            self.went_everywhere(key);
        }
    }

    /// Which of the worlds, in their order, see `slug`.
    fn seers(&self, slug: &str) -> Seers {
        let Some(me) = self.worlds.get(slug) else {
            return Seers::default();
        };
        Seers(
            self.worlds
                .iter()
                .map(|w| self.seeing.sees((w.0, w.1), (slug, me)))
                .collect(),
        )
    }

    /// Does `what` for each of `seers`.
    fn each(&mut self, seers: &Seers, mut what: impl FnMut(&mut World)) {
        for (r, sees) in self.worlds.values_mut().zip(&seers.0) {
            if *sees {
                what(r);
            }
        }
    }

    /// `slug`'s character `who`, its world speaking of it now, with its key: a new one while the
    /// hub holds fewer than [`MAX_CHARACTERS`] of the world's, none once it holds that many.
    fn heard(&mut self, slug: &str, who: &Address, now: f64) -> Option<(Key, &mut Character)> {
        let (characters, paces, paces_of) = (
            &mut self.worlds.get_mut(slug)?.characters,
            &mut self.paces,
            &mut self.paces_of,
        );
        let full = characters.len() >= MAX_CHARACTERS;
        let (key, c) = match characters.entry(key_of(who)) {
            Entry::Vacant(_) if full => return None,
            Entry::Vacant(v) => {
                let mut c = Character::new(now);
                // One that went a moment ago takes up the paces it left.
                if let Some((begins, lines, _)) = paces.remove(v.key()) {
                    (c.begins, c.lines) = (begins, lines);
                    if let Some(n) = paces_of.get_mut(slug) {
                        *n = n.saturating_sub(1);
                    }
                }
                (v.key().clone(), v.insert(c))
            }
            // The key every table holds, which is found in them faster than one like it.
            Entry::Occupied(c) => (c.key().clone(), c.into_mut()),
        };
        c.heard = now;
        Some((key, c))
    }

    fn state(&mut self, slug: &str, seers: &Seers, s: PhaseState, now: f64) {
        let Some((key, c)) = self.heard(slug, &s.who, now) else {
            return;
        };
        let state = c.stand(s, now);
        // Those that see it now are offered it with what it begins.
        if let Some(offer) = c.offer(&key).map(|o| Offer { state, ..o }) {
            self.offer(seers, &offer, now);
        }
    }

    /// A world handed the character already is handed its new look; one its look was all that kept
    /// it from is offered it.
    fn look(&mut self, slug: &str, seers: &Seers, l: Look, now: f64) {
        let Some((key, c)) = self.heard(slug, &l.who, now) else {
            return;
        };
        if c.look.as_deref() == Some(&l) {
            return;
        }
        let look = Arc::new(l);
        let first = c.look.replace(Arc::clone(&look)).is_none();
        if !first {
            self.each(seers, |r| r.out.new_look(&key, &look));
        } else if let Some(offer) = c.offer(&key) {
            self.offer(seers, &offer, now);
        }
    }

    fn details(&mut self, slug: &str, seers: &Seers, d: Details, now: f64) {
        let Some((key, c)) = self.heard(slug, &d.who, now) else {
            return;
        };
        if c.details.as_deref() == Some(&d) {
            return;
        }
        let details = Arc::new(d);
        c.details = Some(Arc::clone(&details));
        self.each(seers, |r| r.out.new_details(&key, &details));
    }

    fn held(&mut self, slug: &str, seers: &Seers, h: Held, now: f64) {
        let Some((key, c)) = self.heard(slug, &h.who, now) else {
            return;
        };
        if c.held.as_deref() == Some(&h) {
            return;
        }
        let held = Arc::new(h);
        c.held = Some(Arc::clone(&held));
        self.each(seers, |r| r.out.new_held(&key, &held));
    }

    /// Offers a character to each of `seers`, the worlds that see its own ([`Outbox::offer`]).
    fn offer(&mut self, seers: &Seers, o: &Offer, now: f64) {
        let mut touched = false;
        self.each(seers, |r| {
            r.out.offer(&r.view, o, now);
            touched |= !r.out.touched.is_empty();
        });
        if touched {
            self.settle_all();
        }
    }

    /// Gives out again the places in the blocks of what `slug` is handed where anything changed.
    fn settle_touched(&mut self, slug: &str) {
        while let Some(block) = self.worlds.get_mut(slug).and_then(|r| r.out.touched.pop()) {
            self.settle(slug, block);
        }
    }

    /// Gives out again the places in `block` of what `slug` is handed, [`MAX_PER_BLOCK`] of them.
    /// While more than that many stand there, the latest comer of the world with the most goes
    /// back to waiting. A free place goes to a waiting character of the world with the fewest
    /// there, with its look first, then what its world shares of it and its latest state, beginning
    /// nothing; and with none free it takes the place of the latest comer of the world with the
    /// most, while that one has at least two more there. Where the block has a place, but `slug` is
    /// handed [`MAX_HANDED`] in all, the same goes by how many of each world it is handed in all.
    fn settle(&mut self, slug: &str, block: u16) {
        loop {
            let Some(r) = self.worlds.get(slug) else {
                return;
            };
            let there = r.out.standing(block);
            if there <= MAX_PER_BLOCK && !r.out.waits(block) {
                return;
            }
            let shares = r.out.shares(block);
            let last = r.out.first_to_go(block, &shares);
            if there > MAX_PER_BLOCK {
                let Some((last, _)) = last else {
                    return;
                };
                if let Some(r) = self.worlds.get_mut(slug) {
                    r.out.put_by(&last);
                }
                continue;
            }
            let full = there == MAX_PER_BLOCK;
            let next = if !full && r.out.full() {
                r.out.next_waiting(block, |world| r.out.handed_of(world))
            } else {
                let there = |world: &WorldMark| shares.0.get(world).map_or(0, |(n, _)| *n);
                r.out.next_waiting(block, there)
            };
            let Some((key, few)) = next else {
                return;
            };
            // One whose world no longer sees this one, or that stands elsewhere now, waits no more.
            let offer = self
                .worlds
                .get_key_value(world_of(&key))
                .filter(|(owner, o)| self.seeing.sees((owner, o), (slug, r)))
                .and_then(|(_, o)| o.characters.get(&key)?.offer(&key))
                .filter(|o| o.state.block() == block && r.view.contains(&block));
            let Some(r) = self.worlds.get_mut(slug) else {
                return;
            };
            let Some(offer) = offer else {
                r.out.wait_no_more(&key);
                continue;
            };
            if full || r.out.full() {
                let last = if full {
                    last
                } else {
                    r.out.first_to_go_of_all()
                };
                match last {
                    Some((last, most)) if most >= few + 2 => r.out.put_by(&last),
                    _ => {
                        r.out.short |= !full;
                        return;
                    }
                }
            }
            r.out.hand(&offer);
        }
    }

    /// `slug`'s character `key` is gone: every world that shows it is told, and the place it stood
    /// in goes to the next waiting there.
    fn drop_character(&mut self, slug: &str, key: &Key, now: f64) {
        let Some(w) = self.worlds.get_mut(slug) else {
            return;
        };
        if let Some(c) = w.characters.remove(key) {
            self.keep_pace(key, (c.begins, c.lines), now);
            self.went_everywhere(key);
        }
    }

    /// What `characters` had left of their paces, kept as they go at `now` ([`PACES_KEPT_SECS`]).
    fn keep_paces(&mut self, characters: &ByKey<Character>, now: f64) {
        for (key, c) in characters {
            self.keep_pace(key, (c.begins, c.lines), now);
        }
    }

    /// What `key` had left of what it begins and says, kept as it goes at `now`; nothing more of its
    /// world's while [`MAX_CHARACTERS`] of them are kept, so that a world that makes up new names
    /// without end holds no more of the hub than its characters do.
    fn keep_pace(&mut self, key: &Key, (begins, lines): (Bucket, Bucket), now: f64) {
        if let Some(kept) = self.paces.get_mut(key) {
            *kept = (begins, lines, now);
            return;
        }
        let n = self.paces_of.entry(world_of(key).to_owned()).or_insert(0);
        if *n < MAX_CHARACTERS {
            *n += 1;
            self.paces.insert(key.clone(), (begins, lines, now));
        }
    }

    /// Every world handed `key` is told it is gone, as its world's doing: made anywhere a moment
    /// ago, it is made there again at its pace.
    fn went_everywhere(&mut self, key: &Key) {
        for r in self.worlds.values_mut() {
            if r.out.made.contains_key(key) {
                r.out.went.insert(key.clone(), ());
            }
        }
        self.gone_everywhere(key);
    }

    /// Every world handed `key` is told it is gone.
    fn gone_everywhere(&mut self, key: &Key) {
        for r in self.worlds.values_mut() {
            r.out.gone(key);
        }
        self.settle_all();
    }

    /// [`Self::settle_touched`] for every world.
    fn settle_all(&mut self) {
        let touched: Vec<String> = self
            .worlds
            .iter()
            .filter(|(_, r)| !r.out.touched.is_empty())
            .map(|(s, _)| s.clone())
            .collect();
        for slug in touched {
            self.settle_touched(&slug);
        }
    }

    /// `slug`'s phase group, as the registry names it now. A change takes hold at once for a world
    /// that phases: each world it no longer sees is told the characters they no longer share are
    /// gone, each it sees now is handed what they share, and every world's watched blocks are
    /// worked out again.
    pub fn set_group(&mut self, slug: &str, group: Group) {
        let group = match group {
            Group::None => None,
            Group::In(g) => Some(g),
            Group::Unread if self.worlds.contains_key(slug) => return,
            // No registry names a group so: it is alone in it.
            Group::Unread => Some(format!("?{slug}")),
        };
        if self.seeing.groups.get(slug) == group.as_ref() {
            return;
        }
        match group {
            Some(g) => {
                self.seeing.groups.insert(slug.to_owned(), g);
            }
            None => {
                self.seeing.groups.remove(slug);
            }
        }
        if self.worlds.contains_key(slug) {
            self.views_changed = true;
            self.reroute(slug, None, false);
        }
    }

    /// Each phasing world's phase group, as `group_of` names it now ([`Self::set_group`]).
    pub fn regroup(&mut self, group_of: &dyn Fn(&str) -> Group) {
        let slugs: Vec<String> = self.worlds.keys().cloned().collect();
        for slug in slugs {
            let group = group_of(&slug);
            self.set_group(&slug, group);
        }
    }

    /// What the hub's operator has set of phasing, as it is from `now` on.
    pub fn set(&mut self, set: Set, now: f64) {
        self.set_pace(set.pace, now);
        self.set_on(set.on);
    }

    /// Whether the hub phases at all. Off, no world sees another: each is told the characters it
    /// was handed are gone and that it watches nothing, and so sends nothing more. Turned on again,
    /// everything is handed as it stands.
    fn set_on(&mut self, on: bool) {
        if self.seeing.off != on {
            return;
        }
        self.seeing.off = !on;
        self.views_changed = true;
        let slugs: Vec<String> = self.worlds.keys().cloned().collect();
        for owner in &slugs {
            for receiver in slugs.iter().filter(|r| *r != owner) {
                self.hand_over(owner, receiver, None, false);
            }
        }
    }

    /// The pace of each world's messages, each way: from `now` for what goes to it. What it sends
    /// keeps the pace its link was told ([`Self::welcomed`]), since what is over the hub's own goes
    /// nowhere, and a world would go on sending it.
    fn set_pace(&mut self, pace: Rate, now: f64) {
        if self.pace == pace {
            return;
        }
        self.pace = pace;
        for w in self.worlds.values_mut() {
            w.out.given.set_rate(pace, now);
        }
    }

    /// `slug`'s link is welcomed, and told the pace it may send at while it lasts: the pace as it
    /// is now.
    pub fn welcomed(&mut self, slug: &str) {
        self.told.insert(slug.to_owned(), self.pace);
    }

    /// `slug`'s link went: it phases no more, the hub forgets its characters, and what it was
    /// handed. The other worlds hear it is offline (`world`), which takes its phantoms away, and
    /// each place one stood in goes to the next waiting there.
    pub fn link_down(&mut self, slug: &str, now: f64) {
        self.told.remove(slug);
        self.seeing.groups.remove(slug);
        let Some(w) = self.worlds.remove(slug) else {
            return;
        };
        self.keep_paces(&w.characters, now);
        for r in self.worlds.values_mut() {
            r.out.forget(slug);
        }
        self.views_changed = true;
        self.settle_all();
    }

    /// Applies each view whose time has come, and marks the watched blocks to work out again.
    fn apply_views(&mut self, now: f64) {
        let due: Vec<String> = self
            .worlds
            .iter()
            .filter(|(_, w)| w.waiting_view.is_some() && now - w.view_at >= VIEW_EVERY_SECS)
            .map(|(s, _)| s.clone())
            .collect();
        for slug in due {
            let Some(w) = self.worlds.get_mut(&slug) else {
                continue;
            };
            let Some((blocks, blocked, game)) = w.waiting_view.take() else {
                continue;
            };
            let blocked: BTreeSet<String> = blocked.into_iter().collect();
            let blocks: BTreeSet<u16> = blocks.into_iter().collect();
            // Its first view, its game or what it keeps apart decide which worlds it sees; its
            // blocks alone decide only what it is handed, where they changed.
            let seeing = w.off || w.game != game || w.blocked != blocked;
            let changed: BTreeSet<u16> = w.view.symmetric_difference(&blocks).copied().collect();
            w.off = false;
            w.view = blocks;
            w.blocked = blocked;
            w.game = game;
            w.view_at = now;
            if seeing || !changed.is_empty() {
                self.views_changed = true;
                self.reroute(&slug, (!seeing).then_some(&changed), true);
            }
        }
    }

    /// `slug`'s view changed in the blocks `changed`, or (none given) what decides which worlds it
    /// sees did (its game, what it keeps apart, its phase group): what it is handed comes to match
    /// its view, and in the second case what every other world is handed of its characters too
    /// ([`Self::hand_over`]), at the pace of a character made anew where `by_world` says the change
    /// is the world's own doing, not the hub operator's. A world is handed nothing it has already.
    fn reroute(&mut self, slug: &str, changed: Option<&BTreeSet<u16>>, by_world: bool) {
        let others: Vec<String> = self
            .worlds
            .keys()
            .filter(|s| s.as_str() != slug)
            .cloned()
            .collect();
        for owner in &others {
            self.hand_over(owner, slug, changed, false);
        }
        if changed.is_none() {
            for receiver in &others {
                self.hand_over(slug, receiver, None, by_world);
            }
        }
    }

    /// What `receiver` is handed of `owner`'s characters (those standing in the blocks `changed`,
    /// or all) comes to match what decides it now: while the two see each other, each is offered
    /// to it ([`Outbox::offer_anew`]), handed anew or gone as its view holds the character's block,
    /// and handed nothing again when it has it; while they do not, each it was handed is gone for
    /// it, and each waiting waits no more. Each place freed goes to the next waiting there.
    /// `by_owner` says the change is `owner`'s own doing (what it keeps apart, its game, its
    /// phasing): one of its characters gone for `receiver` is made there again at its pace
    /// ([`AFRESH`]).
    fn hand_over(
        &mut self,
        owner: &str,
        receiver: &str,
        changed: Option<&BTreeSet<u16>>,
        by_owner: bool,
    ) {
        let (Some(o), Some(r)) = (self.worlds.get(owner), self.worlds.get(receiver)) else {
            return;
        };
        if self.seeing.sees((owner, o), (receiver, r)) {
            let offers: Vec<Offer> = o
                .characters
                .iter()
                .filter(|(_, c)| {
                    c.state
                        .as_ref()
                        .is_some_and(|s| changed.is_none_or(|blocks| blocks.contains(&s.block())))
                })
                .filter_map(|(key, c)| c.offer(key))
                .collect();
            if let Some(r) = self.worlds.get_mut(receiver) {
                for offer in &offers {
                    r.out.offer_anew(&r.view, offer);
                }
            }
        } else if let Some(r) = self.worlds.get_mut(receiver) {
            for key in r.out.of_world(owner) {
                if by_owner {
                    r.out.went_away(&key);
                } else {
                    r.out.gone(&key);
                }
            }
        }
        self.settle_touched(receiver);
    }

    /// Works out every world's watched blocks, those of its view that a world which sees it views
    /// too (or did until [`LINGER_SECS`] ago), and the worlds it sees, once some view has changed
    /// and [`WORK_OUT_EVERY_SECS`] is up since the last time.
    fn work_out_watched(&mut self, now: f64) {
        self.views_changed |= self.lingers_until.is_some_and(|until| now >= until);
        if !self.views_changed
            || self
                .worked_out_at
                .is_some_and(|at| now - at < WORK_OUT_EVERY_SECS)
        {
            return;
        }
        self.views_changed = false;
        self.worked_out_at = Some(now);
        let worlds: Vec<(&str, &World)> =
            self.worlds.iter().map(|(s, w)| (s.as_str(), w)).collect();
        let mut viewers: HashMap<u16, Vec<usize>> = HashMap::new();
        for (i, (_, w)) in worlds.iter().enumerate() {
            for b in &w.view {
                viewers.entry(*b).or_default().push(i);
            }
        }
        let worked_out: Vec<(BTreeSet<u16>, BTreeSet<String>)> = worlds
            .iter()
            .map(|me| {
                let seen: Vec<bool> = worlds
                    .iter()
                    .map(|other| self.seeing.sees(*me, *other))
                    .collect();
                let viewed = |b: &u16| viewers.get(b).is_some_and(|vs| vs.iter().any(|v| seen[*v]));
                let blocks = me.1.view.iter().filter(|b| viewed(b)).copied().collect();
                let sees = worlds
                    .iter()
                    .zip(&seen)
                    .filter(|(_, seen)| **seen)
                    .map(|((slug, _), _)| (*slug).to_owned())
                    .take(MAX_BLOCKED)
                    .collect();
                (blocks, sees)
            })
            .collect();
        self.lingers_until = None;
        for (w, (mut blocks, sees)) in self.worlds.values_mut().zip(worked_out) {
            for left in w.watched.difference(&blocks) {
                w.lingering.entry(*left).or_insert(now + LINGER_SECS);
            }
            // One that sees nobody any more watches nothing.
            let view = &w.view;
            w.lingering.retain(|b, until| {
                now < *until && !sees.is_empty() && view.contains(b) && !blocks.contains(b)
            });
            blocks.extend(w.lingering.keys());
            for until in w.lingering.values() {
                self.lingers_until = Some(self.lingers_until.map_or(*until, |t| t.min(*until)));
            }
            w.to_tell = !w.off
                && !w
                    .told
                    .as_ref()
                    .is_some_and(|(b, s)| *b == blocks && *s == sees);
            w.watched = blocks;
            w.sees = sees;
        }
    }

    /// The passage of time: views whose time has come are applied, and characters a world has
    /// said nothing of for [`FORGET_SECS`] are gone.
    pub fn tick(&mut self, now: f64) {
        self.apply_views(now);
        if self.swept_at.is_none_or(|at| now - at >= SWEEP_EVERY_SECS) {
            self.swept_at = Some(now);
            self.sweep(now);
        }
        self.work_out_watched(now);
    }

    /// Characters nothing is heard of are gone, what was kept of looks that went is let go, and
    /// those who wait for a place among all a world is handed are looked at again: whoever went
    /// since left one in no block of theirs.
    fn sweep(&mut self, now: f64) {
        let paces_of = &mut self.paces_of;
        self.paces.retain(|key, (_, _, went)| {
            let keep = now - *went < PACES_KEPT_SECS;
            if !keep {
                if let Some(n) = paces_of.get_mut(world_of(key)) {
                    *n = n.saturating_sub(1);
                }
            }
            keep
        });
        paces_of.retain(|_, n| *n > 0);
        let mut stale: Vec<(String, Key)> = Vec::new();
        for (s, w) in &mut self.worlds {
            if std::mem::take(&mut w.out.short) {
                w.out.touched.extend(w.out.places.keys());
            }
            w.out.looks_pace.retain(|_, pace| !pace.full_at(now));
            w.out.made.retain(|_, pace| !pace.full_at(now));
            let made = &w.out.made;
            w.out.went.retain(|key, ()| made.contains_key(key));

            stale.extend(
                w.characters
                    .iter()
                    .filter(|(_, c)| now - c.heard >= FORGET_SECS)
                    .map(|(key, _)| (s.clone(), key.clone())),
            );
        }
        for (slug, key) in stale {
            self.drop_character(&slug, &key, now);
        }
        self.settle_all();
    }

    /// Whether anything still waits to go to a world, or for its time, after [`Self::take`].
    #[must_use]
    pub fn waits(&self) -> bool {
        self.views_changed
            || self
                .worlds
                .values()
                .any(|w| w.to_tell || w.waiting_view.is_some() || !w.out.idle())
    }

    /// The phase messages to send now, each with its world, in order. `room` says how many bytes
    /// more a world's link takes now: a message goes while there is any, and one with none is sent
    /// nothing, everything waiting for it, the latest state of each character replacing the one
    /// before and keeping what that one began. For each world: its watched blocks when they
    /// changed (at most every [`WATCHED_EVERY_SECS`]), the local lines, the characters gone, the
    /// looks, the details, the held items and the states waiting for it, as many messages as its
    /// pace allows, each look before the details, the held items or any state of its character.
    pub fn take(&mut self, now: f64, room: &dyn Fn(&str) -> usize) -> Vec<(String, PhaseMessage)> {
        self.tick(now);
        let mut out = Vec::new();
        for (slug, w) in &mut self.worlds {
            let tell = w.to_tell && now - w.told_at >= WATCHED_EVERY_SECS;
            if !tell && w.out.idle() {
                continue;
            }
            let room = room(slug);
            if room == 0 {
                continue;
            }
            if tell {
                w.told = Some((w.watched.clone(), w.sees.clone()));
                w.told_at = now;
                w.to_tell = false;
                let watched = PhaseMessage::Watched {
                    blocks: w.watched.iter().copied().collect(),
                    worlds: w.sees.iter().cloned().collect(),
                };
                out.push((slug.clone(), watched));
            }
            out.extend(w.out.send(now, room).into_iter().map(|m| (slug.clone(), m)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dereth_network_protocol::phase::{Effect, Face, HeldItem, Motion, Speech};

    fn a(s: &str) -> Address {
        Address::parse(s).expect("an address")
    }

    fn view(blocks: &[u16]) -> PhaseMessage {
        PhaseMessage::View {
            blocks: blocks.to_vec(),
            blocked: Vec::new(),
            off: false,
        }
    }

    fn st(who: &str, block: u16) -> PhaseState {
        PhaseState {
            who: a(who),
            cell: (u32::from(block) << 16) | 0x0019,
            x: 10.0,
            y: 20.0,
            z: 30.0,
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

    fn lk(who: &str) -> Look {
        Look {
            who: a(who),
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

    /// What `take` handed, each state's age set to 0: what a check that uses it is about is which
    /// state goes where, not how old it is by then (`a_states_age_counts_the_time_the_hub_held_it`).
    fn unaged(mut out: Vec<(String, PhaseMessage)>) -> Vec<(String, PhaseMessage)> {
        for (_, m) in &mut out {
            if let PhaseMessage::State { states } = m {
                for s in states {
                    s.age = 0.0;
                }
            }
        }
        out
    }

    /// Everything handed to `slug` in `out`.
    fn to<'a>(out: &'a [(String, PhaseMessage)], slug: &str) -> Vec<&'a PhaseMessage> {
        out.iter()
            .filter(|(s, _)| s == slug)
            .map(|(_, m)| m)
            .collect()
    }

    fn all() -> &'static dyn Fn(&str) -> usize {
        &|_| usize::MAX
    }

    /// Room for everything on every link but bb's, which has none.
    fn bb_full() -> &'static dyn Fn(&str) -> usize {
        &|s| if s == "bb" { 0 } else { usize::MAX }
    }

    /// What a world is told it watches, and the worlds it sees.
    fn watched(blocks: &[u16], worlds: &[&str]) -> PhaseMessage {
        PhaseMessage::Watched {
            blocks: blocks.to_vec(),
            worlds: worlds.iter().map(|w| (*w).to_owned()).collect(),
        }
    }

    fn group(name: &str) -> Group {
        Group::In(name.to_owned())
    }

    /// Two worlds of one game, each viewing the blocks given, at time 0.
    fn two(a_view: &[u16], b_view: &[u16]) -> Phasing {
        let mut p = Phasing::new(PACE);
        p.receive("aa", Game::default(), view(a_view), 0.0).unwrap();
        p.receive("bb", Game::default(), view(b_view), 0.0).unwrap();
        p
    }

    /// Spec: hub: phasing: a world is told the blocks of its view another world views too, and only
    /// those.
    #[test]
    fn a_world_watches_the_blocks_of_its_view_another_world_views() {
        let mut p = two(&[1, 2, 3], &[3, 4]);
        let out = p.take(0.0, all());
        assert_eq!(to(&out, "aa"), vec![&watched(&[3], &["bb"])]);
        assert_eq!(to(&out, "bb"), vec![&watched(&[3], &["aa"])]);
        assert!(
            p.take(0.5, all()).is_empty(),
            "nothing changed, nothing is said"
        );
        // A view within a second of the last waits for its second.
        p.receive("bb", Game::default(), view(&[1, 3, 4]), 0.5)
            .unwrap();
        assert!(p.take(0.6, all()).is_empty());
        let out = p.take(1.0, all());
        assert_eq!(to(&out, "aa"), vec![&watched(&[1, 3], &["bb"])]);
        assert_eq!(to(&out, "bb"), vec![&watched(&[1, 3], &["aa"])]);
    }

    /// Spec: hub: phasing: a character's look goes before its first state, to the worlds viewing its
    /// block alone, and nothing of it goes back to its own world.
    #[test]
    fn a_state_goes_to_the_worlds_viewing_its_block_after_its_look() {
        let mut p = Phasing::new(PACE);
        for (s, v) in [("aa", &[3u16][..]), ("bb", &[3]), ("cc", &[9])] {
            p.receive(s, Game::default(), view(v), 0.0).unwrap();
        }
        p.take(0.0, all());
        // A state before any look is held until the look comes.
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![st("Ann@aa", 3)],
            },
            0.1,
        )
        .unwrap();
        assert!(p.take(0.2, all()).is_empty());
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Look {
                looks: vec![lk("Ann@aa")],
            },
            0.3,
        )
        .unwrap();
        let out = unaged(p.take(0.4, all()));
        assert_eq!(
            to(&out, "bb"),
            vec![
                &PhaseMessage::Look {
                    looks: vec![lk("Ann@aa")]
                },
                &PhaseMessage::State {
                    states: vec![st("Ann@aa", 3)]
                }
            ]
        );
        assert!(to(&out, "aa").is_empty(), "nothing back to its own world");
        assert!(
            to(&out, "cc").is_empty(),
            "a world not viewing the block hears nothing"
        );
        // The next state goes alone, the look once.
        let mut moved = st("Ann@aa", 3);
        moved.x = 11.0;
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![moved.clone()],
            },
            0.5,
        )
        .unwrap();
        let out = unaged(p.take(0.6, all()));
        assert_eq!(
            to(&out, "bb"),
            vec![&PhaseMessage::State {
                states: vec![moved]
            }]
        );
    }

    /// Spec: hub: phasing: a character that leaves a world's view, or that its world says is gone, is
    /// gone for the worlds handed it; one that comes into a world's view is handed to it.
    #[test]
    fn a_character_leaving_a_view_is_gone_and_one_entering_is_handed() {
        let mut p = two(&[3, 4], &[3]);
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Look {
                looks: vec![lk("Ann@aa")],
            },
            0.0,
        )
        .unwrap();
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![st("Ann@aa", 3)],
            },
            0.0,
        )
        .unwrap();
        p.take(0.0, all());
        assert_eq!(p.handed("bb"), 1);
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![st("Ann@aa", 4)],
            },
            0.1,
        )
        .unwrap();
        let out = p.take(0.2, all());
        assert_eq!(
            to(&out, "bb"),
            vec![&PhaseMessage::Gone {
                who: vec![a("Ann@aa")]
            }]
        );
        assert_eq!(p.handed("bb"), 0);
        // bb's view comes to block 4: Ann is handed again, look first.
        p.receive("bb", Game::default(), view(&[3, 4]), 1.0)
            .unwrap();
        let out = p.take(1.0, all());
        let kinds: Vec<&str> = to(&out, "bb").iter().map(|m| m.kind()).collect();
        assert_eq!(kinds, vec!["phase.watched", "phase.look", "phase.state"]);
        // Its world says it is gone.
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Gone {
                who: vec![a("Ann@aa")],
            },
            1.1,
        )
        .unwrap();
        let out = p.take(1.2, all());
        assert_eq!(
            to(&out, "bb"),
            vec![&PhaseMessage::Gone {
                who: vec![a("Ann@aa")]
            }]
        );
        assert_eq!(p.characters("aa"), 0);
    }

    /// Spec: hub: phasing: a character a world shows is gone for it when it leaves the world's view,
    /// even while a new look of it waits to be handed on; and one whose look never reached a world
    /// is never said to be gone there.
    #[test]
    fn a_character_shown_is_gone_even_with_a_new_look_waiting() {
        let mut p = two(&[3, 4], &[3]);
        let send = |p: &mut Phasing, m: PhaseMessage, t: f64| {
            p.receive("aa", Game::default(), m, t).unwrap();
        };
        send(
            &mut p,
            PhaseMessage::Look {
                looks: vec![lk("Ann@aa")],
            },
            0.0,
        );
        send(
            &mut p,
            PhaseMessage::State {
                states: vec![st("Ann@aa", 3)],
            },
            0.0,
        );
        p.take(0.0, all());
        // A new look, which bb's full link keeps waiting, then Ann walks out of bb's view.
        let mut changed = lk("Ann@aa");
        changed.palette = Some(0x0400_007E);
        send(
            &mut p,
            PhaseMessage::Look {
                looks: vec![changed],
            },
            0.1,
        );
        let full = bb_full();
        p.take(0.1, full);
        send(
            &mut p,
            PhaseMessage::State {
                states: vec![st("Ann@aa", 4)],
            },
            0.2,
        );
        let out = p.take(0.3, all());
        assert_eq!(
            to(&out, "bb"),
            vec![&PhaseMessage::Gone {
                who: vec![a("Ann@aa")]
            }]
        );
        // Cara's look and state wait on bb's full link, then she leaves: nothing reached bb.
        send(
            &mut p,
            PhaseMessage::Look {
                looks: vec![lk("Cara@aa")],
            },
            0.4,
        );
        send(
            &mut p,
            PhaseMessage::State {
                states: vec![st("Cara@aa", 3)],
            },
            0.4,
        );
        p.take(0.4, full);
        send(
            &mut p,
            PhaseMessage::State {
                states: vec![st("Cara@aa", 4)],
            },
            0.5,
        );
        assert!(to(&p.take(0.6, all()), "bb").is_empty());
    }

    /// Spec: hub: phasing: a world speaks only for its own characters, and never sends what only the
    /// hub sends.
    #[test]
    fn a_world_speaks_only_for_its_own_characters() {
        let mut p = two(&[3], &[3]);
        assert_eq!(
            p.receive(
                "aa",
                Game::default(),
                PhaseMessage::State {
                    states: vec![st("Ann@aa", 3), st("Bob@bb", 3)],
                },
                0.0,
            ),
            Err(ErrorCode::Identity)
        );
        assert_eq!(p.characters("aa"), 0, "nothing of it is taken");
        for m in [
            PhaseMessage::Say {
                who: a("Bob@bb"),
                how: Speech::Emote,
                text: "waves".into(),
            },
            PhaseMessage::Details {
                details: vec![Details {
                    who: a("Bob@bb"),
                    level: Some(3),
                    heritage: None,
                    gender: None,
                    title: None,
                    face: None,
                }],
            },
        ] {
            assert_eq!(
                p.receive("aa", Game::default(), m, 0.0),
                Err(ErrorCode::Identity)
            );
        }
        assert_eq!(
            p.receive("aa", Game::default(), watched(&[3], &[]), 0.0),
            Err(ErrorCode::Malformed)
        );
    }

    /// Spec: hub: phasing: worlds of two games, or one keeping the other apart, see nothing of each
    /// other.
    #[test]
    fn worlds_of_two_games_or_kept_apart_see_nothing_of_each_other() {
        let mut p = Phasing::new(PACE);
        p.receive("aa", Game::default(), view(&[3]), 0.0).unwrap();
        p.receive("bb", Game::Auberean, view(&[3]), 0.0).unwrap();
        p.receive(
            "cc",
            Game::default(),
            PhaseMessage::View {
                blocks: vec![3],
                blocked: vec!["aa".into()],
                off: false,
            },
            0.0,
        )
        .unwrap();
        let out = p.take(0.0, all());
        for s in ["aa", "bb", "cc"] {
            assert_eq!(to(&out, s), vec![&watched(&[], &[])], "{s}");
        }
        // cc lifts its block: aa and cc see each other.
        p.receive("cc", Game::default(), view(&[3]), 1.0).unwrap();
        let out = p.take(1.0, all());
        assert_eq!(to(&out, "aa"), vec![&watched(&[3], &["cc"])]);
        assert!(to(&out, "bb").is_empty());
    }

    /// Spec: hub: phasing: a world whose link goes is forgotten, with every character it was handed and
    /// every one of its own; the other worlds hear it is offline instead of each going.
    #[test]
    fn a_world_whose_link_goes_is_forgotten() {
        let mut p = two(&[3], &[3]);
        for (s, who) in [("aa", "Ann@aa"), ("bb", "Bob@bb")] {
            p.receive(
                s,
                Game::default(),
                PhaseMessage::Look {
                    looks: vec![lk(who)],
                },
                0.0,
            )
            .unwrap();
            p.receive(
                s,
                Game::default(),
                PhaseMessage::State {
                    states: vec![st(who, 3)],
                },
                0.0,
            )
            .unwrap();
        }
        p.take(0.0, all());
        assert_eq!((p.handed("aa"), p.handed("bb")), (1, 1));
        p.link_down("aa", 0.0);
        assert!(!p.phases("aa"));
        assert_eq!(p.handed("bb"), 0);
        let out = p.take(1.0, all());
        assert_eq!(
            to(&out, "bb"),
            vec![&watched(&[], &[])],
            "no going: the world's own message says it is offline"
        );
    }

    /// Spec: hub: phasing: a character its world has said nothing of for half a minute is gone.
    #[test]
    fn a_character_unheard_for_half_a_minute_is_gone() {
        let mut p = two(&[3], &[3]);
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Look {
                looks: vec![lk("Ann@aa")],
            },
            0.0,
        )
        .unwrap();
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![st("Ann@aa", 3)],
            },
            0.0,
        )
        .unwrap();
        p.take(0.0, all());
        assert!(p.take(FORGET_SECS - 1.0, all()).is_empty());
        let out = p.take(FORGET_SECS, all());
        assert_eq!(
            to(&out, "bb"),
            vec![&PhaseMessage::Gone {
                who: vec![a("Ann@aa")]
            }]
        );
    }

    /// Spec: hub: phasing: a world's states and looks are held to the phase pace, and the hub hands a
    /// world no more than the pace, nor anything while its link has no room, keeping the latest
    /// state of each character for later.
    #[test]
    fn the_pace_holds_both_ways_and_a_full_link_waits() {
        let mut p = two(&[3], &[3]);
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Look {
                looks: vec![lk("Ann@aa")],
            },
            0.0,
        )
        .unwrap();
        // The burst spent, the rest go nowhere.
        assert!((PACE.burst - 40.0).abs() < f64::EPSILON);
        for i in 0..50u32 {
            let mut s = st("Ann@aa", 3);
            s.x = f64::from(i);
            p.receive(
                "aa",
                Game::default(),
                PhaseMessage::State { states: vec![s] },
                0.0,
            )
            .unwrap();
        }
        let none = bb_full();
        assert!(to(&p.take(0.0, none), "bb").is_empty(), "bb's link is full");
        let out = p.take(0.0, all());
        let got = to(&out, "bb");
        let last = got.last().expect("a state");
        let PhaseMessage::State { states } = last else {
            panic!("{last:?}");
        };
        assert_eq!(states.len(), 1, "the latest state alone");
        assert!(
            (states[0].x - 39.0).abs() < 1e-9,
            "the last one inside the pace: {}",
            states[0].x
        );
    }

    /// Spec: link messages: phasing: a state goes on as old as its place is when it goes: the hub
    /// adds the time it held it to the age its world gave it, whether it waits for a world's link
    /// to take more or is the latest a world is handed once it comes to view the block.
    #[test]
    fn a_states_age_counts_the_time_the_hub_held_it() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        p.take(0.0, all());
        let aged = |x: f64, age: f64| PhaseMessage::State {
            states: vec![PhaseState {
                x,
                age,
                ..st("Ann@aa", 3)
            }],
        };
        let ages = |out: &[(String, PhaseMessage)], slug: &str| -> Vec<f64> {
            to(out, slug)
                .into_iter()
                .filter_map(|m| match m {
                    PhaseMessage::State { states } => Some(states[0].age),
                    _ => None,
                })
                .collect()
        };
        p.receive("aa", Game::default(), aged(11.0, 0.25), 1.0)
            .unwrap();
        assert_eq!(
            ages(&p.take(1.0, all()), "bb"),
            [0.25],
            "handed at once: as old as its world said"
        );
        p.receive("aa", Game::default(), aged(12.0, 0.125), 2.0)
            .unwrap();
        let full = bb_full();
        assert!(
            ages(&p.take(2.0, full), "bb").is_empty(),
            "bb's link is full"
        );
        assert_eq!(
            ages(&p.take(2.5, all()), "bb"),
            [0.625],
            "half a second older for the wait"
        );
        // A world that comes to view the block is handed the latest, as old as its place is now.
        p.receive("cc", Game::default(), view(&[3]), 4.0).unwrap();
        assert_eq!(ages(&p.take(4.0, all()), "cc"), [2.125]);
    }

    fn say(who: &str, text: &str) -> PhaseMessage {
        PhaseMessage::Say {
            who: a(who),
            how: Speech::Say,
            text: text.into(),
        }
    }

    fn details(who: &str, level: u32) -> Details {
        Details {
            who: a(who),
            level: Some(level),
            heritage: Some(1),
            gender: Some(1),
            title: None,
            face: None,
        }
    }

    /// `slug`'s character `who`, its look and a state in `block`, sent at `t`.
    fn arrive(p: &mut Phasing, slug: &str, who: &str, block: u16, t: f64) {
        p.receive(
            slug,
            Game::default(),
            PhaseMessage::Look {
                looks: vec![lk(who)],
            },
            t,
        )
        .unwrap();
        p.receive(
            slug,
            Game::default(),
            PhaseMessage::State {
                states: vec![st(who, block)],
            },
            t,
        )
        .unwrap();
    }

    /// Spec: hub: phasing: a character's local line goes, as its world sent it, to each world shown
    /// the character, and to no other: not back to its own world, not to a world that does not view
    /// its block or keeps its world apart, not before its look reached a world.
    #[test]
    fn a_local_line_goes_to_the_worlds_shown_its_speaker() {
        let mut p = Phasing::new(PACE);
        for (s, v, blocked) in [
            ("aa", &[3u16][..], &[][..]),
            ("bb", &[3], &[]),
            ("cc", &[9], &[]),
            ("dd", &[3], &["aa"]),
        ] {
            p.receive(
                s,
                Game::default(),
                PhaseMessage::View {
                    blocks: v.to_vec(),
                    blocked: blocked.iter().map(|b: &&str| (*b).to_owned()).collect(),
                    off: false,
                },
                0.0,
            )
            .unwrap();
        }
        p.take(0.0, all());
        arrive(&mut p, "aa", "Ann@aa", 3, 0.1);
        // A line before Ann's look reached anyone goes nowhere.
        p.receive("aa", Game::default(), say("Ann@aa", "too soon"), 0.1)
            .unwrap();
        let out = p.take(0.2, all());
        assert_eq!(
            to(&out, "bb").iter().map(|m| m.kind()).collect::<Vec<_>>(),
            vec!["phase.look", "phase.state"]
        );
        let line = say("Ann@aa", "evening all");
        p.receive("aa", Game::default(), line.clone(), 0.3).unwrap();
        let out = p.take(0.4, all());
        assert_eq!(to(&out, "bb"), vec![&line]);
        for s in ["aa", "cc", "dd"] {
            assert!(to(&out, s).is_empty(), "nothing to {s}");
        }
        // Once Ann leaves bb's view, her lines no longer reach it.
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![st("Ann@aa", 4)],
            },
            0.5,
        )
        .unwrap();
        p.receive("aa", Game::default(), say("Ann@aa", "bye"), 0.5)
            .unwrap();
        let out = p.take(0.6, all());
        assert_eq!(
            to(&out, "bb"),
            vec![&PhaseMessage::Gone {
                who: vec![a("Ann@aa")]
            }]
        );
    }

    /// Spec: hub: phasing: local lines go ahead of everything else of phasing, held to a pace of
    /// their own (a character's, and its world's characters' together) that states spent to theirs
    /// leave whole; and they wait while a world's link has no room, though never long: one ten
    /// seconds old is said to nobody.
    #[test]
    fn local_lines_go_ahead_of_the_rest_at_a_pace_of_their_own() {
        let mut p = two(&[3], &[3]);
        let crowd = crowd("aa", 12);
        arrive_all(&mut p, "aa", &crowd, 3, 0.0);
        p.take(0.0, all());
        // The pace of its states spent.
        for _ in 0..60 {
            send(
                &mut p,
                "aa",
                PhaseMessage::State {
                    states: vec![st(&crowd[0], 3)],
                },
                0.1,
            );
        }
        let lines = |who: &str, n: usize| -> Vec<PhaseMessage> {
            (0..n).map(|i| say(who, &format!("{i}"))).collect()
        };
        for l in lines(&crowd[0], 50) {
            send(&mut p, "aa", l, 0.1);
        }
        assert!(to(&p.take(0.1, bb_full()), "bb").is_empty(), "no room");
        let out = p.take(0.2, all());
        let got = to(&out, "bb");
        assert_eq!(
            got[..10],
            lines(&crowd[0], 10).iter().collect::<Vec<_>>(),
            "ten at once, in order, ahead of the rest"
        );
        assert!(
            matches!(got[10..], [PhaseMessage::State { .. }]),
            "{:?}",
            &got[10..]
        );
        // Every one of them at once: thirty more, forty in all, and ten a second after.
        for who in &crowd[1..] {
            for l in lines(who, 10) {
                send(&mut p, "aa", l, 0.1);
            }
        }
        let said = |out: &[(String, PhaseMessage)]| {
            to(out, "bb")
                .iter()
                .filter(|m| matches!(m, PhaseMessage::Say { .. }))
                .count()
        };
        assert_eq!(said(&p.take(0.3, all())), 30);
        // Two that wait for room: one said to nobody once ten seconds are up.
        send(&mut p, "aa", say(&crowd[0], "early"), 5.0);
        assert_eq!(said(&p.take(5.0, bb_full())), 0);
        send(&mut p, "aa", say(&crowd[0], "late"), 9.0);
        let out = p.take(5.5 + SAY_WAITS_SECS, all());
        assert_eq!(
            to(&out, "bb")
                .into_iter()
                .filter(|m| matches!(m, PhaseMessage::Say { .. }))
                .collect::<Vec<_>>(),
            [&say(&crowd[0], "late")]
        );
    }

    /// Spec: hub: phasing: what a character's world shares of it goes after its look and before its
    /// state, to the worlds handed it, and again to them whenever it changes, whole, its face too; a
    /// character whose world shares nothing has none sent.
    #[test]
    fn details_go_after_the_look_and_again_when_they_change() {
        let mut p = two(&[3], &[3]);
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Details {
                details: vec![details("Ann@aa", 126)],
            },
            0.0,
        )
        .unwrap();
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        arrive(&mut p, "aa", "Cara@aa", 3, 0.0);
        let out = p.take(0.0, all());
        let got = to(&out, "bb");
        let kinds: Vec<&str> = got.iter().map(|m| m.kind()).collect();
        assert_eq!(
            kinds,
            vec![
                "phase.watched",
                "phase.look",
                "phase.details",
                "phase.state"
            ]
        );
        assert_eq!(
            got[2],
            &PhaseMessage::Details {
                details: vec![details("Ann@aa", 126)]
            },
            "Ann's alone: Cara's world shares nothing of her"
        );
        assert!(to(&out, "aa")
            .iter()
            .all(|m| matches!(m, PhaseMessage::Watched { .. })));
        let changed = Details {
            face: Some(Face {
                eyes_texture: 0x0500_106C,
                nose_texture: 0x0500_1080,
                mouth_texture: 0x0500_10B5,
                eyes_palette: 0x0400_04AE,
                hair_palette: 0x0400_1FD8,
                skin_palette: 0x0400_02BA,
            }),
            ..details("Ann@aa", 127)
        };
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Details {
                details: vec![changed.clone()],
            },
            1.0,
        )
        .unwrap();
        assert_eq!(
            to(&p.take(1.0, all()), "bb"),
            vec![&PhaseMessage::Details {
                details: vec![changed.clone()]
            }]
        );
        // A world that comes to view the block is handed the latest, after the look.
        p.receive("cc", Game::default(), view(&[3]), 2.0).unwrap();
        let out = p.take(2.0, all());
        let got = to(&out, "cc");
        let kinds: Vec<&str> = got.iter().map(|m| m.kind()).collect();
        assert_eq!(
            kinds,
            vec![
                "phase.watched",
                "phase.look",
                "phase.details",
                "phase.state"
            ]
        );
        assert_eq!(
            got[2],
            &PhaseMessage::Details {
                details: vec![changed]
            }
        );
    }

    /// Spec: hub: phasing: an action, effect, sound or jump goes once, with the state that began it:
    /// a world handed the character later, or handed its new look, is handed its state beginning
    /// nothing; and a state that takes the place of one waiting keeps what that one began.
    #[test]
    fn what_a_state_begins_goes_once() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        p.take(0.0, all());
        let mut leveled = st("Ann@aa", 3);
        leveled.effects = vec![Effect {
            script: 0x8A,
            intensity: None,
        }];
        leveled.grounded = false;
        leveled.jump = Some([0.0, 2.0, 6.0]);
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![leveled.clone()],
            },
            0.2,
        )
        .unwrap();
        assert_eq!(
            to(&p.take(0.2, all()), "bb"),
            vec![&PhaseMessage::State {
                states: vec![leveled.clone()]
            }]
        );
        // A new look: bb is handed it, and the state beginning nothing again, if at all.
        let mut changed = lk("Ann@aa");
        changed.palette = Some(0x0400_007E);
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Look {
                looks: vec![changed],
            },
            0.4,
        )
        .unwrap();
        for m in to(&p.take(0.4, all()), "bb") {
            if let PhaseMessage::State { states } = m {
                assert!(states.iter().all(|s| !s.begins()), "{states:?}");
            }
        }
        // cc comes to view the block: Ann's latest state, beginning nothing.
        p.receive("cc", Game::default(), view(&[3]), 1.0).unwrap();
        let out = unaged(p.take(1.0, all()));
        let handed: Vec<&PhaseState> = to(&out, "cc")
            .into_iter()
            .filter_map(|m| match m {
                PhaseMessage::State { states } => Some(states),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(handed, vec![&leveled.settled()]);
        // Two states while bb's link is full: the second takes the first's place, keeping its
        // effect and jump.
        let full = bb_full();
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![leveled.clone()],
            },
            1.1,
        )
        .unwrap();
        p.take(1.1, full);
        let mut walked = st("Ann@aa", 3);
        walked.x = 15.0;
        walked.grounded = false;
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![walked.clone()],
            },
            1.2,
        )
        .unwrap();
        let out = unaged(p.take(1.3, all()));
        let mut want = walked;
        want.effects = leveled.effects.clone();
        want.jump = leveled.jump;
        assert_eq!(
            to(&out, "bb"),
            vec![&PhaseMessage::State { states: vec![want] }]
        );
    }

    /// Spec: hub: phasing: a world whose link goes takes its characters' waiting lines with it.
    #[test]
    fn a_world_whose_link_goes_takes_its_waiting_lines() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        p.take(0.0, all());
        p.receive("aa", Game::default(), say("Ann@aa", "hello"), 0.1)
            .unwrap();
        p.link_down("aa", 0.0);
        assert!(to(&p.take(0.2, all()), "bb")
            .iter()
            .all(|m| matches!(m, PhaseMessage::Watched { .. })));
    }

    /// `n` characters of `slug`'s, named in order.
    fn crowd(slug: &str, n: usize) -> Vec<String> {
        (0..n)
            .map(|i| {
                let letter = |k: usize| char::from(b'a' + u8::try_from(k % 26).expect("a letter"));
                format!("Crowd{}{}@{slug}", letter(i / 26), letter(i))
            })
            .collect()
    }

    /// `slug`'s characters `whos`: their looks, then their states in `block`, in order, sent at `t`.
    fn arrive_all(p: &mut Phasing, slug: &str, whos: &[String], block: u16, t: f64) {
        p.receive(
            slug,
            Game::default(),
            PhaseMessage::Look {
                looks: whos.iter().map(|w| lk(w)).collect(),
            },
            t,
        )
        .unwrap();
        p.receive(
            slug,
            Game::default(),
            PhaseMessage::State {
                states: whos.iter().map(|w| st(w, block)).collect(),
            },
            t,
        )
        .unwrap();
    }

    /// The characters `out` hands `slug` a look of, a state of, and says are gone, by identity key.
    fn handed_to(
        out: &[(String, PhaseMessage)],
        slug: &str,
    ) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
        let (mut looks, mut states, mut gone) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for m in to(out, slug) {
            match m {
                PhaseMessage::Look { looks: l } => looks.extend(l.iter().map(|l| l.who.key())),
                PhaseMessage::State { states: s } => states.extend(s.iter().map(|s| s.who.key())),
                PhaseMessage::Gone { who } => gone.extend(who.iter().map(Address::key)),
                _ => {}
            }
        }
        (looks, states, gone)
    }

    /// The identity keys of `whos`.
    fn keys(whos: &[String]) -> BTreeSet<String> {
        whos.iter().map(|w| a(w).key()).collect()
    }

    /// Spec: hub: phasing: two worlds of one game in two phase groups see nothing of each other,
    /// and two in one group see each other as two in none do.
    #[test]
    fn worlds_in_two_phase_groups_see_nothing_of_each_other() {
        let mut p = Phasing::new(PACE);
        p.set_group("aa", group("east"));
        p.set_group("cc", group("east"));
        for s in ["aa", "bb", "cc"] {
            p.receive(s, Game::default(), view(&[3]), 0.0).unwrap();
        }
        let out = p.take(0.0, all());
        for (s, told) in [
            ("aa", watched(&[3], &["cc"])),
            ("bb", watched(&[], &[])),
            ("cc", watched(&[3], &["aa"])),
        ] {
            assert_eq!(to(&out, s), vec![&told], "{s}");
        }
        arrive(&mut p, "aa", "Ann@aa", 3, 0.1);
        arrive(&mut p, "bb", "Bob@bb", 3, 0.1);
        let out = unaged(p.take(0.2, all()));
        assert_eq!(
            to(&out, "cc"),
            vec![
                &PhaseMessage::Look {
                    looks: vec![lk("Ann@aa")]
                },
                &PhaseMessage::State {
                    states: vec![st("Ann@aa", 3)]
                }
            ],
            "Ann alone: Bob's world is in no group"
        );
        assert!(to(&out, "aa").is_empty(), "nothing of Bob");
        assert!(to(&out, "bb").is_empty(), "nothing of Ann");
    }

    /// Spec: hub: phasing: with no phase group set, every phasing world of a game phases with every
    /// other: worlds the registry puts in no group are routed exactly as worlds never given one.
    #[test]
    fn with_no_phase_group_set_every_world_phases_with_every_other() {
        let run = |p: &mut Phasing, grouped: bool| {
            let mut out = Vec::new();
            for (s, v) in [("aa", &[3u16, 4][..]), ("bb", &[3]), ("cc", &[4])] {
                if grouped {
                    p.set_group(s, group("east"));
                    p.set_group(s, Group::None);
                }
                p.receive(s, Game::default(), view(v), 0.0).unwrap();
            }
            out.extend(p.take(0.0, all()));
            arrive(p, "aa", "Ann@aa", 3, 0.1);
            arrive(p, "bb", "Bob@bb", 3, 0.1);
            arrive(p, "cc", "Cara@cc", 4, 0.1);
            if grouped {
                p.regroup(&|_| Group::None);
            }
            out.extend(p.take(0.2, all()));
            p.receive(
                "aa",
                Game::default(),
                PhaseMessage::State {
                    states: vec![st("Ann@aa", 4)],
                },
                0.3,
            )
            .unwrap();
            p.receive("aa", Game::default(), say("Ann@aa", "over here"), 0.3)
                .unwrap();
            out.extend(p.take(0.4, all()));
            out
        };
        let want = run(&mut Phasing::new(PACE), false);
        assert_eq!(run(&mut Phasing::new(PACE), true), want);
        for (s, who) in [
            ("aa", "bob@bb"),
            ("aa", "cara@cc"),
            ("bb", "ann@aa"),
            ("cc", "ann@aa"),
        ] {
            assert!(
                handed_to(&want, s).0.contains(who),
                "{s} is handed {who}: {want:?}"
            );
        }
    }

    /// Spec: hub: phasing: a change of a linked world's phase group takes hold at once: the worlds it
    /// no longer phases with are told the characters they no longer share are gone, and those it
    /// phases with now are handed them, look first, each world's watched blocks changing with them.
    #[test]
    fn a_change_of_phase_group_takes_hold_at_once() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        arrive(&mut p, "bb", "Bob@bb", 3, 0.0);
        p.take(0.0, all());
        assert_eq!((p.handed("aa"), p.handed("bb")), (1, 1));
        p.set_group("aa", group("east"));
        let out = p.take(1.0, all());
        assert_eq!(
            to(&out, "aa"),
            vec![
                &watched(&[], &[]),
                &PhaseMessage::Gone {
                    who: vec![a("Bob@bb")]
                }
            ]
        );
        assert_eq!(
            to(&out, "bb"),
            vec![
                &watched(&[], &[]),
                &PhaseMessage::Gone {
                    who: vec![a("Ann@aa")]
                }
            ]
        );
        assert_eq!((p.handed("aa"), p.handed("bb")), (0, 0));
        // Apart, its characters' states go nowhere.
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![st("Ann@aa", 3)],
            },
            1.1,
        )
        .unwrap();
        assert!(to(&p.take(1.2, all()), "bb").is_empty());
        // Back in none, each is handed the other's character again, look first.
        p.set_group("aa", Group::None);
        let out = p.take(2.0, all());
        for s in ["aa", "bb"] {
            let kinds: Vec<&str> = to(&out, s).iter().map(|m| m.kind()).collect();
            assert_eq!(
                kinds,
                vec!["phase.watched", "phase.look", "phase.state"],
                "{s}"
            );
        }
        // The same group again changes nothing.
        p.set_group("aa", Group::None);
        assert!(p.take(3.0, all()).is_empty());
    }

    /// Spec: hub: phasing: the hub hands a world at most fifty characters standing in one block, the
    /// first to come; the rest wait, shown nothing and their lines handed on nowhere; another block
    /// has fifty places of its own.
    #[test]
    fn a_world_is_handed_at_most_fifty_characters_in_one_block() {
        assert_eq!(MAX_PER_BLOCK, 50);
        let mut p = two(&[3, 4], &[3, 4]);
        let crowd = crowd("aa", 65);
        arrive_all(&mut p, "aa", &crowd[..60], 3, 0.0);
        arrive_all(&mut p, "aa", &crowd[60..], 4, 0.0);
        let out = p.take(0.0, all());
        let (looks, states, _) = handed_to(&out, "bb");
        let want: BTreeSet<String> = keys(&crowd[..50])
            .union(&keys(&crowd[60..]))
            .cloned()
            .collect();
        assert_eq!(looks, want);
        assert_eq!(states, want);
        assert_eq!(p.handed("bb"), 55);
        p.receive("aa", Game::default(), say(&crowd[55], "let me in"), 0.1)
            .unwrap();
        p.receive("aa", Game::default(), say(&crowd[5], "made it"), 0.1)
            .unwrap();
        assert_eq!(
            to(&p.take(0.2, all()), "bb"),
            vec![&say(&crowd[5], "made it")],
            "a line of one handed alone"
        );
    }

    /// Spec: hub: phasing: a character handed to a world stays handed as it walks in the world's
    /// view, but never as one more than a block holds: walking into a full one, the latest to come
    /// of the world with the most there is gone, and waits for a place there.
    #[test]
    fn one_who_walks_into_a_full_block_makes_the_latest_there_wait() {
        let mut p = two(&[3, 4], &[3, 4]);
        arrive(&mut p, "aa", "Zed@aa", 4, 0.0);
        let crowd = crowd("aa", 50);
        arrive_all(&mut p, "aa", &crowd, 3, 0.0);
        p.take(0.0, all());
        assert_eq!(p.handed("bb"), 51, "Zed and fifty");
        let walk = |p: &mut Phasing, who: &str, block: u16, t: f64| {
            let states = vec![st(who, block)];
            send(p, "aa", PhaseMessage::State { states }, t);
        };
        // Zed walks on in the same block, and stays handed.
        walk(&mut p, "Zed@aa", 4, 0.1);
        assert_eq!(
            handed_to(&p.take(0.2, all()), "bb"),
            (BTreeSet::new(), keys_of(&["Zed@aa"]), BTreeSet::new())
        );
        walk(&mut p, "Zed@aa", 3, 0.3);
        assert_eq!(
            handed_to(&p.take(0.4, all()), "bb").2,
            keys_of(&["Zed@aa"]),
            "the latest to come there"
        );
        assert_eq!(p.handed("bb"), 50);
        // One of the fifty goes, and Zed has its place, the look first.
        send(
            &mut p,
            "aa",
            PhaseMessage::Gone {
                who: vec![a(&crowd[0])],
            },
            0.5,
        );
        assert_eq!(
            handed_to(&p.take(0.6, all()), "bb"),
            (
                keys_of(&["Zed@aa"]),
                keys_of(&["Zed@aa"]),
                keys(&crowd[..1])
            )
        );
    }

    /// Spec: hub: phasing: when a character handed to a world leaves its block, leaves the world's
    /// view or goes with its world's link, the characters waiting in that block are handed in its
    /// place, the longest waiting first, each its look first and then its latest state.
    #[test]
    fn the_longest_waiting_is_handed_when_a_place_frees() {
        let mut p = Phasing::new(PACE);
        for s in ["aa", "bb", "cc"] {
            p.receive(s, Game::default(), view(&[3, 4]), 0.0).unwrap();
        }
        arrive(&mut p, "cc", "Cara@cc", 3, 0.0);
        // Cara and forty-nine of the crowd are handed to bb; the other three wait, in order.
        let crowd = crowd("aa", 52);
        arrive_all(&mut p, "aa", &crowd, 3, 0.0);
        let (looks, ..) = handed_to(&p.take(0.0, all()), "bb");
        assert_eq!(looks.len(), 50);
        assert!(looks.contains("cara@cc"));
        let walk = |p: &mut Phasing, who: &str, block: u16, t: f64| {
            p.receive(
                "aa",
                Game::default(),
                PhaseMessage::State {
                    states: vec![st(who, block)],
                },
                t,
            )
            .unwrap();
        };
        // One of the crowd walks to block 4: handed still, and the first waiting is handed.
        walk(&mut p, &crowd[0], 4, 0.1);
        let out = unaged(p.take(0.2, all()));
        let (looks, states, gone) = handed_to(&out, "bb");
        assert_eq!(looks, keys(&crowd[49..50]));
        assert_eq!(states, keys(&[crowd[0].clone(), crowd[49].clone()]));
        assert!(gone.is_empty());
        let handed_state = to(&out, "bb").into_iter().find_map(|m| match m {
            PhaseMessage::State { states } => {
                states.iter().find(|s| s.who.key() == a(&crowd[49]).key())
            }
            _ => None,
        });
        assert_eq!(handed_state, Some(&st(&crowd[49], 3)), "its latest state");
        // One walks out of the view: gone, and the next waiting is handed.
        walk(&mut p, &crowd[1], 9, 0.3);
        assert_eq!(
            handed_to(&p.take(0.4, all()), "bb"),
            (
                keys(&crowd[50..51]),
                keys(&crowd[50..51]),
                keys(&crowd[1..2])
            )
        );
        // Cara's world's link goes: the last waiting is handed in her place.
        p.link_down("cc", 0.0);
        let (looks, ..) = handed_to(&p.take(0.5, all()), "bb");
        assert_eq!(looks, keys(&crowd[51..]));
        assert_eq!(p.handed("bb"), 51, "fifty in block 3, one in block 4");
    }

    /// What `who` holds: a staff in the right hand, of `setup`.
    fn holding(who: &str, setup: u32) -> Held {
        Held {
            who: a(who),
            items: vec![HeldItem {
                location: 1,
                placement: 1,
                setup,
                palette: None,
                subpalettes: Vec::new(),
                textures: Vec::new(),
                parts: Vec::new(),
                scale: None,
                translucency: None,
                name: "Ebon Staff".into(),
            }],
        }
    }

    fn held_msg(h: Held) -> PhaseMessage {
        PhaseMessage::Held { held: vec![h] }
    }

    /// The kinds of what `out` hands `slug`.
    fn kinds<'a>(out: &'a [(String, PhaseMessage)], slug: &str) -> Vec<&'a str> {
        to(out, slug).iter().map(|m| m.kind()).collect()
    }

    /// Spec: hub: phasing: what a character holds goes after its look and before its state, to the
    /// worlds handed it, and again to them whenever it changes; a world that comes to view its
    /// block is handed the latest; a character whose world never says has none sent.
    #[test]
    fn held_items_go_after_the_look_and_again_when_they_change() {
        let mut p = two(&[3], &[3]);
        p.receive(
            "aa",
            Game::default(),
            held_msg(holding("Ann@aa", 0x0200_0E00)),
            0.0,
        )
        .unwrap();
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        arrive(&mut p, "aa", "Cara@aa", 3, 0.0);
        let out = p.take(0.0, all());
        assert_eq!(
            kinds(&out, "bb"),
            vec!["phase.watched", "phase.look", "phase.held", "phase.state"]
        );
        assert_eq!(
            to(&out, "bb")[2],
            &held_msg(holding("Ann@aa", 0x0200_0E00)),
            "Ann's alone: Cara's world never said what she holds"
        );
        assert!(to(&out, "aa")
            .iter()
            .all(|m| matches!(m, PhaseMessage::Watched { .. })));
        // Ann wields another; then puts it away.
        p.receive(
            "aa",
            Game::default(),
            held_msg(holding("Ann@aa", 0x0200_0E01)),
            1.0,
        )
        .unwrap();
        assert_eq!(
            to(&p.take(1.0, all()), "bb"),
            vec![&held_msg(holding("Ann@aa", 0x0200_0E01))]
        );
        let empty = Held {
            who: a("Ann@aa"),
            items: Vec::new(),
        };
        p.receive("aa", Game::default(), held_msg(empty.clone()), 2.0)
            .unwrap();
        assert_eq!(
            to(&p.take(2.0, all()), "bb"),
            vec![&held_msg(empty.clone())]
        );
        // A new look is handed alone: what she holds went already.
        let mut changed = lk("Ann@aa");
        changed.palette = Some(0x0400_007E);
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Look {
                looks: vec![changed],
            },
            2.1,
        )
        .unwrap();
        assert_eq!(kinds(&p.take(2.1, all()), "bb"), vec!["phase.look"]);
        // A world that comes to view the block is handed the latest, after the look.
        p.receive("cc", Game::default(), view(&[3]), 3.0).unwrap();
        let out = p.take(3.0, all());
        assert_eq!(
            kinds(&out, "cc"),
            vec!["phase.watched", "phase.look", "phase.held", "phase.state"]
        );
        assert_eq!(to(&out, "cc")[2], &held_msg(empty));
    }

    /// Spec: hub: phasing: a character whose world moves it out of another world's view and back over
    /// and over, stops phasing and starts again, keeps that world apart and lets it in again, or
    /// whose link goes and comes back, is made again there twice at once and then once every five
    /// seconds, as one its world says went; a view of the other world's own that changes is no such
    /// going.
    #[test]
    fn a_character_moved_out_of_view_and_back_or_its_world_off_and_on_waits_to_show_again() {
        // Out of bb's view and back, ten times a second.
        let mut p = two(&[3, 9], &[3]);
        let mut shown = 0;
        for i in 0..100 {
            let t = f64::from(i) * 0.1;
            arrive(&mut p, "aa", "Ann@aa", 3, t);
            shown += handed_to(&p.take(t, all()), "bb").0.len();
            arrive(&mut p, "aa", "Ann@aa", 9, t + 0.05);
            p.take(t + 0.05, all());
        }
        assert_eq!(
            shown, 3,
            "out of view and back: two at once and one five seconds on"
        );
        // Its world off and on, once a second.
        let mut p = two(&[3], &[3]);
        let off = PhaseMessage::View {
            blocks: Vec::new(),
            blocked: Vec::new(),
            off: true,
        };
        let mut shown = 0;
        for i in 0..10 {
            let t = f64::from(i);
            p.receive("aa", Game::default(), view(&[3]), t).unwrap();
            arrive(&mut p, "aa", "Ann@aa", 3, t);
            shown += handed_to(&p.take(t, all()), "bb").0.len();
            p.receive("aa", Game::default(), off.clone(), t + 0.5)
                .unwrap();
            p.take(t + 0.5, all());
        }
        assert_eq!(shown, 3, "off and on: two at once and one five seconds on");
        // Its world keeping bb apart and letting it in again, every two seconds.
        let mut p = two(&[3], &[3]);
        let mut shown = 0;
        for i in 0..10 {
            let t = f64::from(i) * 2.0;
            p.receive("aa", Game::default(), view(&[3]), t).unwrap();
            arrive(&mut p, "aa", "Ann@aa", 3, t);
            shown += handed_to(&p.take(t, all()), "bb").0.len();
            let apart = PhaseMessage::View {
                blocks: vec![3],
                blocked: vec!["bb".into()],
                off: false,
            };
            p.receive("aa", Game::default(), apart, t + 1.0).unwrap();
            p.take(t + 1.0, all());
        }
        assert!(
            shown <= 6,
            "kept apart and let in: at its pace, not {shown} times"
        );
        // Its link going and coming back, every second.
        let mut p = two(&[3], &[3]);
        let mut shown = 0;
        for i in 0..10 {
            let t = f64::from(i);
            p.receive("aa", Game::default(), view(&[3]), t).unwrap();
            arrive(&mut p, "aa", "Ann@aa", 3, t);
            shown += handed_to(&p.take(t, all()), "bb").0.len();
            p.link_down("aa", t + 0.5);
            p.take(t + 0.5, all());
        }
        assert_eq!(shown, 3, "a link that goes and comes back: at its pace");
        // bb's own view that leaves her block and comes back hands her again at once, each time.
        let mut p = two(&[3], &[3]);
        let mut shown = 0;
        for i in 0..6 {
            let t = f64::from(i) * 2.0;
            p.receive("bb", Game::default(), view(&[3]), t).unwrap();
            arrive(&mut p, "aa", "Ann@aa", 3, t);
            shown += handed_to(&p.take(t, all()), "bb").0.len();
            p.receive("bb", Game::default(), view(&[4]), t + 1.0)
                .unwrap();
            p.take(t + 1.0, all());
        }
        assert_eq!(shown, 6, "the other world's own view: at once each time");
        // The hub's operator putting her world in a group of its own and back: the same.
        let mut p = two(&[3], &[3]);
        let mut shown = 0;
        for i in 0..6 {
            let t = f64::from(i) * 2.0;
            p.set_group("aa", Group::None);
            arrive(&mut p, "aa", "Ann@aa", 3, t);
            shown += handed_to(&p.take(t, all()), "bb").0.len();
            p.set_group("aa", group("east"));
            p.take(t + 1.0, all());
        }
        assert_eq!(shown, 6, "the operator's groups: at once each time");
    }

    /// Spec: hub: phasing: a character that goes and comes back takes up the paces it left: what it
    /// says is held to them as if it had never gone.
    #[test]
    fn a_character_that_goes_and_comes_back_keeps_its_paces() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        p.take(0.0, all());
        let said = |out: &[(String, PhaseMessage)]| {
            to(out, "bb")
                .iter()
                .filter(|m| matches!(m, PhaseMessage::Say { .. }))
                .count()
        };
        let ten = |p: &mut Phasing, t: f64| {
            for i in 0..10 {
                send(p, "aa", say("Ann@aa", &format!("line {i}")), t);
            }
        };
        ten(&mut p, 0.1);
        assert_eq!(said(&p.take(0.1, all())), 10, "ten at once");
        let gone = PhaseMessage::Gone {
            who: vec![a("Ann@aa")],
        };
        send(&mut p, "aa", gone, 0.2);
        assert_eq!(kinds(&p.take(0.2, all()), "bb"), ["phase.gone"]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.3);
        assert!(kinds(&p.take(0.3, all()), "bb").contains(&"phase.look"));
        ten(&mut p, 2.3);
        let again = said(&p.take(2.3, all()));
        assert_eq!(again, 1, "what two seconds give back, not ten afresh");
        // Its world's view off and on, and its link gone and back: the same, once bb is shown her
        // again (at the pace of one made anew).
        let shown_again = |p: &mut Phasing, from: f64| -> f64 {
            let mut t = from;
            while t < from + 10.0 {
                let out = p.take(t, all());
                if kinds(&out, "bb").contains(&"phase.look") {
                    return t;
                }
                t += 0.25;
            }
            panic!("bb is shown Ann again");
        };
        let off = PhaseMessage::View {
            blocks: Vec::new(),
            blocked: Vec::new(),
            off: true,
        };
        p.receive("aa", Game::default(), off, 2.5).unwrap();
        p.take(2.5, all());
        p.receive("aa", Game::default(), view(&[3]), 3.5).unwrap();
        arrive(&mut p, "aa", "Ann@aa", 3, 3.5);
        let t = shown_again(&mut p, 3.5);
        ten(&mut p, t + 0.1);
        let again = said(&p.take(t + 0.1, all()));
        assert!(again <= 2, "off and on: {again}, not ten afresh");
        p.link_down("aa", t + 0.5);
        p.take(t + 0.5, all());
        p.receive("aa", Game::default(), view(&[3]), t + 1.5)
            .unwrap();
        arrive(&mut p, "aa", "Ann@aa", 3, t + 1.5);
        let t = shown_again(&mut p, t + 1.5);
        ten(&mut p, t + 0.1);
        let again = said(&p.take(t + 0.1, all()));
        assert!(again <= 4, "relinked: {again}, not ten afresh");
    }

    /// Spec: hub: phasing: the paces of characters that went are kept for at most as many of one
    /// world's as it may have characters, so that a world making up names without end holds no more
    /// of the hub; one that comes back takes its paces up, and they go a minute after it went.
    #[test]
    fn a_world_making_up_names_without_end_has_no_more_paces_kept_than_characters() {
        let mut p = two(&[3], &[3]);
        let paces = (
            Bucket::new(BEGINS, 0.0),
            Bucket::new(SAYS_PER_CHARACTER, 0.0),
        );
        let name = |i: usize| {
            let l = |k: usize| char::from(b'a' + u8::try_from(k % 26).expect("a letter"));
            format!("C{}{}{}@aa", l(i / 676), l(i / 26), l(i))
        };
        for i in 0..2_500 {
            p.keep_pace(&key_of(&a(&name(i))), paces, 0.0);
        }
        p.keep_pace(&key_of(&a("Bob@bb")), paces, 0.0);
        assert_eq!(p.paces.len(), MAX_CHARACTERS + 1);
        assert_eq!(p.paces_of["aa"], MAX_CHARACTERS);
        arrive(&mut p, "aa", &name(1), 3, 1.0);
        assert_eq!(p.paces_of["aa"], MAX_CHARACTERS - 1, "taken up");
        // Unheard for half a minute, the one that came back goes again; a minute on, all are let go.
        p.take(31.0, all());
        p.take(92.0, all());
        assert!(
            p.paces.is_empty() && p.paces_of.is_empty(),
            "let go a minute after they went"
        );
    }

    /// Spec: hub: phasing: what a character holds goes with it: once its world says it is gone, or
    /// says nothing of it for half a minute, a world handed it again is handed its look and state
    /// and nothing it held before; and nothing it holds goes to a world it is gone for.
    #[test]
    fn held_items_go_with_their_character() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        p.receive(
            "aa",
            Game::default(),
            held_msg(holding("Ann@aa", 0x0200_0E00)),
            0.0,
        )
        .unwrap();
        assert!(kinds(&p.take(0.0, all()), "bb").contains(&"phase.held"));
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Gone {
                who: vec![a("Ann@aa")],
            },
            0.1,
        )
        .unwrap();
        assert_eq!(kinds(&p.take(0.1, all()), "bb"), vec!["phase.gone"]);
        arrive(&mut p, "aa", "Ann@aa", 3, 1.2);
        assert_eq!(
            kinds(&p.take(1.2, all()), "bb"),
            vec!["phase.look", "phase.state"],
            "nothing she held before she went"
        );
        // Unheard for half a minute, likewise.
        let t = 1.3;
        p.receive(
            "aa",
            Game::default(),
            held_msg(holding("Ann@aa", 0x0200_0E00)),
            t,
        )
        .unwrap();
        assert_eq!(kinds(&p.take(t, all()), "bb"), vec!["phase.held"]);
        assert_eq!(
            kinds(&p.take(t + FORGET_SECS, all()), "bb"),
            vec!["phase.gone"]
        );
        let t = t + 1.0 + FORGET_SECS;
        arrive(&mut p, "aa", "Ann@aa", 3, t);
        assert_eq!(
            kinds(&p.take(t, all()), "bb"),
            vec!["phase.look", "phase.state"]
        );
        // What she holds while she stands where bb does not view goes nowhere.
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::State {
                states: vec![st("Ann@aa", 9)],
            },
            t + 0.1,
        )
        .unwrap();
        assert_eq!(kinds(&p.take(t + 0.1, all()), "bb"), vec!["phase.gone"]);
        p.receive(
            "aa",
            Game::default(),
            held_msg(holding("Ann@aa", 0x0200_0E01)),
            t + 0.2,
        )
        .unwrap();
        assert!(p.take(t + 0.2, all()).is_empty());
    }

    /// Spec: hub: phasing: a character the fifty in its block held back is handed what it holds
    /// with its look, once a place frees there, and not before.
    #[test]
    fn a_character_held_back_is_handed_what_it_holds_with_its_look() {
        let mut p = two(&[3], &[3]);
        let crowd = crowd("aa", 51);
        arrive_all(&mut p, "aa", &crowd, 3, 0.0);
        let last = &crowd[50];
        p.receive(
            "aa",
            Game::default(),
            held_msg(holding(last, 0x0200_0E00)),
            0.0,
        )
        .unwrap();
        let out = p.take(0.0, all());
        assert!(
            !kinds(&out, "bb").contains(&"phase.held"),
            "nothing of the fifty-first: {out:?}"
        );
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::Gone {
                who: vec![a(&crowd[0])],
            },
            0.1,
        )
        .unwrap();
        let out = p.take(0.1, all());
        assert_eq!(
            kinds(&out, "bb"),
            vec!["phase.gone", "phase.look", "phase.held", "phase.state"]
        );
        assert_eq!(to(&out, "bb")[2], &held_msg(holding(last, 0x0200_0E00)));
    }

    /// Spec: hub: phasing: a world speaks only for its own characters' held items, and what a world
    /// says they hold counts against the pace of its looks.
    #[test]
    fn held_items_are_a_worlds_own_and_held_to_the_pace() {
        let mut p = two(&[3], &[3]);
        assert_eq!(
            p.receive(
                "aa",
                Game::default(),
                held_msg(holding("Bob@bb", 0x0200_0E00)),
                0.0
            ),
            Err(ErrorCode::Identity)
        );
        assert_eq!(p.characters("aa"), 0, "nothing of it is taken");
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        p.take(0.0, all());
        // The look took one of the burst of 200; the held items spend the rest.
        assert!((LOOKS_AT_ONCE - 200.0).abs() < f64::EPSILON);
        for i in 0..199u32 {
            p.receive(
                "aa",
                Game::default(),
                held_msg(holding("Ann@aa", 0x0200_1000 + i)),
                0.0,
            )
            .unwrap();
        }
        p.receive(
            "aa",
            Game::default(),
            held_msg(holding("Ann@aa", 0x0200_0E00)),
            0.0,
        )
        .unwrap();
        let out = p.take(0.0, all());
        let last = 0x0200_1000 + 198;
        assert_eq!(
            to(&out, "bb"),
            vec![&held_msg(holding("Ann@aa", last))],
            "the last within the pace, the one over it gone nowhere"
        );
    }

    /// Three worlds viewing blocks 3 and 4, at time 0, with Ann of aa and Bob of bb in block 3 and
    /// Cara of cc in block 4, each handed to the other two.
    fn three_sharing() -> Phasing {
        let mut p = Phasing::new(PACE);
        for s in ["aa", "bb", "cc"] {
            p.receive(s, Game::default(), view(&[3, 4]), 0.0).unwrap();
        }
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        arrive(&mut p, "bb", "Bob@bb", 3, 0.0);
        arrive(&mut p, "cc", "Cara@cc", 4, 0.0);
        p.take(0.0, all());
        assert_eq!((p.handed("aa"), p.handed("bb"), p.handed("cc")), (2, 2, 2));
        p
    }

    /// The identity keys of `whos`, given as addresses.
    fn keys_of(whos: &[&str]) -> BTreeSet<String> {
        whos.iter().map(|w| a(w).key()).collect()
    }

    /// Spec: hub: phasing: a change of a world's blocks alone hands no world a state it already
    /// has: not the world whose view changed, not the others, and nothing of its own characters.
    #[test]
    fn a_view_change_hands_no_world_a_state_it_already_has() {
        let mut p = three_sharing();
        for (t, blocks) in [(1.0, &[3u16, 4, 5][..]), (2.0, &[3, 4]), (3.0, &[4, 3, 9])] {
            p.receive("aa", Game::default(), view(blocks), t).unwrap();
            let out = p.take(t, all());
            for s in ["aa", "bb", "cc"] {
                assert!(
                    to(&out, s)
                        .iter()
                        .all(|m| matches!(m, PhaseMessage::Watched { .. })),
                    "{t}: {s} was handed {out:?}"
                );
            }
        }
        assert_eq!((p.handed("aa"), p.handed("bb"), p.handed("cc")), (2, 2, 2));
    }

    /// Spec: hub: phasing: a change of a world's view hands it the characters that came into its
    /// view and tells it those that left are gone, and no other world hears anything of it.
    #[test]
    fn a_view_change_hands_its_world_what_came_into_view_and_takes_what_left() {
        let mut p = Phasing::new(PACE);
        p.receive("aa", Game::default(), view(&[3]), 0.0).unwrap();
        for s in ["bb", "cc"] {
            p.receive(s, Game::default(), view(&[3, 4]), 0.0).unwrap();
        }
        arrive(&mut p, "bb", "Bob@bb", 3, 0.0);
        arrive(&mut p, "bb", "Zed@bb", 4, 0.0);
        arrive(&mut p, "cc", "Cara@cc", 3, 0.0);
        p.take(0.0, all());
        assert_eq!(p.handed("aa"), 2);
        p.receive("aa", Game::default(), view(&[4]), 1.0).unwrap();
        let out = p.take(1.0, all());
        assert_eq!(
            handed_to(&out, "aa"),
            (
                keys_of(&["Zed@bb"]),
                keys_of(&["Zed@bb"]),
                keys_of(&["Bob@bb", "Cara@cc"])
            )
        );
        for s in ["bb", "cc"] {
            assert!(
                to(&out, s)
                    .iter()
                    .all(|m| matches!(m, PhaseMessage::Watched { .. })),
                "{s} was handed {out:?}"
            );
        }
    }

    /// Spec: hub: phasing: a change of what decides which worlds see each other (what a world keeps
    /// apart, its game, its phase group) still takes hold both ways at once: each world told the
    /// characters it no longer shares are gone and handed, look first, those it now shares; and a
    /// world it changes nothing for is handed nothing again.
    #[test]
    fn a_change_of_what_decides_seeing_takes_hold_both_ways() {
        let mut p = three_sharing();
        let none = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        // aa keeps bb apart, its blocks as they were.
        p.receive(
            "aa",
            Game::default(),
            PhaseMessage::View {
                blocks: vec![3, 4],
                blocked: vec!["bb".into()],
                off: false,
            },
            1.0,
        )
        .unwrap();
        let out = p.take(1.0, all());
        assert_eq!(
            handed_to(&out, "aa"),
            (BTreeSet::new(), BTreeSet::new(), keys_of(&["Bob@bb"]))
        );
        assert_eq!(
            handed_to(&out, "bb"),
            (BTreeSet::new(), BTreeSet::new(), keys_of(&["Ann@aa"]))
        );
        assert_eq!(handed_to(&out, "cc"), none, "cc's sharing did not change");
        // aa lets bb in again.
        p.receive("aa", Game::default(), view(&[3, 4]), 2.0)
            .unwrap();
        let out = p.take(2.0, all());
        let bob = keys_of(&["Bob@bb"]);
        let ann = keys_of(&["Ann@aa"]);
        assert_eq!(
            handed_to(&out, "aa"),
            (bob.clone(), bob.clone(), BTreeSet::new())
        );
        assert_eq!(
            handed_to(&out, "bb"),
            (ann.clone(), ann.clone(), BTreeSet::new())
        );
        assert_eq!(
            kinds(&out, "bb")[..3],
            ["phase.watched", "phase.look", "phase.state"]
        );
        assert_eq!(handed_to(&out, "cc"), none);
        // aa's game is another: it shares nothing with either.
        p.receive("aa", Game::Auberean, view(&[3, 4]), 3.0).unwrap();
        let out = p.take(3.0, all());
        assert_eq!(handed_to(&out, "aa").2, keys_of(&["Bob@bb", "Cara@cc"]));
        for s in ["bb", "cc"] {
            assert_eq!(
                handed_to(&out, s),
                (BTreeSet::new(), BTreeSet::new(), ann.clone()),
                "{s}"
            );
        }
        // Back to its own game a while later: a world changing its own seeing over and over has
        // its characters made again elsewhere only at their pace.
        p.receive("aa", Game::default(), view(&[3, 4]), 8.0)
            .unwrap();
        p.take(8.0, all());
        assert_eq!((p.handed("aa"), p.handed("bb"), p.handed("cc")), (2, 2, 2));
        // bb goes to a phase group of its own: cc is told Bob is gone, and handed nothing again.
        p.set_group("bb", group("east"));
        let out = p.take(9.0, all());
        assert_eq!(
            handed_to(&out, "bb"),
            (
                BTreeSet::new(),
                BTreeSet::new(),
                keys_of(&["Ann@aa", "Cara@cc"])
            )
        );
        for s in ["aa", "cc"] {
            assert_eq!(
                handed_to(&out, s),
                (BTreeSet::new(), BTreeSet::new(), bob.clone()),
                "{s}"
            );
        }
        p.set_group("bb", Group::None);
        let out = p.take(10.0, all());
        assert_eq!(handed_to(&out, "bb").0, keys_of(&["Ann@aa", "Cara@cc"]));
        for s in ["aa", "cc"] {
            assert_eq!(
                handed_to(&out, s),
                (bob.clone(), bob.clone(), BTreeSet::new()),
                "{s}"
            );
        }
    }

    /// `slug` is handed one message at a time from `t` on, and one more each tenth of a second.
    fn one_at_a_time(p: &mut Phasing, slug: &str, t: f64) {
        let pace = Rate { burst: 1.0, ..PACE };
        p.worlds.get_mut(slug).expect("a world").out.given = Bucket::new(pace, t);
    }

    fn send(p: &mut Phasing, slug: &str, m: PhaseMessage, t: f64) {
        p.receive(slug, Game::default(), m, t).unwrap();
    }

    fn look_msg(who: &str, palette: u32) -> PhaseMessage {
        let mut look = lk(who);
        look.palette = Some(palette);
        PhaseMessage::Look { looks: vec![look] }
    }

    /// Spec: hub: phasing: a world is handed three of a character's looks in a row at once, and past
    /// them one a second, the latest alone; its details and its held items likewise; one a world
    /// sends again unchanged goes nowhere.
    #[test]
    fn what_changes_over_and_over_goes_once_a_second_and_the_latest_alone() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        let details_msg = |level: u32| PhaseMessage::Details {
            details: vec![details("Ann@aa", level)],
        };
        let change = |p: &mut Phasing, i: u32, t: f64| {
            send(p, "aa", look_msg("Ann@aa", 0x0400_0000 + i), t);
            send(p, "aa", details_msg(i), t);
            send(p, "aa", held_msg(holding("Ann@aa", 0x0200_0000 + i)), t);
        };
        change(&mut p, 1, 0.0);
        let all_kinds = vec!["phase.look", "phase.details", "phase.held"];
        assert_eq!(
            kinds(&p.take(0.0, all()), "bb")[1..4],
            all_kinds,
            "the first"
        );
        for (i, t) in [(2, 0.1), (3, 0.2)] {
            change(&mut p, i, t);
            assert_eq!(kinds(&p.take(t, all()), "bb"), all_kinds, "at {t}");
        }
        for (i, t) in [(4, 0.3), (5, 0.6), (6, 0.9)] {
            change(&mut p, i, t);
            assert!(p.take(t, all()).is_empty(), "at {t}");
        }
        assert_eq!(
            to(&p.take(1.0, all()), "bb"),
            vec![
                &look_msg("Ann@aa", 0x0400_0006),
                &details_msg(6),
                &held_msg(holding("Ann@aa", 0x0200_0006))
            ]
        );
        change(&mut p, 6, 9.0);
        assert!(p.take(9.0, all()).is_empty(), "nothing changed");
    }

    /// Spec: hub: phasing: a character that goes and comes back over and over is made again in another
    /// world twice at once and then once every five seconds, so that no world can make its phantoms
    /// blink in another.
    #[test]
    fn a_character_gone_and_back_over_and_over_waits_to_show_again() {
        let mut p = two(&[3], &[3]);
        let gone = PhaseMessage::Gone {
            who: vec![a("Ann@aa")],
        };
        let mut shown = 0;
        for i in 0..100 {
            let t = f64::from(i) * 0.1;
            arrive(&mut p, "aa", "Ann@aa", 3, t);
            shown += handed_to(&p.take(t, all()), "bb").0.len();
            send(&mut p, "aa", gone.clone(), t + 0.05);
            p.take(t + 0.05, all());
        }
        assert_eq!(
            shown, 3,
            "of a hundred in ten seconds, two at once and one five seconds on"
        );
    }

    /// Spec: hub: phasing: when more waits for a world than its pace carries, the kinds of message
    /// take turns: a flood of looks holds up no going, and no state of a character shown.
    #[test]
    fn the_kinds_of_message_take_turns_when_the_pace_runs_out() {
        let mut p = two(&[3, 4, 5], &[3, 4, 5]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        arrive(&mut p, "aa", "Bea@aa", 3, 0.0);
        p.take(0.0, all());
        one_at_a_time(&mut p, "bb", 2.0);
        // Three blocks fill with characters not shown yet, more than one message's looks.
        for (block, c) in [(3, "C"), (4, "D"), (5, "E")] {
            arrive_all(&mut p, "aa", &named(c, 48), block, 2.0);
        }
        send(&mut p, "aa", look_msg("Ann@aa", 0x0400_007E), 2.0);
        send(
            &mut p,
            "aa",
            PhaseMessage::Details {
                details: vec![details("Ann@aa", 5)],
            },
            2.0,
        );
        send(&mut p, "aa", held_msg(holding("Ann@aa", 0x0200_0E00)), 2.0);
        send(
            &mut p,
            "aa",
            PhaseMessage::State {
                states: vec![st("Ann@aa", 3)],
            },
            2.0,
        );
        send(
            &mut p,
            "aa",
            PhaseMessage::Gone {
                who: vec![a("Bea@aa")],
            },
            2.0,
        );
        let sent: Vec<&str> = (0..6)
            .map(|i| {
                let out = p.take(2.0 + f64::from(i) * 0.1001, all());
                assert_eq!(to(&out, "bb").len(), 1, "one at a time");
                to(&out, "bb")[0].kind()
            })
            .collect();
        assert_eq!(
            sent,
            vec![
                "phase.gone",
                "phase.look",
                "phase.details",
                "phase.held",
                "phase.state",
                "phase.look"
            ]
        );
    }

    /// `n` characters of `aa`, their names beginning with `with`.
    fn named(with: &str, n: usize) -> Vec<String> {
        let letter = |i: usize| char::from(b"abcdefghijklmnopqrstuvwxyz"[i % 26]);
        (0..n)
            .map(|i| format!("{with}{}{}@aa", letter(i / 26), letter(i)))
            .collect()
    }

    /// Spec: hub: phasing: when more waits for a world than its pace carries, the worlds it comes
    /// from take turns, and one that waits keeps its place as newer states of it come: a world with
    /// a crowd holds up no other's characters, and no character waits behind the rest for good.
    #[test]
    fn a_crowded_world_holds_up_no_other_and_every_character_has_its_turn() {
        let mut p = Phasing::new(PACE);
        for s in ["aa", "yy", "zz"] {
            send(&mut p, s, view(&[1, 2, 3, 4]), 0.0);
        }
        let blocks = [(1, "A"), (2, "B"), (3, "C"), (4, "D")];
        for (block, c) in blocks {
            arrive_all(&mut p, "aa", &named(c, 48), block, 0.0);
        }
        arrive(&mut p, "yy", "Zoe@yy", 1, 0.0);
        p.take(0.0, all());
        assert_eq!(p.handed("zz"), 4 * 48 + 1);
        one_at_a_time(&mut p, "zz", 10.0);
        let mut heard: Vec<BTreeSet<String>> = Vec::new();
        for i in 0..4 {
            let t = 10.0 + f64::from(i) * 0.1001;
            // Everyone moves again before each message, Zoe the last.
            for (block, c) in blocks {
                send(
                    &mut p,
                    "aa",
                    PhaseMessage::State {
                        states: named(c, 48).iter().map(|w| st(w, block)).collect(),
                    },
                    t,
                );
            }
            send(
                &mut p,
                "yy",
                PhaseMessage::State {
                    states: vec![st("Zoe@yy", 1)],
                },
                t,
            );
            heard.push(handed_to(&p.take(t, all()), "zz").1);
        }
        // Its states go a little farther apart than two of these messages.
        for (i, h) in heard.iter().enumerate().step_by(2) {
            assert!(h.contains("zoe@yy"), "message {i} leaves Zoe out");
        }
        assert!(heard[0].len() < 4 * 48, "more waits than a message holds");
        let all_heard: BTreeSet<String> = heard.iter().flatten().cloned().collect();
        assert_eq!(
            all_heard.len(),
            4 * 48 + 1,
            "every one of them by the fourth"
        );
    }

    /// Spec: hub: phasing: the worlds whose characters stand in one block share its places: a world
    /// with a crowd there gives up its latest comers' to those of a world with fewer, until neither
    /// has two more than the other, and a place that frees goes to the world with the fewest.
    #[test]
    fn the_worlds_in_a_full_block_share_its_places() {
        let mut p = Phasing::new(PACE);
        for s in ["aa", "yy", "zz"] {
            send(&mut p, s, view(&[1]), 0.0);
        }
        let big = named("A", 80);
        arrive_all(&mut p, "aa", &big, 1, 0.0);
        p.take(0.0, all());
        let handed_of = |p: &Phasing, world: &str| -> BTreeSet<String> {
            p.worlds["zz"]
                .out
                .handed
                .keys()
                .filter(|k| world_of(k) == world)
                .map(|k| k.to_string())
                .collect()
        };
        assert_eq!(handed_of(&p, "aa"), keys(&big[..MAX_PER_BLOCK]));
        // Zoe comes to the full block: the latest comer of the crowd makes room.
        arrive(&mut p, "yy", "Zoe@yy", 1, 1.0);
        let (looks, _, gone) = handed_to(&p.take(1.0, all()), "zz");
        assert_eq!(looks, keys_of(&["Zoe@yy"]));
        assert_eq!(gone, keys(&big[49..50]));
        // Forty more of that world come: half the places each.
        let others = crowd("yy", 40);
        arrive_all(&mut p, "yy", &others, 1, 2.0);
        p.take(2.0, all());
        assert_eq!(handed_of(&p, "aa"), keys(&big[..25]));
        assert_eq!(handed_of(&p, "yy").len(), 25);
        assert_eq!(p.handed("zz"), MAX_PER_BLOCK);
        // Zoe goes, and the place stays that world's.
        send(
            &mut p,
            "yy",
            PhaseMessage::Gone {
                who: vec![a("Zoe@yy")],
            },
            3.0,
        );
        p.take(3.0, all());
        assert_eq!(handed_of(&p, "aa").len(), 25);
        assert_eq!(handed_of(&p, "yy").len(), 25);
        // Its link goes: the crowd has the block to itself again.
        p.link_down("yy", 0.0);
        p.take(4.0, all());
        assert_eq!(handed_of(&p, "aa").len(), MAX_PER_BLOCK);
    }

    /// Spec: hub: phasing: a world that says it phases no more, its link still up, is as one that
    /// never did: its characters are gone for every other, it is handed and told nothing, and
    /// nothing it sends goes on; its next view begins afresh, no sooner than views may follow one
    /// another.
    #[test]
    fn a_world_that_phases_no_more_leaves_with_its_characters() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        arrive(&mut p, "bb", "Bob@bb", 3, 0.0);
        p.take(0.0, all());
        let off = PhaseMessage::View {
            blocks: Vec::new(),
            blocked: Vec::new(),
            off: true,
        };
        send(&mut p, "aa", off.clone(), 1.0);
        assert!(!p.phases("aa"));
        assert!(!p.figures().contains_key("aa"));
        let out = p.take(1.0, all());
        assert!(to(&out, "aa").is_empty(), "{:?}", to(&out, "aa"));
        assert_eq!(
            to(&out, "bb"),
            vec![
                &watched(&[], &[]),
                &PhaseMessage::Gone {
                    who: vec![a("Ann@aa")]
                }
            ]
        );
        arrive(&mut p, "aa", "Ann@aa", 3, 1.1);
        assert!(p.take(1.2, all()).is_empty());
        assert_eq!(p.characters("aa"), 0);
        // Back on within the second: once it is up, all of it afresh.
        send(&mut p, "aa", view(&[3]), 1.5);
        assert!(!p.phases("aa"));
        assert!(p.take(1.6, all()).is_empty());
        let out = p.take(2.0, all());
        assert!(p.phases("aa"));
        assert_eq!(to(&out, "aa")[0], &watched(&[3], &["bb"]));
        assert_eq!(
            handed_to(&out, "aa"),
            (keys_of(&["Bob@bb"]), keys_of(&["Bob@bb"]), BTreeSet::new())
        );
        // One that never phased, saying so, stays as it was.
        send(&mut p, "cc", off, 3.0);
        assert!(!p.phases("cc"));
    }

    /// Spec: hub: phasing: a block stays watched for half a minute after the last other world
    /// viewing it leaves it, so that one who walks back and forth over its edge has no look sent
    /// again; a world that sees nobody any more watches nothing at once.
    #[test]
    fn a_block_stays_watched_a_while_after_its_last_viewer_leaves() {
        let mut p = two(&[3, 4], &[3, 4]);
        p.take(0.0, all());
        send(&mut p, "bb", view(&[4]), 10.0);
        assert!(to(&p.take(10.5, all()), "aa").is_empty(), "watched still");
        // Back within the time, and away again.
        send(&mut p, "bb", view(&[3, 4]), 20.0);
        assert!(to(&p.take(20.5, all()), "aa").is_empty());
        send(&mut p, "bb", view(&[4]), 25.0);
        assert!(to(&p.take(25.5, all()), "aa").is_empty());
        assert!(to(&p.take(54.0, all()), "aa").is_empty());
        assert_eq!(
            to(&p.take(56.0, all()), "aa"),
            vec![&watched(&[4], &["bb"])]
        );
        assert!(p.take(100.0, all()).is_empty(), "said once");
        send(&mut p, "bb", view(&[]), 110.0);
        p.take(110.5, all());
        p.link_down("bb", 0.0);
        assert_eq!(to(&p.take(112.0, all()), "aa"), vec![&watched(&[], &[])]);
    }

    /// Spec: hub: phasing: a world sent nothing of a character for a while, its own world silent,
    /// is sent its look again before its next state, with what it shares and holds: it may have
    /// forgotten the character. While states keep coming the look goes once.
    #[test]
    fn a_character_silent_for_a_while_is_handed_its_look_again() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        send(&mut p, "aa", held_msg(holding("Ann@aa", 0x0200_0002)), 0.0);
        p.take(0.0, all());
        let state = PhaseMessage::State {
            states: vec![st("Ann@aa", 3)],
        };
        for t in [10.0, 20.0, 30.0, 40.0] {
            send(&mut p, "aa", state.clone(), t);
            assert_eq!(kinds(&p.take(t, all()), "bb"), ["phase.state"], "{t}");
        }
        let t = 40.0 + LOOK_AFTER_SILENCE_SECS;
        send(&mut p, "aa", state.clone(), t);
        assert_eq!(
            kinds(&p.take(t, all()), "bb"),
            ["phase.look", "phase.held", "phase.state"]
        );
        send(&mut p, "aa", state, t + 1.0);
        assert_eq!(kinds(&p.take(t + 1.0, all()), "bb"), ["phase.state"]);
    }

    /// Spec: hub: phasing: a character that goes and comes back (a recall within the block, say) is
    /// said to be gone and then handed anew, look first, however long its going waits: a world never
    /// takes the one place for a move to the other.
    #[test]
    fn a_going_goes_before_a_character_that_came_back() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        send(&mut p, "aa", held_msg(holding("Ann@aa", 0x0200_0002)), 0.0);
        p.take(0.0, all());
        one_at_a_time(&mut p, "bb", 5.0);
        // It is the looks' turn: hers waits for her going all the same.
        p.worlds.get_mut("bb").expect("a world").out.turn = 1;
        let gone = PhaseMessage::Gone {
            who: vec![a("Ann@aa")],
        };
        let full = bb_full();
        for t in [5.0, 5.1] {
            send(&mut p, "aa", gone.clone(), t);
            arrive(&mut p, "aa", "Ann@aa", 3, t);
            assert!(to(&p.take(t, full), "bb").is_empty());
        }
        let mut went = Vec::new();
        for i in 0..5 {
            let out = p.take(6.0 + f64::from(i) * 0.1001, all());
            went.extend(kinds(&out, "bb").into_iter().map(str::to_owned));
        }
        assert_eq!(went, ["phase.gone", "phase.look", "phase.state"]);
    }

    /// Spec: hub: phasing: while the registry cannot be read, each world's phase group is what it
    /// was last, and a world of which nothing is known yet sees nobody until it can be.
    #[test]
    fn a_phase_group_that_cannot_be_read_stays_what_it_was() {
        let mut p = Phasing::new(PACE);
        p.set_group("aa", group("east"));
        p.set_group("dd", Group::Unread);
        p.set_group("ee", Group::Unread);
        for s in ["aa", "bb", "dd", "ee"] {
            send(&mut p, s, view(&[3]), 0.0);
        }
        let sees = |p: &Phasing| -> Vec<usize> { p.figures().values().map(|f| f.worlds).collect() };
        assert_eq!(sees(&p), [0, 0, 0, 0]);
        p.regroup(&|_| Group::Unread);
        assert_eq!(sees(&p), [0, 0, 0, 0], "apart still");
        p.regroup(&|_| Group::None);
        assert_eq!(sees(&p), [3, 3, 3, 3]);
        p.regroup(&|_| Group::Unread);
        assert_eq!(sees(&p), [3, 3, 3, 3], "together still");
    }

    /// Spec: hub: phasing: a world's looks, details and held items have a pace of their own, apart
    /// from its states': a world that comes up sends two hundred messages of them at once and loses
    /// none, however many of its states are over theirs.
    #[test]
    fn a_world_that_comes_up_loses_no_look() {
        let mut p = two(&[1, 2, 3, 4], &[1, 2, 3, 4]);
        for _ in 0..100 {
            send(
                &mut p,
                "aa",
                PhaseMessage::State {
                    states: vec![st("Zed@aa", 3)],
                },
                0.0,
            );
        }
        for (i, w) in named("A", 200).iter().enumerate() {
            send(&mut p, "aa", look_msg(w, 1), 0.0);
            assert_eq!(p.characters("aa"), i + 2, "{w}");
        }
        assert_eq!(p.figures()["aa"].dropped, 60, "states alone");
    }

    /// Spec: hub: phasing: what goes to a world goes only as its link has room, message by message,
    /// so that a slow link's other messages never wait behind more of phasing than that.
    #[test]
    fn a_link_takes_no_more_of_phasing_than_it_has_room_for() {
        let mut p = two(&[1, 2, 3, 4], &[1, 2, 3, 4]);
        for (block, c) in [(1, "A"), (2, "B"), (3, "C"), (4, "D")] {
            arrive_all(&mut p, "aa", &named(c, 48), block, 0.0);
        }
        let of = |out: &[(String, PhaseMessage)]| -> usize {
            to(out, "bb").iter().map(|m| m.to_json().len()).sum()
        };
        let roomy = |bytes: usize| move |s: &str| if s == "bb" { bytes } else { usize::MAX };
        let first = p.take(0.0, &roomy(1));
        let looks = to(&first, "bb")
            .iter()
            .filter(|m| m.kind() == "phase.look")
            .count();
        assert_eq!(looks, 1, "one message, begun while there was room");
        let sent = p.figures()["bb"].sent_bytes;
        assert!(sent >= of(&first) as u64 - 100, "{sent}");
        let more = p.take(0.1, &roomy(20_000));
        assert!(of(&more) <= 20_000 + 16 * 1024, "{}", of(&more));
        p.take(0.2, &roomy(1_000_000));
        assert_eq!(handed_to(&p.take(1.0, all()), "bb").0.len(), 0, "all sent");
        assert_eq!(p.handed("bb"), 4 * 48);
    }

    /// Spec: hub: phasing: the hub's operator lowers the pace of every world's messages while it
    /// runs, and it holds at once for what goes to them; what a world sends keeps the pace its link
    /// was told, so that nothing it says is lost, until its next link.
    #[test]
    fn a_lower_pace_holds_at_once_for_what_goes_and_from_its_next_link_for_what_a_world_sends() {
        let mut p = Phasing::new(PACE);
        for s in ["aa", "bb"] {
            p.welcomed(s);
            send(&mut p, s, view(&[3]), 0.0);
        }
        let crowd = named("A", 48);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        arrive_all(&mut p, "aa", &crowd, 3, 0.0);
        p.take(0.0, all());
        let slow = pace_of(1.0);
        assert!((slow.burst - 4.0).abs() < 1e-9 && (slow.per_sec - 1.0).abs() < 1e-9);
        assert_eq!(pace_of(PACE.per_sec), PACE);
        p.set(
            Set {
                on: true,
                pace: slow,
            },
            1.0,
        );
        let fifty = |p: &mut Phasing, t: f64| {
            for _ in 0..50 {
                let states = vec![st("Ann@aa", 3)];
                send(p, "aa", PhaseMessage::State { states }, t);
            }
        };
        fifty(&mut p, 1.0);
        assert_eq!(p.figures()["aa"].dropped, 10, "it was told forty at once");
        // What goes to bb: something new of another character every tenth of a second, for ten.
        let mut went = 0;
        for i in 0..100u32 {
            let t = 1.0 + f64::from(i) * 0.1;
            let level = details(&crowd[i as usize % crowd.len()], 1 + i);
            let details = vec![level];
            send(&mut p, "aa", PhaseMessage::Details { details }, t);
            went += to(&p.take(t, all()), "bb").len();
        }
        assert!((12..=14).contains(&went), "four, then one a second: {went}");
        // Its next link is told the lower pace.
        p.link_down("aa", 0.0);
        p.welcomed("aa");
        send(&mut p, "aa", view(&[3]), 20.0);
        fifty(&mut p, 20.0);
        assert_eq!(p.figures()["aa"].dropped, 46);
    }

    /// Spec: hub: phasing: states of one character go to a world no closer together than about a
    /// seventh of a second, however fast its world sends them: the later waits, takes in what comes
    /// meanwhile, and goes with all that they began.
    #[test]
    fn states_of_one_character_go_a_little_apart_and_lose_nothing() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        p.take(0.0, all());
        let (mut went, mut began, mut last) = (Vec::new(), Vec::new(), 0.0);
        for i in 0..=30u32 {
            let t = 1.0 + f64::from(i) * 0.05;
            // Twenty states within a second, each beginning an effect of its own.
            if i < 20 {
                let states = vec![PhaseState {
                    x: f64::from(i),
                    effects: vec![Effect {
                        script: i + 1,
                        intensity: None,
                    }],
                    ..st("Ann@aa", 3)
                }];
                send(&mut p, "aa", PhaseMessage::State { states }, t);
            }
            for m in to(&p.take(t, all()), "bb") {
                if let PhaseMessage::State { states } = m {
                    went.push(t);
                    began.extend(states[0].effects.iter().map(|e| e.script));
                    last = states[0].x;
                }
            }
        }
        let apart = went.windows(2).map(|w| w[1] - w[0]);
        assert!(
            apart.clone().all(|d| d > STATES_APART_SECS - 1e-6),
            "{went:?}"
        );
        assert!((6..=8).contains(&went.len()), "{went:?}");
        assert_eq!(began, (1..=20).collect::<Vec<u32>>(), "in their order");
        assert!((last - 19.0).abs() < 1e-9, "the latest place: {last}");
        assert!(!p.waits(), "nothing is left");
    }

    /// Spec: hub: phasing: a world is handed at most two thousand characters in all, and the worlds
    /// they are of share them as they share a block's places: one that comes when there is no more
    /// room takes the place of the latest handed of the world with the most, and those who wait
    /// come back as the others go.
    #[test]
    fn the_worlds_share_all_that_one_world_is_handed() {
        assert_eq!(MAX_HANDED, 2_000);
        let mut p = Phasing::new(PACE);
        let blocks: Vec<u16> = (1..=60).collect();
        for s in ["aa", "yy", "zz"] {
            send(&mut p, s, view(&blocks), 0.0);
        }
        let of = |p: &Phasing, world: &str| -> usize {
            let handed = p.worlds["zz"].out.handed.keys();
            handed.filter(|k| world_of(k) == world).count()
        };
        // Fifty to a block, over forty blocks: as many as the hub keeps for one world.
        let letter = |i: u16| char::from(b"abcdefghijklmnopqrstuvwxyz"[usize::from(i % 26)]);
        for block in 1..=40u16 {
            let there = named(&format!("A{}{}", letter(block / 26), letter(block)), 50);
            arrive_all(&mut p, "aa", &there, block, 0.0);
        }
        assert_eq!(p.characters("aa"), MAX_CHARACTERS);
        assert_eq!((of(&p, "aa"), p.handed("zz")), (2_000, 2_000));
        // What zz shows after what it is sent from `from` on, for three seconds.
        let mut shown = BTreeSet::new();
        let mut sent = |p: &mut Phasing, from: f64| -> BTreeSet<String> {
            for i in 0..30u32 {
                let (looks, _, gone) = handed_to(&p.take(from + f64::from(i) * 0.1, all()), "zz");
                shown.retain(|k| !gone.contains(k));
                shown.extend(looks);
            }
            shown.clone()
        };
        let handed = |p: &Phasing| -> BTreeSet<String> {
            let handed = p.worlds["zz"].out.handed.keys();
            handed.map(|k| k.to_string()).collect()
        };
        assert_eq!(sent(&mut p, 0.0), handed(&p));
        // Ten of another world come to a block of their own: every one is handed.
        let few = crowd("yy", 10);
        arrive_all(&mut p, "yy", &few, 50, 5.0);
        assert_eq!((of(&p, "aa"), of(&p, "yy")), (1_990, 10));
        assert_eq!(p.figures()["zz"].waiting, 10);
        let now = sent(&mut p, 5.0);
        assert_eq!(now, handed(&p));
        assert!(now.is_superset(&keys(&few)));
        // They go, and those who waited have their places again within a second.
        let who = few.iter().map(|w| a(w)).collect();
        send(&mut p, "yy", PhaseMessage::Gone { who }, 9.0);
        assert_eq!(p.handed("zz"), 1_990);
        assert_eq!(sent(&mut p, 9.0), handed(&p));
        assert_eq!((of(&p, "aa"), p.figures()["zz"].waiting), (2_000, 0));
    }

    /// Spec: hub: phasing: what one character's states begin is held to a pace of its own: what a
    /// fight begins all goes, and past the pace the actions, effects and sounds are left out while
    /// where the character stands still goes.
    #[test]
    fn a_flood_of_effects_is_left_out_and_the_place_still_goes() {
        let begins = |n: u32| PhaseMessage::State {
            states: vec![PhaseState {
                actions: vec![],
                effects: (1..=n)
                    .map(|script| Effect {
                        script,
                        intensity: None,
                    })
                    .collect(),
                ..st("Ann@aa", 3)
            }],
        };
        // `per_sec` states a second for ten seconds, each beginning `n` effects.
        let played = |per_sec: u32, n: u32| {
            let mut p = two(&[3], &[3]);
            arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
            p.take(0.0, all());
            let (mut effects, mut states) = (0, 0);
            for i in 0..per_sec * 10 {
                let t = 1.0 + f64::from(i) / f64::from(per_sec);
                send(&mut p, "aa", begins(n), t);
                for m in to(&p.take(t, all()), "bb") {
                    if let PhaseMessage::State { states: s } = m {
                        states += s.len();
                        effects += s.iter().map(|s| s.effects.len()).sum::<usize>();
                    }
                }
            }
            (effects, states)
        };
        assert_eq!(played(4, 2), (80, 40), "eight a second, all of them");
        let (effects, states) = played(5, 8);
        assert_eq!(states, 50, "every state goes");
        assert!(
            (100..=131).contains(&effects),
            "of four hundred, the burst and ten a second: {effects}"
        );
    }

    /// Spec: hub: phasing: turned off for the hub, no world sees another: each is told the
    /// characters it was handed are gone and that it watches nothing, and whatever still comes goes
    /// nowhere; turned on again, each is handed what stands in its view.
    #[test]
    fn phasing_off_for_the_hub_takes_every_character_away_and_on_brings_them_back() {
        let mut p = two(&[3], &[3]);
        arrive(&mut p, "aa", "Ann@aa", 3, 0.0);
        arrive(&mut p, "bb", "Bob@bb", 3, 0.0);
        p.take(0.0, all());
        assert_eq!((p.handed("aa"), p.handed("bb")), (1, 1));
        p.set_on(false);
        let out = p.take(1.0, all());
        for (s, who) in [("aa", "Bob@bb"), ("bb", "Ann@aa")] {
            assert_eq!(
                to(&out, s),
                vec![
                    &watched(&[], &[]),
                    &PhaseMessage::Gone { who: vec![a(who)] }
                ],
                "{s}"
            );
        }
        arrive(&mut p, "aa", "Cara@aa", 3, 1.5);
        send(&mut p, "aa", say("Ann@aa", "hello"), 1.5);
        assert!(p.take(1.5, all()).is_empty());
        p.set_on(true);
        let out = p.take(3.0, all());
        assert_eq!(handed_to(&out, "bb").0, keys_of(&["Ann@aa", "Cara@aa"]));
        assert_eq!(handed_to(&out, "aa").0, keys_of(&["Bob@bb"]));
        for (s, other) in [("aa", "bb"), ("bb", "aa")] {
            assert_eq!(to(&out, s)[0], &watched(&[3], &[other]));
        }
    }

    /// Spec: hub: phasing: what phasing carries for each world is counted for the hub's operator:
    /// the worlds it sees, its blocks, its characters and those handed to it or waiting, and the
    /// messages dropped over its pace; never who, or where.
    #[test]
    fn what_phasing_carries_for_each_world_is_counted() {
        let mut p = two(&[1, 2, 3], &[3]);
        for i in 0..=MAX_PER_BLOCK {
            arrive(
                &mut p,
                "aa",
                &named("A", MAX_PER_BLOCK + 1)[i],
                3,
                f64::from(u32::try_from(i).unwrap()),
            );
        }
        let t = 60.0;
        p.take(t, all());
        // aa has been silent for longer than the hub remembers a character for but the last thirty.
        let figures = p.figures();
        assert_eq!(figures["aa"].worlds, 1);
        assert_eq!((figures["aa"].blocks, figures["aa"].watched), (3, 1));
        assert_eq!(figures["aa"].characters, figures["bb"].handed);
        assert_eq!(figures["bb"].characters, 0);
        arrive_all(&mut p, "aa", &named("B", MAX_PER_BLOCK + 10), 3, t);
        p.take(t, all());
        let bb = p.figures()["bb"];
        assert_eq!(bb.handed, MAX_PER_BLOCK);
        assert_eq!(bb.handed + bb.waiting, p.characters("aa"));
        assert_eq!(p.figures()["aa"].dropped, 0);
        for _ in 0..100 {
            send(
                &mut p,
                "aa",
                PhaseMessage::State {
                    states: vec![st("Aaa@aa", 3)],
                },
                t,
            );
        }
        // The arrivals' states took one message of the burst of forty.
        assert_eq!(p.figures()["aa"].dropped, 61);
        let shown = serde_json::to_string(&p.figures()).unwrap();
        assert!(!shown.contains("aaa@aa"), "{shown}");
    }
}
