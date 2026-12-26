//! The mirror feed `snapshot`: the received messages that bring a client that has just entered the
//! world to the present, for a plugin that joins after it.
//!
//! The log takes every message the client receives in the world and keeps only those that still
//! say something about the present, in the order they came: each object's creations and its latest
//! message of each kind (where it is, how it moves, how it looks, each property), the latest of each
//! of the character's own, and, for the kinds that come as a whole and then as changes to it
//! (enchantments, the fellowship, friends, a trade, the contract tracker), the last whole one and
//! the changes after it. What has passed is not kept: speech, sounds and effects, answers to
//! requests, and an object's messages once it is gone. So it grows with what the client knows,
//! not with how long it has played.
//!
//! Every message type the client receives has its rule ([`rule`]). One the table does not know is
//! kept as the latest of its type, named once in the log and counted ([`Snapshot::unknown`]).

use std::collections::BTreeMap;

/// The ordered event header's magic, and its size.
const ORDERED: u32 = 0xF7B0;
const ORDERED_SIZE: usize = 12;

/// Where a slot's object or key is read in a message's body (after its type).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// Not part of the slot.
    No,
    /// The dword at this offset.
    Dword(usize),
    /// The body's last dword.
    LastDword,
}

/// A piece of state a message sets: its kind, and where its object and key are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub kind: &'static str,
    /// The object it is about; [`At::No`] for the character's own.
    pub object: At,
    pub key: At,
}

const fn slot(kind: &'static str, object: At, key: At) -> Slot {
    Slot { kind, object, key }
}

/// A family of messages that come as a whole and then as changes to it: the kinds of slot it keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Family(pub &'static [&'static str]);

const ENCHANTMENTS: Family = Family(&["enchantments", "enchantment"]);
const FELLOWSHIP: Family = Family(&["fellowship", "fellow"]);
const FRIENDS: Family = Family(&["friends"]);
const TITLES: Family = Family(&["titles"]);
const CONTRACTS: Family = Family(&["contracts", "contract"]);
const TRADE: Family = Family(&["trade"]);
const MINIGAME: Family = Family(&["minigame"]);
const STORM: Family = Family(&["storm"]);

/// What the log does with a received message of one type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Its effect has passed (speech, a sound, an effect, an answer to a request, a step of the
    /// login): not kept.
    Drop,
    /// It sets a whole piece of state: kept as the latest of its slot.
    Latest(Slot),
    /// It ends a piece of state: the slot's latest goes, and it is not kept.
    Clear(Slot),
    /// A step in an object's history whose order matters to what it holds (an item taken up,
    /// put down, worn, moved): kept, every one in order, until the object leaves.
    Every(&'static str),
    /// An object leaves it: everything kept about it goes, and the leaving is kept, as the
    /// description or a container's contents may still name it.
    Delete,
    /// The character's whole description: the character's own slots and its enchantments and
    /// spells go, and it is kept.
    Description,
    /// A change within a family: kept, in order, until the family starts again.
    Step(Family),
    /// The family starts again: everything kept of it goes, and this is kept.
    Restart(Family),
    /// The family ends: everything kept of it goes, and this is not kept.
    End(Family),
    /// A friends update: the whole list starts the family again, any other is a change.
    Friends,
    /// A fellow leaves: the fellowship ends for the character when it is the character, and
    /// otherwise the fellow's slot holds it.
    FellowLeaves,
    /// An object's public property update: one that says where an item is held (its container,
    /// its wielder, where it is wielded) is a step of its held history, kept every one; any other
    /// is kept as the latest of its slot.
    Holding(Slot, &'static [u32]),
}

/// The kinds of slot that are the character's own, which its whole description replaces.
const DESCRIBED: &[&str] = &[
    "own int",
    "own int64",
    "own bool",
    "own float",
    "own string",
    "own did",
    "own iid",
    "own position",
    "own skill",
    "own skill level",
    "own skill ac",
    "own attribute",
    "own attribute level",
    "own vital",
    "own vital level",
    "spell",
    "enchantments",
    "enchantment",
];

const fn own(kind: &'static str) -> Rule {
    Rule::Latest(slot(kind, At::No, At::Dword(1)))
}
/// A removal is kept as its slot's latest: the creation or the description it follows can carry
/// what it takes away.
const fn own_cleared(kind: &'static str) -> Rule {
    Rule::Latest(slot(kind, At::No, At::Dword(1)))
}
const fn public(kind: &'static str) -> Rule {
    Rule::Latest(slot(kind, At::Dword(1), At::Dword(5)))
}
const fn public_cleared(kind: &'static str) -> Rule {
    Rule::Latest(slot(kind, At::Dword(1), At::Dword(5)))
}
const fn of_object(kind: &'static str) -> Rule {
    Rule::Latest(slot(kind, At::Dword(0), At::No))
}
const fn whole(kind: &'static str) -> Rule {
    Rule::Latest(slot(kind, At::No, At::No))
}

/// The rule for received message type `op`; `None` for a type the table does not know.
#[must_use]
#[allow(clippy::too_many_lines, clippy::match_same_arms)] // one arm per message type, as the table reads
pub fn rule(op: u32) -> Option<Rule> {
    use Rule::{Delete, Description, Drop, End, FellowLeaves, Friends, Restart, Step};
    Some(match op {
        // ---- the login, the character screen and the data exchange: before the world ----
        0xF643 | 0xF651 | 0xF653 | 0xF655 | 0xF658 | 0xF659 | 0xF65A | 0xF7C1 | 0xF7DC | 0xF7DF
        | 0xF7E1 | 0xF7E2 | 0xF7E4 | 0xF7E5 | 0xF7E7 | 0xF7EA | 0xF7EB => Drop,
        // ---- the extension's own messages: the data exchange's (its overlay manifest, its
        // stream's offer and decline, its offer of answers, the world's places, a record's part),
        // all before the world or patching it, the world's lists, and a recipe answer, an answer
        // to a request ----
        0xF7EC | 0xF7ED | 0xF7EE | 0xF7EF | 0xF7F0 | 0xF7F2 | 0xF7F3 | 0xF7F4 | 0xF7F5 => Drop,
        0xF7F1 => Drop,
        // ---- the character ----
        0x0013 => Description,
        0xF746 => whole("player"),
        0xF630 => whole("visual description"),
        0x02CD => own("own int"),
        0x02CF => own("own int64"),
        0x02D1 => own("own bool"),
        0x02D3 => own("own float"),
        0x02D5 => own("own string"),
        0x02D7 => own("own did"),
        0x02D9 => own("own iid"),
        0x02DB => own("own position"),
        0x02DD => own("own skill"),
        0x02DF => own("own skill level"),
        0x02E1 => own("own skill ac"),
        0x02E3 => own("own attribute"),
        0x02E5 => own("own attribute level"),
        0x02E7 => own("own vital"),
        0x02E9 => own("own vital level"),
        0x01D1 => own_cleared("own int"),
        0x02B8 => own_cleared("own int64"),
        0x01D3 => own_cleared("own bool"),
        0x01D5 => own_cleared("own float"),
        0x01D7 => own_cleared("own string"),
        0x01D9 => own_cleared("own did"),
        0x01DB => own_cleared("own iid"),
        0x01DD => own_cleared("own position"),
        0x02C1 => Rule::Latest(slot("spell", At::No, At::Dword(0))),
        0x01A8 => Rule::Latest(slot("spell", At::No, At::Dword(0))),
        // ---- objects ----
        // A creation is merged into what the client holds of the object already (one created
        // again keeps the fields only its first creation set), so every one is kept, as is a
        // message about it that came before it.
        0xF745 => Rule::Every("created"),
        0xF747 => Delete,
        0xF7DB => of_object("described"),
        // Where an object is: placed in the world, taken out of it, and held by another (a parent
        // event names the holder first, then the object). Each does its own part (an object taken
        // up and then wielded is out of the world and held), so each keeps its own latest.
        0xF748 => of_object("position"),
        0xF74A => of_object("pickup"),
        0xF749 => Rule::Latest(slot("parent", At::Dword(4), At::No)),
        0xF619 => of_object("position and motion"),
        0xF74C => of_object("motion"),
        0xF74E => of_object("vector"),
        0xF74B => of_object("state"),
        0xF625 => of_object("appearance"),
        // The item's wielded location (10) moves it between the client's lists.
        0x02CE => Rule::Holding(slot("int", At::Dword(1), At::Dword(5)), &[10]),
        0x02D0 => public("int64"),
        0x02D2 => public("bool"),
        0x02D4 => public("float"),
        0x02D6 => public("string"),
        0x02D8 => public("did"),
        // Its container (2) and wielder (3) move it between the client's lists.
        0x02DA => Rule::Holding(slot("iid", At::Dword(1), At::Dword(5)), &[2, 3]),
        0x02DC => public("position"),
        0x02DE => public("skill"),
        0x02E0 => public("skill level"),
        0x02E2 => public("skill ac"),
        0x02E4 => public("attribute"),
        0x02E6 => public("attribute level"),
        0x02E8 => public("vital"),
        0x02EA => public("vital level"),
        0x01D2 => public_cleared("int"),
        0x02B9 => public_cleared("int64"),
        0x01D4 => public_cleared("bool"),
        0x01D6 => public_cleared("float"),
        0x01D8 => public_cleared("string"),
        0x01DA => public_cleared("did"),
        0x01DC => public_cleared("iid"),
        0x01DE => public_cleared("position"),
        // Where an item is held: in a container, worn, taken away, moved. Each insertion shifts
        // what else the container holds, so every step is kept.
        0x0022 | 0x0023 | 0x0024 | 0x019A => Rule::Every("held"),
        0x0197 => Rule::Latest(slot("stack", At::Dword(1), At::No)),
        0x0196 => Rule::Latest(slot("contents", At::No, At::Dword(0))),
        0x0052 => Rule::Clear(slot("contents", At::No, At::Dword(0))),
        // ---- enchantments ----
        0x02C2 => Rule::Latest(slot("enchantment", At::No, At::Dword(0))),
        0x02C3 => Rule::Latest(slot("enchantment", At::No, At::Dword(0))),
        0x02C4 | 0x02C5 | 0x02C7 | 0x02C8 | 0x0312 => Step(ENCHANTMENTS),
        0x02C6 => Restart(ENCHANTMENTS),
        // ---- social ----
        0x02BE => Restart(FELLOWSHIP),
        0x02C0 => Rule::Latest(slot("fellow", At::No, At::Dword(0))),
        0x00A3 | 0x00A4 => FellowLeaves,
        0x02BF => End(FELLOWSHIP),
        0x01C9 | 0x01CA => Drop,
        0x0020 => whole("allegiance"),
        // `0x01C8`, the allegiance update's end, is in no table of the client's: it handles none.
        0x0003 | 0x01C8 | 0x027A | 0x027C => Drop,
        0x0021 => Friends,
        0x0029 => Restart(TITLES),
        0x002B => Step(TITLES),
        0x0314 => Restart(CONTRACTS),
        0x0315 => Rule::Latest(slot("contract", At::No, At::Dword(4))),
        0x01F4 => whole("squelches"),
        0x0295 => whole("chat rooms"),
        // ---- trade ----
        0x01FD => Restart(TRADE),
        0x01FE | 0x0200 | 0x0201 | 0x0202 | 0x0203 | 0x0205 | 0x0207 | 0x0208 => Step(TRADE),
        0x01FF => End(TRADE),
        // ---- the house ----
        0x0225 => whole("house"),
        0x0226 => whole("house status"),
        0x0227 => whole("rent time"),
        0x0228 => whole("rent payment"),
        0x0248 => whole("house restrictions"),
        0x0257 => whole("house access"),
        0x021D | 0x0259 | 0x0271 => Drop,
        // ---- the mini-game ----
        0x0281 => Restart(MINIGAME),
        0x0282..=0x0285 => Step(MINIGAME),
        0x028C => End(MINIGAME),
        // ---- the world around ----
        0x02C9..=0x02CB => Restart(STORM),
        0x02CC => End(STORM),
        0xEA60 => whole("environs"),
        // ---- passed: speech, sounds, effects, notices, answers to requests ----
        0x0004 | 0x0147 | 0x0148 | 0x0149 | 0x01E0 | 0x01E2 | 0x02BB | 0x02BC | 0x02BD | 0x02EB
        | 0xF7E0 | 0xF7DE => Drop,
        0xF750 | 0xF751 | 0xF754 | 0xF755 => Drop,
        0x019E | 0x01A7 | 0x01AC | 0x01AD | 0x01B1 | 0x01B2 | 0x01B3 | 0x01B4 | 0x01B8 | 0x01C0 => {
            Drop
        }
        0x0062 | 0x0075 | 0x00A0 | 0x00B4 | 0x00B6 | 0x00B7 | 0x00B8 | 0x00C3 | 0x00C9 | 0x01C3
        | 0x01C7 | 0x01CB | 0x01EA | 0x0264 | 0x0274 | 0x0276 | 0x028A | 0x028B | 0x02AE
        | 0x02B1 | 0x02B3 | 0x02B4 | 0xF7CA | 0xF7CB => Drop,
        _ => return None,
    })
}

fn dword(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|d| u32::from_le_bytes([d[0], d[1], d[2], d[3]]))
}

fn read(b: &[u8], at: At) -> u32 {
    match at {
        At::No => 0,
        At::Dword(o) => dword(b, o).unwrap_or(0),
        At::LastDword => b
            .len()
            .checked_sub(4)
            .and_then(|o| dword(b, o))
            .unwrap_or(0),
    }
}

/// A received message: the recipient its ordered header names (0 where it has none), its type
/// and its body. `None` for one too short to have a type.
#[must_use]
pub fn split(blob: &[u8]) -> Option<(u32, u32, &[u8])> {
    let (recipient, rest) = if dword(blob, 0) == Some(ORDERED) && blob.len() >= ORDERED_SIZE {
        (dword(blob, 4).unwrap_or(0), &blob[ORDERED_SIZE..])
    } else {
        (0, blob)
    };
    Some((recipient, dword(rest, 0)?, rest.get(4..)?))
}

/// A kept message's place: its slot's kind, object and key.
type Place = (&'static str, u32, u64);

/// The log (see the module documentation).
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    kept: BTreeMap<Place, (u64, Vec<u8>)>,
    /// The messages taken, counted: each kept one's place in the order they came.
    taken: u64,
    /// The character's object, from the messages addressed to it.
    character: u32,
    /// Each object's creations so far: a creation is merged into what the client holds of the
    /// object, so an update before it is not replaced by one after it.
    generation: BTreeMap<u32, u64>,
    /// Each type the table does not know, and how many came.
    unknown: BTreeMap<u32, u64>,
}

impl Snapshot {
    /// Forget everything: the character is leaving the world, or entering it again.
    pub fn clear(&mut self) {
        self.kept.clear();
        self.generation.clear();
        self.character = 0;
    }

    /// Take one message the client received.
    pub fn take(&mut self, blob: &[u8]) {
        let Some((recipient, op, body)) = split(blob) else {
            return;
        };
        // The character entering the world: what was kept of the session before goes.
        if op == 0xF746 {
            self.clear();
        }
        if recipient != 0 {
            self.character = recipient;
        }
        self.taken += 1;
        let n = self.taken;
        let rule = rule(op).unwrap_or_else(|| {
            let count = self.unknown.entry(op).or_insert(0);
            if *count == 0 {
                tracing::warn!(target: "dereth::plugins", "the snapshot has no rule for message type 0x{op:04X}; it keeps the latest of it");
            }
            *count += 1;
            Rule::Latest(slot("unknown", At::No, At::No))
        });
        let generation = &self.generation;
        let place = |s: Slot| {
            let object = read(body, s.object);
            let key = if s.kind == "unknown" {
                u64::from(op)
            } else {
                u64::from(read(body, s.key))
            };
            let generation = generation.get(&object).copied().unwrap_or(0);
            (s.kind, object, (generation << 32) | key)
        };
        match rule {
            Rule::Drop => {}
            Rule::Latest(s) => {
                self.kept.insert(place(s), (n, blob.to_vec()));
            }
            Rule::Clear(s) => {
                self.kept.remove(&place(s));
            }
            Rule::Every(kind) => {
                let object = read(body, At::Dword(0));
                if kind == "created" {
                    *self.generation.entry(object).or_insert(0) += 1;
                }
                self.kept.insert((kind, object, n), (n, blob.to_vec()));
            }
            Rule::Delete => {
                let object = read(body, At::Dword(0));
                // An object the description or a container's contents names is created and then
                // deleted, so the replay takes it out of the list that names it: the client
                // deletes only an object it has created.
                let named = self.named_by_a_list(object);
                let last_created = named
                    .then(|| {
                        self.kept
                            .iter()
                            .filter(|((kind, o, _), _)| *kind == "created" && *o == object)
                            .max_by_key(|(_, (n, _))| *n)
                            .map(|(k, v)| (*k, v.clone()))
                    })
                    .flatten();
                self.forget_object(object);
                self.generation.remove(&object);
                if let Some((k, v)) = last_created {
                    self.kept.insert(k, v);
                }
                self.kept.insert(("deleted", object, n), (n, blob.to_vec()));
            }
            Rule::Description => {
                self.kept.retain(|(kind, ..), _| !DESCRIBED.contains(kind));
                self.kept.insert(("description", 0, 0), (n, blob.to_vec()));
            }
            Rule::Step(f) => {
                self.kept.insert((f.0[0], 0, n), (n, blob.to_vec()));
            }
            Rule::Restart(f) => {
                self.forget(f);
                self.kept.insert((f.0[0], 0, n), (n, blob.to_vec()));
            }
            Rule::End(f) => self.forget(f),
            Rule::Friends => {
                if read(body, At::LastDword) == 0 {
                    self.forget(FRIENDS);
                }
                self.kept.insert((FRIENDS.0[0], 0, n), (n, blob.to_vec()));
            }
            Rule::Holding(s, held) => {
                if held.contains(&read(body, s.key)) {
                    let object = read(body, s.object);
                    self.kept.insert(("held", object, n), (n, blob.to_vec()));
                } else {
                    self.kept.insert(place(s), (n, blob.to_vec()));
                }
            }
            Rule::FellowLeaves => {
                let fellow = read(body, At::Dword(0));
                if fellow != 0 && fellow == self.character {
                    self.forget(FELLOWSHIP);
                } else {
                    self.kept
                        .insert(("fellow", 0, u64::from(fellow)), (n, blob.to_vec()));
                }
            }
        }
    }

    /// Whether a kept list (the description, a container's contents) names `object`.
    fn named_by_a_list(&self, object: u32) -> bool {
        let id = object.to_le_bytes();
        self.kept
            .iter()
            .filter(|((kind, ..), _)| matches!(*kind, "description" | "contents"))
            .any(|(_, (_, b))| b.windows(4).any(|w| w == id))
    }

    fn forget(&mut self, f: Family) {
        self.kept.retain(|(kind, ..), _| !f.0.contains(kind));
    }

    fn forget_object(&mut self, object: u32) {
        if object != 0 {
            self.kept.retain(|(_, o, _), _| *o != object);
        }
    }

    /// The kept messages, in the order the client received them.
    #[must_use]
    pub fn messages(&self) -> Vec<Vec<u8>> {
        let mut m: Vec<&(u64, Vec<u8>)> = self.kept.values().collect();
        m.sort_by_key(|(n, _)| *n);
        m.into_iter().map(|(_, b)| b.clone()).collect()
    }

    /// The bytes the kept messages hold.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.kept.values().map(|(_, b)| b.len()).sum()
    }

    /// How many messages of each kind of slot are kept, and their bytes.
    #[must_use]
    pub fn kinds(&self) -> BTreeMap<&'static str, (usize, usize)> {
        let mut k: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
        for ((kind, ..), (_, b)) in &self.kept {
            let e = k.entry(kind).or_default();
            e.0 += 1;
            e.1 += b.len();
        }
        k
    }

    /// Each message type the table has no rule for, and how many of it came.
    #[must_use]
    pub fn unknown(&self) -> &BTreeMap<u32, u64> {
        &self.unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world-object message: its type, then dwords.
    fn plain(op: u32, dwords: &[u32]) -> Vec<u8> {
        let mut b = op.to_le_bytes().to_vec();
        for d in dwords {
            b.extend_from_slice(&d.to_le_bytes());
        }
        b
    }

    /// An ordered game event to the character `to`: its header, its type, then `body`.
    fn event(to: u32, op: u32, body: &[u8]) -> Vec<u8> {
        let mut b = ORDERED.to_le_bytes().to_vec();
        b.extend_from_slice(&to.to_le_bytes());
        b.extend_from_slice(&7u32.to_le_bytes());
        b.extend_from_slice(&op.to_le_bytes());
        b.extend_from_slice(body);
        b
    }

    fn ops(s: &Snapshot) -> Vec<u32> {
        s.messages()
            .iter()
            .filter_map(|b| split(b).map(|(_, op, _)| op))
            .collect()
    }

    /// Behaviour: plugins.remote.a-mirror-plugin-that-joins-late-is-sent-the-state-so-far
    #[test]
    fn an_object_keeps_its_creations_and_its_latest_of_each_kind_and_only_its_leaving_once_gone() {
        let mut s = Snapshot::default();
        s.take(&plain(0xF745, &[0x8000_0001, 1]));
        s.take(&plain(0xF748, &[0x8000_0001, 10]));
        s.take(&plain(0xF74C, &[0x8000_0001, 20]));
        s.take(&plain(0xF748, &[0x8000_0001, 11]));
        s.take(&plain(0xF745, &[0x8000_0002, 1]));
        s.take(&plain(0xF750, &[0x8000_0002, 5])); // a sound: passed
        assert_eq!(ops(&s), vec![0xF745, 0xF74C, 0xF748, 0xF745]);
        assert_eq!(
            s.messages()[2],
            plain(0xF748, &[0x8000_0001, 11]),
            "the latest place"
        );
        // Gone: its messages go, and its leaving stays, as the description may still name it.
        s.take(&plain(0xF747, &[0x8000_0001]));
        assert_eq!(
            ops(&s),
            vec![0xF745, 0xF747],
            "the other object, and the leaving"
        );
        // Created again: merged into what the client holds, so the first creation and what came
        // since stay before the second, and an update after it does not replace one before it.
        s.take(&plain(0xF74B, &[0x8000_0002, 3]));
        s.take(&plain(0xF745, &[0x8000_0002, 2]));
        s.take(&plain(0xF74B, &[0x8000_0002, 4]));
        assert_eq!(ops(&s), vec![0xF745, 0xF747, 0xF74B, 0xF745, 0xF74B]);
    }

    /// Behaviour: plugins.remote.a-mirror-plugin-that-joins-late-is-sent-the-state-so-far
    #[test]
    fn a_property_removed_keeps_its_removal_and_the_description_replaces_the_characters_own() {
        let me = 0x5000_0001;
        let mut s = Snapshot::default();
        let private = |op, prop: u32, v: u32| {
            let mut b = vec![1u8];
            b.extend_from_slice(&prop.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
            event(me, op, &b)
        };
        s.take(&private(0x02CD, 25, 1));
        s.take(&private(0x02CD, 25, 2));
        s.take(&private(0x02CD, 30, 9));
        assert_eq!(s.messages().len(), 2, "the latest of each property");
        // A removal stays as the property's latest: the description can carry what it takes away.
        let removal = event(me, 0x01D1, &[&[1u8][..], &30u32.to_le_bytes()].concat());
        s.take(&removal);
        assert_eq!(s.messages(), vec![private(0x02CD, 25, 2), removal]);
        s.take(&event(me, 0x0013, &[0; 8]));
        assert_eq!(ops(&s), vec![0x0013], "the description replaces them");
    }

    /// Behaviour: plugins.remote.a-mirror-plugin-that-joins-late-is-sent-the-state-so-far
    #[test]
    fn a_family_keeps_its_last_whole_and_the_changes_after_it_and_ends() {
        let me = 0x5000_0001;
        let mut s = Snapshot::default();
        s.take(&event(me, 0x02BE, &[0; 8]));
        s.take(&event(me, 0x02C0, &0x5000_0002u32.to_le_bytes()));
        s.take(&event(me, 0x02C0, &0x5000_0002u32.to_le_bytes()));
        s.take(&event(me, 0x00A3, &0x5000_0003u32.to_le_bytes())); // another fellow leaves
        assert_eq!(ops(&s), vec![0x02BE, 0x02C0, 0x00A3]);
        s.take(&event(me, 0x00A3, &me.to_le_bytes())); // the character leaves
        assert!(s.messages().is_empty());
        // Friends: the whole list starts again.
        let friends = |ty: u32| {
            event(
                me,
                0x0021,
                &[0, 0, 0, 0]
                    .iter()
                    .chain(&ty.to_le_bytes())
                    .copied()
                    .collect::<Vec<u8>>(),
            )
        };
        s.take(&friends(1));
        s.take(&friends(0));
        s.take(&friends(2));
        assert_eq!(s.messages(), vec![friends(0), friends(2)]);
    }

    /// Behaviour: plugins.remote.a-mirror-plugin-that-joins-late-is-sent-the-state-so-far
    #[test]
    fn a_type_the_table_does_not_know_is_kept_as_its_latest_and_counted() {
        let mut s = Snapshot::default();
        s.take(&plain(0xABCD, &[1]));
        s.take(&plain(0xABCD, &[2]));
        assert_eq!(s.messages(), vec![plain(0xABCD, &[2])]);
        assert_eq!(s.unknown().get(&0xABCD), Some(&2));
    }

    /// Behaviour: plugins.remote.a-mirror-plugin-that-joins-late-is-sent-the-state-so-far
    #[test]
    fn the_extensions_own_messages_are_none_of_the_state_so_far() {
        for i in dereth_protocol::EXTENSION_OPCODES {
            assert_eq!(rule(i.opcode.0), Some(Rule::Drop), "{}", i.name);
            let mut s = Snapshot::default();
            s.take(&plain(i.opcode.0, &[1, 2]));
            assert!(s.messages().is_empty(), "{}", i.name);
            assert!(s.unknown().is_empty(), "{}", i.name);
        }
    }

    /// Behaviour: plugins.remote.a-mirror-plugin-that-joins-late-is-sent-the-state-so-far
    #[test]
    fn every_message_type_the_client_receives_has_a_rule() {
        let missing: Vec<String> = dereth_protocol::OPCODES
            .iter()
            .chain(dereth_protocol::EXTENSION_OPCODES)
            .filter(|o| !matches!(o.direction, dereth_protocol::Direction::C2S))
            .filter(|o| rule(o.opcode.0).is_none())
            .map(|o| format!("0x{:04X} {}", o.opcode.0, o.name))
            .collect();
        assert!(missing.is_empty(), "no rule for {missing:#?}");
    }
}
