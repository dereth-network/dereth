//! What this world has to tell of its characters, waiting for the link: of each kind the latest of
//! each character alone, the one that has waited longest first, and as many to a frame as it holds.
//! While the link is behind it all waits here, so that the link carries the latest once it catches
//! up, and nothing else waits behind it.

use std::collections::{BTreeMap, HashMap, VecDeque};

use dereth_network_protocol::limits::{Bucket, Rate};
use dereth_network_protocol::phase::{
    age_of, Details, Filling, Held, Look, PhaseMessage, PhaseState as State, Speech,
    SAYS_PER_WORLD, SAY_WAITS_SECS,
};
use dereth_network_protocol::Address;
use serde::Serialize;

/// How many frames of looks, details and held items go at once: under what the hub takes at once,
/// so that a world told of anew has every character's to it in one go.
const LOOKS_AT_ONCE: f64 = 180.0;

/// The most local lines that wait for the link; one more drops the oldest.
const MOST_SAYS_WAITING: usize = 50;

/// Nine tenths of a pace, so that this world's clock and the hub's never disagree at the edge.
fn under(rate: Rate) -> Rate {
    Rate {
        burst: (rate.burst * 0.9).max(1.0),
        per_sec: rate.per_sec * 0.9,
    }
}

/// What waits of one kind: the latest of each character, in the order they came to wait.
#[derive(Debug)]
struct Line<T> {
    turns: BTreeMap<u64, (u32, T)>,
    turn_of: HashMap<u32, u64>,
    next: u64,
}

impl<T> Default for Line<T> {
    fn default() -> Self {
        Self {
            turns: BTreeMap::new(),
            turn_of: HashMap::new(),
            next: 0,
        }
    }
}

impl<T> Line<T> {
    /// `item` waits for `character`, in the turn of the one that waited.
    fn put(&mut self, character: u32, item: T) {
        let turn = *self.turn_of.entry(character).or_insert_with(|| {
            self.next += 1;
            self.next
        });
        self.turns.insert(turn, (character, item));
    }

    fn get(&self, character: u32) -> Option<&T> {
        let turn = self.turn_of.get(&character)?;
        self.turns.get(turn).map(|(_, item)| item)
    }

    fn remove(&mut self, character: u32) {
        if let Some(turn) = self.turn_of.remove(&character) {
            self.turns.remove(&turn);
        }
    }

    fn has(&self, character: u32) -> bool {
        self.turn_of.contains_key(&character)
    }

    /// Frames of what waits, as many as `pace` lets go at `t` and `out` has room for: of the
    /// characters `ready` picks, each item as `write` has it on the link.
    fn frames<E: Serialize>(
        &mut self,
        pace: &mut Bucket,
        t: f64,
        ready: impl Fn(u32) -> bool,
        write: impl Fn(&T) -> E,
        make: impl Fn(Vec<E>) -> PhaseMessage,
        out: &mut Out<'_>,
    ) {
        while !self.turns.is_empty() && out.room > 0 && pace.has(t) {
            let mut filling = Filling::default();
            let mut entries = Vec::new();
            let mut gone = Vec::new();
            for (character, item) in self.turns.values().filter(|(c, _)| ready(*c)) {
                let entry = write(item);
                if !filling.add(&entry) {
                    break;
                }
                entries.push(entry);
                gone.push(*character);
            }
            if entries.is_empty() {
                return;
            }
            for c in gone {
                self.remove(c);
            }
            pace.take(t);
            out.push(&make(entries));
        }
    }
}

/// The frames that go, and how many bytes more the link takes: a frame goes while it takes any.
struct Out<'a> {
    frames: &'a mut Vec<String>,
    room: usize,
}

impl Out<'_> {
    fn push(&mut self, m: &PhaseMessage) {
        let frame = m.to_json();
        self.room = self.room.saturating_sub(frame.len());
        self.frames.push(frame);
    }
}

/// Everything that waits for the link.
#[derive(Debug, Default)]
pub(super) struct Outbox {
    /// Each with when it was said.
    says: VecDeque<(f64, PhaseMessage)>,
    gone: BTreeMap<String, Address>,
    looks: Line<Look>,
    details: Line<Details>,
    held: Line<Held>,
    /// Each with when its place was given: its age counts the time it waits.
    states: Line<(State, f64)>,
    says_pace: Option<Bucket>,
    looks_pace: Option<Bucket>,
    states_pace: Option<Bucket>,
}

impl Outbox {
    /// A character's look, unless it is out of its bounds, which the hub would leave out.
    pub fn look(&mut self, character: u32, look: Look) {
        match look.check() {
            Ok(()) => self.looks.put(character, look),
            Err(e) => log::debug!("Dereth Network: a character is not shown elsewhere: {e}"),
        }
    }

    pub fn details(&mut self, character: u32, details: Details) {
        if details.check().is_ok() {
            self.details.put(character, details);
        }
    }

    pub fn held(&mut self, character: u32, held: Held) {
        if held.check().is_ok() {
            self.held.put(character, held);
        }
    }

    /// A character's state, its place given at `given`; one still waiting is replaced, the new one
    /// taking in what it began.
    pub fn state(&mut self, character: u32, state: State, given: f64) {
        let mut state = state.rounded();
        if state.check().is_err() {
            return;
        }
        if let Some((waiting, _)) = self.states.get(character) {
            state.take_in(waiting.clone());
        }
        self.states.put(character, (state, given));
    }

    /// A character is not to be seen elsewhere any more: nothing that waits of it goes.
    pub fn goes(&mut self, character: u32, who: Address) {
        self.looks.remove(character);
        self.details.remove(character);
        self.held.remove(character);
        self.states.remove(character);
        self.gone.insert(who.key(), who);
    }

    /// A line a character said at `t`.
    pub fn says(&mut self, t: f64, who: Address, how: Speech, text: String) {
        self.says
            .push_back((t, PhaseMessage::Say { who, how, text }));
        while self.says.len() > MOST_SAYS_WAITING {
            self.says.pop_front();
        }
    }

    /// The frames to send at `t`, at `rate` as the hub gave it, while the link takes `room` bytes
    /// more: the lines as fast as their own pace lets them, the characters gone, then the looks,
    /// details and held items at a pace of their own, and the states at theirs; nothing of a
    /// character before its look. A line that has waited too long goes nowhere.
    pub fn take(&mut self, t: f64, rate: Rate, room: usize, frames: &mut Vec<String>) {
        let out = &mut Out { frames, room };
        self.says.retain(|(said, _)| t - said <= SAY_WAITS_SECS);
        let says = self
            .says_pace
            .get_or_insert_with(|| Bucket::new(under(SAYS_PER_WORLD), t));
        while !self.says.is_empty() && out.room > 0 && says.take(t) {
            if let Some((_, line)) = self.says.pop_front() {
                out.push(&line);
            }
        }
        // The goings, a frame at a time while there is room; the rest wait where they are.
        let gone = std::mem::take(&mut self.gone).into_values().collect();
        for m in PhaseMessage::gone(gone) {
            match m {
                PhaseMessage::Gone { who } if out.room == 0 => {
                    self.gone.extend(who.into_iter().map(|a| (a.key(), a)));
                }
                m => out.push(&m),
            }
        }
        let states = under(rate);
        let looks = Rate {
            burst: LOOKS_AT_ONCE,
            ..states
        };
        let pace = self.looks_pace.get_or_insert_with(|| Bucket::new(looks, t));
        self.looks.frames(
            pace,
            t,
            |_| true,
            Clone::clone,
            |looks| PhaseMessage::Look { looks },
            out,
        );
        let looks = &self.looks;
        let told = |c: u32| !looks.has(c);
        self.held.frames(
            pace,
            t,
            told,
            Clone::clone,
            |held| PhaseMessage::Held { held },
            out,
        );
        self.details.frames(
            pace,
            t,
            told,
            Clone::clone,
            |details| PhaseMessage::Details { details },
            out,
        );
        let pace = self
            .states_pace
            .get_or_insert_with(|| Bucket::new(states, t));
        self.states.frames(
            pace,
            t,
            told,
            // As old as its place is now.
            |(s, given)| State {
                age: age_of(t - given),
                ..s.clone()
            },
            |states| PhaseMessage::State { states },
            out,
        );
    }
}

#[cfg(test)]
mod tests {
    use dereth_network_protocol::phase::{Action, HeldItem, Motion};

    use super::*;

    const RATE: Rate = Rate {
        burst: 40.0,
        per_sec: 10.0,
    };

    /// The character `n`, the later in the alphabet the lower its number.
    fn who(n: u32) -> Address {
        let c = |n: u32| char::from(b'z' - u8::try_from(n % 26).expect("a letter"));
        let name: String = [n / 676, n / 26, n].map(c).iter().collect();
        Address::new(&name, "frost").expect("an address")
    }

    fn state(n: u32, x: f64) -> State {
        State {
            who: who(n),
            cell: 0xA9B4_0019,
            x,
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

    fn look(n: u32) -> Look {
        Look {
            who: who(n),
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

    fn details(n: u32, level: u32) -> Details {
        Details {
            who: who(n),
            level: Some(level),
            heritage: None,
            gender: None,
            title: None,
            face: None,
        }
    }

    fn take(o: &mut Outbox, t: f64) -> Vec<PhaseMessage> {
        take_within(o, t, usize::MAX)
    }

    /// What goes at `t` while the link takes `room` bytes more.
    fn take_within(o: &mut Outbox, t: f64, room: usize) -> Vec<PhaseMessage> {
        let mut out = Vec::new();
        o.take(t, RATE, room, &mut out);
        out.iter()
            .map(|f| PhaseMessage::from_json(f).expect("a frame"))
            .collect()
    }

    fn states(frames: &[PhaseMessage]) -> Vec<State> {
        let states = frames.iter().filter_map(|f| match f {
            PhaseMessage::State { states } => Some(states.clone()),
            _ => None,
        });
        states.flatten().collect()
    }

    /// Divergence: V-phasing
    ///
    /// Over the pace what has waited longest goes first, whatever its character is called, each
    /// character's latest state alone, in the turn of the one it replaces: nobody's is kept waiting
    /// by others', and every one goes.
    #[test]
    fn what_has_waited_longest_goes_first_and_every_ones_goes() {
        let mut o = Outbox::default();
        // The pace is spent.
        for i in 0..200 {
            o.state(1, state(1, f64::from(i)), 0.0);
            take(&mut o, 0.0);
        }
        for n in 1..=600 {
            o.state(n, state(n, 10.0), 0.0);
        }
        for n in 1..=300 {
            o.state(n, state(n, 20.0), 0.1);
        }
        assert!(take(&mut o, 0.01).is_empty(), "nothing over the pace");
        let mut order = Vec::new();
        for pass in 1..=200 {
            for s in states(&take(&mut o, f64::from(pass) * 0.05)) {
                order.push(s);
            }
        }
        assert_eq!(order.len(), 600, "each once");
        for (n, s) in (1..).zip(&order) {
            assert_eq!(s.who.key(), who(n).key(), "in the order they came");
            let latest = if n <= 300 { 20.0 } else { 10.0 };
            assert!((s.x - latest).abs() < 1e-9, "{n}'s latest");
        }
    }

    /// Divergence: V-phasing
    ///
    /// What a character began while its states waited goes with the one that goes, with a place as
    /// old as it is by then.
    #[test]
    fn what_a_character_began_while_it_waited_goes_with_its_latest_state() {
        let mut o = Outbox::default();
        for (command, at) in [(0x1300_0087, 5.0), (0x1300_0080, 5.2)] {
            let mut s = state(1, at);
            s.actions = vec![Action {
                command,
                speed: None,
            }];
            o.state(1, s, at);
        }
        let went = states(&take(&mut o, 5.5));
        assert_eq!(went.len(), 1);
        let began: Vec<u32> = went[0].actions.iter().map(|a| a.command).collect();
        assert_eq!(began, [0x1300_0087, 0x1300_0080]);
        assert!((went[0].age - 0.3).abs() < 1e-6, "{}", went[0].age);
    }

    /// Divergence: V-phasing
    ///
    /// Nothing of a character goes before its look; one that is gone before anything of it went
    /// goes alone; and one that is back before its going went is said gone first, so that it is
    /// seen to come anew.
    #[test]
    fn a_characters_look_goes_first_and_nothing_goes_of_one_that_is_gone() {
        let mut o = Outbox::default();
        o.state(1, state(1, 1.0), 0.0);
        o.look(1, look(1));
        let went = take(&mut o, 0.0);
        assert!(
            matches!(
                went.as_slice(),
                [PhaseMessage::Look { .. }, PhaseMessage::State { .. }]
            ),
            "{went:?}"
        );
        o.look(2, look(2));
        o.state(2, state(2, 1.0), 0.0);
        o.held(
            2,
            Held {
                who: who(2),
                items: Vec::new(),
            },
        );
        o.details(2, details(2, 5));
        o.goes(2, who(2));
        let went = take(&mut o, 0.1);
        assert!(
            matches!(went.as_slice(), [PhaseMessage::Gone { who: w }] if w[0].same(&who(2))),
            "{went:?}"
        );
        o.goes(3, who(3));
        o.look(3, look(3));
        let went = take(&mut o, 0.2);
        assert!(
            matches!(
                went.as_slice(),
                [PhaseMessage::Gone { .. }, PhaseMessage::Look { .. }]
            ),
            "{went:?}"
        );
    }

    /// Divergence: V-phasing
    ///
    /// While a character's look waits for its pace, nothing else of it goes, no frame goes that
    /// holds nothing, and others' go; once its look goes, the rest follows it.
    #[test]
    fn what_waits_for_a_look_goes_once_it_went() {
        let slow = Rate {
            burst: 1.0,
            per_sec: 1.0,
        };
        let mut o = Outbox {
            looks_pace: Some(Bucket::new(slow, 0.0)),
            ..Outbox::default()
        };
        o.look(1, look(1));
        assert_eq!(take(&mut o, 0.0).len(), 1);
        o.look(2, look(2));
        o.state(2, state(2, 1.0), 0.1);
        assert!(take(&mut o, 0.1).is_empty(), "its look waits");
        o.state(1, state(1, 1.0), 0.2);
        let went = take(&mut o, 0.2);
        assert_eq!(went.len(), 1, "{went:?}");
        assert!(states(&went)[0].who.same(&who(1)));
        let went = take(&mut o, 1.3);
        assert!(
            matches!(
                went.as_slice(),
                [PhaseMessage::Look { .. }, PhaseMessage::State { .. }]
            ),
            "{went:?}"
        );
        assert!(take(&mut o, 9.0).is_empty(), "nothing waits");
    }

    /// Divergence: V-phasing
    ///
    /// While the link takes no more, everything waits, and the latest alone goes once it does, a
    /// frame at a time as it has room; a line that waited ten seconds goes nowhere.
    #[test]
    fn a_link_that_is_behind_is_given_nothing_and_then_the_latest() {
        let mut o = Outbox::default();
        o.look(1, look(1));
        o.says(0.0, who(1), Speech::Say, "too late".into());
        o.says(4.0, who(1), Speech::Say, "in time".into());
        for i in 1..=12u32 {
            let t = f64::from(i);
            o.state(1, state(1, t), t);
            o.goes(2, who(2));
            assert!(take_within(&mut o, t, 0).is_empty());
        }
        // Room for a byte lets one frame go.
        let kinds = |frames: &[PhaseMessage]| -> Vec<&str> {
            frames.iter().map(PhaseMessage::kind).collect()
        };
        let first = take_within(&mut o, 12.0, 1);
        assert!(
            matches!(first.as_slice(), [PhaseMessage::Say { text, .. }] if text == "in time"),
            "{first:?}"
        );
        assert_eq!(kinds(&take_within(&mut o, 12.0, 1)), ["phase.gone"]);
        let rest = take(&mut o, 12.0);
        assert_eq!(kinds(&rest), ["phase.look", "phase.state"]);
        let last = &states(&rest)[0];
        assert!((last.x - 12.0).abs() < 1e-9, "the latest alone: {last:?}");
    }

    /// Divergence: V-phasing
    ///
    /// Goings take the link's room as everything else does: a frame at a time while there is room,
    /// the rest waiting for the next, none lost.
    #[test]
    fn goings_go_a_frame_at_a_time_while_the_link_has_room() {
        let mut o = Outbox::default();
        for n in 0..1_000 {
            o.goes(n, who(n));
        }
        let gone = |frames: &[PhaseMessage]| -> usize {
            let each = frames.iter().map(|m| match m {
                PhaseMessage::Gone { who } => who.len(),
                _ => 0,
            });
            each.sum()
        };
        let first = take_within(&mut o, 1.0, 1);
        assert_eq!(first.len(), 1, "one frame");
        let rest = take(&mut o, 1.0);
        assert!(!rest.is_empty(), "the rest at the next");
        assert_eq!(gone(&first) + gone(&rest), 1_000, "none lost");
    }

    /// Divergence: V-phasing
    ///
    /// Of lines that wait for the link the latest fifty are kept, and go in the order they were
    /// said.
    #[test]
    fn the_latest_lines_wait_and_go_in_the_order_they_were_said() {
        let mut o = Outbox::default();
        for i in 0..120 {
            o.says(0.0, who(1), Speech::Say, i.to_string());
        }
        let mut said = Vec::new();
        for pass in 0..30 {
            for m in take(&mut o, f64::from(pass) * 0.3) {
                if let PhaseMessage::Say { text, .. } = m {
                    said.push(text);
                }
            }
        }
        let latest: Vec<String> = (70..120).map(|i| i.to_string()).collect();
        assert_eq!(said, latest);
    }

    /// Divergence: V-phasing
    ///
    /// An entry out of the protocol's bounds is left out here: the hub is never sent one, and the
    /// others of its frame go.
    #[test]
    fn an_entry_out_of_bounds_never_goes_and_keeps_no_other_back() {
        let mut o = Outbox::default();
        o.state(1, state(1, 20_000.0), 0.0);
        o.state(2, state(2, f64::NAN), 0.0);
        o.state(3, state(3, 1.0), 0.0);
        o.look(
            1,
            Look {
                setup: 0x0100_0001,
                ..look(1)
            },
        );
        o.details(1, details(1, 0));
        let item = HeldItem {
            location: 99,
            placement: 1,
            setup: 0x0200_0001,
            palette: None,
            subpalettes: Vec::new(),
            textures: Vec::new(),
            parts: Vec::new(),
            scale: None,
            translucency: None,
            name: "Sword".into(),
        };
        o.held(
            1,
            Held {
                who: who(1),
                items: vec![item],
            },
        );
        let went = take(&mut o, 0.0);
        assert_eq!(went.len(), 1, "{went:?}");
        assert!(states(&went)[0].who.same(&who(3)));
    }
}
