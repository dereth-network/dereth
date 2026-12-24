//! A line of characters whose worlds take turns: what the hub hands one world of phasing goes out
//! by it (`docs/network/05-hub.md` section 3), so that no character, and no world, waits behind
//! another that sends more.

use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasher, BuildHasherDefault, Hash, Hasher, RandomState};
use std::ops::Deref;
use std::sync::{Arc, LazyLock};

/// A character's identity key, `name@world`, hashed once: the hub looks one character up in a
/// table for every world that may see it.
#[derive(Debug, Clone)]
pub struct Key {
    name: Arc<str>,
    hash: u64,
    world: WorldMark,
}

/// What tells the worlds of the characters in one crowd apart when their places are shared out: a
/// world's slug, hashed. Two worlds that shared one, which nobody can bring about, would share
/// one world's part of the places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldMark(u64);

/// What every key is hashed with, chosen at random as the hub starts, so that nobody can make up
/// names that share a hash.
static HASHES: LazyLock<RandomState> = LazyLock::new(RandomState::new);

impl From<&str> for Key {
    fn from(name: &str) -> Self {
        Self {
            hash: HASHES.hash_one(name),
            world: WorldMark(HASHES.hash_one(world_of(name))),
            name: name.into(),
        }
    }
}

impl Key {
    /// Its world, as [`WorldMark`] tells it apart.
    #[must_use]
    pub fn world(&self) -> WorldMark {
        self.world
    }
}

impl Deref for Key {
    type Target = str;

    fn deref(&self) -> &str {
        &self.name
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash && (Arc::ptr_eq(&self.name, &other.name) || self.name == other.name)
    }
}

impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash);
    }
}

/// A table by [`Key`], which hashes nothing again.
pub type ByKey<T> = HashMap<Key, T, BuildHasherDefault<AsHashed>>;

/// A table by a [`Key`]'s world, likewise.
pub type ByWorld<T> = HashMap<WorldMark, T, BuildHasherDefault<AsHashed>>;

/// The hash a [`Key`] carries, or its world's, taken as it is.
#[derive(Debug, Default)]
pub struct AsHashed(u64);

impl Hasher for AsHashed {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(*b);
        }
    }

    fn write_u64(&mut self, hash: u64) {
        self.0 = hash;
    }
}

/// The world of the character an identity key names.
#[must_use]
pub fn world_of(key: &str) -> &str {
    key.rsplit('@').next().unwrap_or(key)
}

/// Characters waiting, each once however often it joins, in the place it took first. The worlds
/// they are of take turns, one character each, and each world's own go in the order they joined.
#[derive(Debug, Default)]
pub struct Line {
    /// Who waits, by its turn, and within one turn by who joined first.
    waiting: BTreeMap<(u64, u64), Key>,
    /// Each one's place in `waiting`.
    places: ByKey<(u64, u64)>,
    /// The turn the last of each world's characters to join took.
    last: ByWorld<u64>,
    /// The latest turn served: one who joins now takes no earlier one.
    turn: u64,
    joined: u64,
}

impl Line {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    /// `key` joins the line, at its world's next turn; one that waits already keeps its place.
    pub fn join(&mut self, key: &Key) {
        if self.places.contains_key(key) {
            return;
        }
        let now = self.turn;
        let turn = *self
            .last
            .entry(key.world())
            .and_modify(|last| *last = now.max(*last + 1))
            .or_insert(now);
        let place = (turn, self.joined);
        self.joined += 1;
        self.waiting.insert(place, key.clone());
        self.places.insert(key.clone(), place);
    }

    /// `key` waits no more, unserved.
    pub fn leave(&mut self, key: &Key) {
        if let Some(place) = self.places.remove(key) {
            self.waiting.remove(&place);
            self.rest();
        }
    }

    /// `key`'s turn has come: it waits no more, and the line goes on from its turn.
    pub fn serve(&mut self, key: &Key) {
        if let Some(place) = self.places.remove(key) {
            self.waiting.remove(&place);
            self.turn = self.turn.max(place.0);
            self.rest();
        }
    }

    /// Who waits, the next to be served first.
    pub fn iter(&self) -> impl Iterator<Item = &Key> {
        self.waiting.values()
    }

    /// An empty line starts afresh: it keeps nothing of the worlds that waited in it.
    fn rest(&mut self) {
        if self.waiting.is_empty() {
            self.last.clear();
            self.turn = 0;
            self.joined = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(s: &str) -> Key {
        Key::from(s)
    }

    fn served(line: &mut Line, n: usize) -> Vec<String> {
        (0..n)
            .filter_map(|_| {
                let next = line.iter().next().cloned()?;
                line.serve(&next);
                Some(next.to_string())
            })
            .collect()
    }

    /// Spec: hub: phasing: the worlds whose characters wait for one world take turns, and each
    /// world's own go in the order they came, however many another has waiting.
    #[test]
    fn worlds_take_turns_and_a_worlds_own_go_in_order() {
        let mut line = Line::default();
        for c in ["a@big", "b@big", "c@big", "d@big", "x@small", "y@small"] {
            line.join(&key(c));
        }
        assert_eq!(
            served(&mut line, 6),
            ["a@big", "x@small", "b@big", "y@small", "c@big", "d@big"]
        );
        assert!(line.is_empty());
    }

    /// Spec: hub: phasing: a character that waits already keeps its place when more of it comes, and
    /// one that joins late waits for no more than one turn of each other world.
    #[test]
    fn one_waiting_keeps_its_place_and_a_latecomer_waits_one_turn() {
        let mut line = Line::default();
        for c in ["a@big", "b@big", "c@big"] {
            line.join(&key(c));
        }
        line.join(&key("a@big"));
        assert_eq!(line.len(), 3);
        assert_eq!(served(&mut line, 1), ["a@big"]);
        // It joins again behind its own world's others, and another world's comes in between.
        line.join(&key("a@big"));
        line.join(&key("x@small"));
        assert_eq!(served(&mut line, 4), ["x@small", "b@big", "c@big", "a@big"]);
    }

    /// Spec: hub: phasing: one that leaves the line is served no more, and an empty line keeps
    /// nothing of who waited.
    #[test]
    fn one_that_leaves_is_not_served() {
        let mut line = Line::default();
        for c in ["a@big", "b@big"] {
            line.join(&key(c));
        }
        line.leave(&key("a@big"));
        line.leave(&key("nobody@big"));
        assert_eq!(served(&mut line, 2), ["b@big"]);
        assert!(line.last.is_empty() && line.places.is_empty() && line.turn == 0);
    }
}
