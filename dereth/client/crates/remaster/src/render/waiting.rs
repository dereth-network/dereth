//! The scene's changes held back while the pictures they hold are made off the frame.
//!
//! A block or an object can bring dozens of pictures the remaster does not hold yet, and making
//! each (decoding it, and building its levels) can take milliseconds. Where the source makes
//! pictures ahead of their use ([`AssetSource::prepare`]), a change whose pictures are not ready
//! waits, and is taken on the frame they are: until then the remaster draws what it held before.
//! Each block's and object's changes are taken in the order they came, and one that goes takes
//! what of it waited with it.
//!
//! Within a budget ([`Waiting::admit`]'s `budget`), a frame also takes only so much: what a change
//! weighs ([`weight`]) is roughly what taking it costs the frame (its meshes made ready, its rows
//! written), and the changes past the frame's budget wait for the next, in the order they came.

use std::collections::{BTreeMap, BTreeSet};

use crate::assets::{AssetSource, AssetTables, TextureKey};
use crate::scene::{BlockId, BlockLevels, ObjectKey, SceneDelta};

/// What a change is to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Subject {
    Block(BlockId),
    Object(ObjectKey),
}

fn subject(d: &SceneDelta) -> Subject {
    match d {
        SceneDelta::BlockIn(b) | SceneDelta::BlockChanged(b) => Subject::Block(b.block),
        SceneDelta::GroundChanged(g) => Subject::Block(g.block),
        SceneDelta::BlockOut(id) => Subject::Block(*id),
        SceneDelta::ObjectBuilt(o) | SceneDelta::ObjectChanged(o) => Subject::Object(o.key),
        SceneDelta::ObjectRemoved(k) => Subject::Object(*k),
    }
}

/// `deltas` in the reverse of their blocks' and objects' order (the objects before the blocks,
/// the highest of each first), each one's own changes still in the order they came.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn reversed(mut deltas: Vec<SceneDelta>) -> Vec<SceneDelta> {
    deltas.sort_by_key(|d| std::cmp::Reverse(subject(d)));
    deltas
}

/// What taking a change costs a frame, roughly: its placements, rooms and parts, each a row or
/// more to write and a mesh to make ready, over a little for the change itself.
#[must_use]
pub(crate) fn weight(d: &SceneDelta) -> usize {
    match d {
        SceneDelta::BlockIn(b) | SceneDelta::BlockChanged(b) => {
            BLOCK_WEIGHT + b.placements.len() + ROOM_WEIGHT * b.rooms.len()
        }
        SceneDelta::GroundChanged(_) => BLOCK_WEIGHT,
        SceneDelta::ObjectBuilt(o) | SceneDelta::ObjectChanged(o) => 1 + o.parts.len(),
        SceneDelta::BlockOut(_) | SceneDelta::ObjectRemoved(_) => 0,
    }
}

/// A block's ground, in [`weight`]'s units: its cells and its heights to write.
const BLOCK_WEIGHT: usize = 64;

/// A room, in [`weight`]'s units: its walls and its statics.
const ROOM_WEIGHT: usize = 8;

/// The pictures a change still waits for, each with the clip map its first material names.
type Wants = Vec<(TextureKey, bool)>;

/// The changes waiting, in the order they came.
#[derive(Debug, Default)]
pub(crate) struct Waiting {
    /// Each change and the pictures it still waits for: `None` for one not yet looked at (it
    /// waits behind an earlier change to the same block or object).
    deltas: Vec<(SceneDelta, Option<Wants>)>,
    /// The newest levels of each block whose changes wait, handed on with them.
    levels: BTreeMap<BlockId, BlockLevels>,
}

impl Waiting {
    /// How many changes wait.
    pub(crate) fn len(&self) -> usize {
        self.deltas.len()
    }

    /// Of the changes waiting and `incoming`, those to take this frame, in order; the rest wait.
    /// `levels`, the frame's block levels, keeps those of the blocks taken, the waiting blocks'
    /// own handed on once they are. With a `budget`, the frame looks changes over until their
    /// [`weight`]s reach it, at least one, and the rest wait for the next frame untouched: a
    /// change counts once when first looked over and once more when taken after waiting for its
    /// pictures, and costs nothing while it still waits; a block or object going is taken
    /// whatever the budget.
    pub(crate) fn admit(
        &mut self,
        incoming: Vec<SceneDelta>,
        levels: &mut Vec<BlockLevels>,
        tables: &mut AssetTables,
        src: &mut dyn AssetSource,
        budget: Option<usize>,
    ) -> Vec<SceneDelta> {
        let mut spent = 0usize;
        let queue: Vec<_> = std::mem::take(&mut self.deltas)
            .into_iter()
            .chain(incoming.into_iter().map(|d| (d, None)))
            .collect();
        let mut out = Vec::with_capacity(queue.len());
        let mut blocked: BTreeSet<Subject> = BTreeSet::new();
        for (d, wants) in queue {
            let who = subject(&d);
            if matches!(d, SceneDelta::BlockOut(_) | SceneDelta::ObjectRemoved(_)) {
                // Going: what of it waited is never taken.
                self.deltas.retain(|(w, _)| subject(w) != who);
                blocked.remove(&who);
                if let Subject::Block(b) = who {
                    self.levels.remove(&b);
                }
                out.push(d);
                continue;
            }
            if blocked.contains(&who) {
                self.deltas.push((d, wants));
                continue;
            }
            // Past the frame's budget: it waits, and so does whatever comes after it to the same
            // block or object, before anything is made ready for it.
            if budget.is_some_and(|b| spent >= b) {
                blocked.insert(who);
                self.deltas.push((d, wants));
                continue;
            }
            // Looking a change over (working out the pictures and meshes it wants) costs about
            // what taking it does: the first look counts against the budget, taken or not, and so
            // does taking one that waited for its pictures.
            let looked = wants.is_some();
            if !looked {
                spent = spent.saturating_add(weight(&d).max(1));
            }
            let wants = wants.unwrap_or_else(|| tables.pictures_wanted(&d, src));
            let missing: Wants = wants
                .into_iter()
                .filter(|(k, clip)| !tables.holds_texture(k) && !src.prepare(k, *clip))
                .collect();
            if missing.is_empty() {
                if looked {
                    spent = spent.saturating_add(weight(&d).max(1));
                }
                out.push(d);
            } else {
                blocked.insert(who);
                self.deltas.push((d, Some(missing)));
            }
        }
        // The levels of a waiting block wait with it; those of one now taken come with it.
        for l in std::mem::take(levels) {
            if blocked.contains(&Subject::Block(l.block)) {
                self.levels.insert(l.block, l);
            } else {
                self.levels.remove(&l.block);
                levels.push(l);
            }
        }
        let taken: Vec<BlockId> = self
            .levels
            .keys()
            .copied()
            .filter(|b| !blocked.contains(&Subject::Block(*b)))
            .collect();
        for b in taken {
            if let Some(l) = self.levels.remove(&b) {
                levels.push(l);
            }
        }
        if self.deltas.is_empty() {
            tables.forget_staged();
        }
        out
    }
}
