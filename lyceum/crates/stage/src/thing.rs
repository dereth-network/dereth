//! What stands in the world: a host's things, and the record the card keeps of each.

use bytemuck::{Pod, Zeroable};
use dereth_primitives::{DataId, Frame, Quat, Vec3};
use glam::DVec3;

use crate::files::v3;
use crate::lens::world;

/// Something a host stands in the world, for as long as it says.
///
/// A thing that is changed in some month is two: what it was until then, and what it is from
/// then on, each of them saying so of the other ([`Self::after`] and [`Self::before`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thing {
    /// The cell it stands in: its landblock in the high half; in the low half one of the
    /// landblock's 64 outdoor cells, from 1, or a room, from 0x100.
    pub cell: u32,
    /// Where it stands, in its landblock's meters, and how it is turned.
    pub frame: Frame,
    /// How large it is, 1 being its model's own size.
    pub size: f32,
    /// Its model: a setup or a single part of the data files. Without one it is always shown as
    /// its kind's marker, which is how to show what the game never draws.
    pub model: Option<DataId>,
    /// What kind of thing it is, in the host's own numbering: it chooses how the thing looks
    /// ([`crate::Look::kinds`]).
    pub kind: u8,
    /// A color laid over it.
    pub tint: Option<[u8; 3]>,
    /// The first month it stands in, and the last.
    pub first: u16,
    pub last: u16,
    /// What it was before its first month, and what it is after its last.
    pub before: Edge,
    pub after: Edge,
    /// Drawn see-through.
    pub ghost: bool,
    /// Drawn with an outline that shows through whatever is before it, but not in the month that
    /// makes something else of it: there what it becomes is outlined.
    pub selected: bool,
    /// Not drawn at all.
    pub hidden: bool,
    /// Being placed: it is drawn, and the pointer finds what is behind it.
    pub held: bool,
}

impl Default for Thing {
    /// Nothing in particular, in every month.
    fn default() -> Self {
        Self {
            cell: 0,
            frame: Frame::default(),
            size: 1.0,
            model: None,
            kind: 0,
            tint: None,
            first: 0,
            last: u16::MAX,
            before: Edge::Nothing,
            after: Edge::Nothing,
            ghost: false,
            selected: false,
            hidden: false,
            held: false,
        }
    }
}

/// What a thing is just outside the months it stands in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edge {
    /// Nothing: it is new in its first month, or taken out after its last.
    #[default]
    Nothing,
    /// Itself, otherwise: it is changed there.
    Otherwise,
    /// Itself, the same: nothing happens to it there, but what it is one of looks otherwise.
    Same,
}

/// What a place in the picture shows, or a slot of the card holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum What {
    /// A host's thing, by the number the host gave it.
    Thing(u64),
    /// An object the data files stand on a landblock, by its place among them.
    Object { block: u16, index: u16 },
    /// A building of a landblock, by its place among them.
    Building { block: u16, index: u16 },
    /// A room's walls, floor or ceiling.
    Room { cell: u32 },
    /// An object the data files fix in a room, by its place among the room's.
    Fixture { cell: u32, index: u16 },
    /// A plant or rock that grows from a landblock's ground, by its place among them.
    Growth { block: u16, index: u16 },
    /// The ground of a landblock.
    Ground { block: u16 },
    /// The mark that counts what stands on a landblock seen from far away.
    Count { block: u16 },
    /// The mark that counts what stands in a landblock's dungeon, on the land above it.
    Dungeon { block: u16 },
}

/// Where something stands in a view, and as what.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub cell: u32,
    pub frame: Frame,
    pub size: f32,
    /// Its model; nothing for a room, whose walls are its own, and for a thing without one.
    pub model: Option<DataId>,
}

/// The bits of a record's flags.
pub(crate) mod flag {
    pub const GHOST: u32 = 1;
    pub const SELECTED: u32 = 2;
    pub const HIDDEN: u32 = 4;
    pub const CHANGED: u32 = 8;
    pub const REPLACED: u32 = 16;
    pub const TINTED: u32 = 32;
    /// The data files', not the host's; its kind is then one of [`super::own`].
    pub const OWN: u32 = 64;
    pub const HELD: u32 = 128;
}

/// The bits of a record's months beside the numbers of the two: nothing happens to the thing in
/// the first, and nothing after the last.
pub(crate) const SAME_BEFORE: u32 = 1 << 15;
pub(crate) const SAME_AFTER: u32 = 1 << 31;
/// The last month a record can name, which stands for every one after it.
pub(crate) const LAST: u16 = 0x7FFF;

/// The kinds of the data files' own things.
pub(crate) mod own {
    pub const OBJECT: u32 = 0;
    pub const BUILDING: u32 = 1;
    pub const ROOM: u32 = 2;
    pub const FIXTURE: u32 = 3;
    pub const GROWTH: u32 = 4;
}

/// A thing as the card keeps it, 48 bytes. The record with no model (all zeros) is an empty
/// slot.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct Record {
    pub cell: u32,
    pub at: [f32; 3],
    /// Its turn, w first as the data files write it.
    pub turn: [f32; 4],
    pub size: f32,
    /// The place of its model among the view's, and its kind in the high eight bits.
    pub model: u32,
    /// Its first month, and its last in the high half, each with whether nothing happens there.
    pub months: u32,
    /// Its tint, and its flags in the high eight bits.
    pub looks: u32,
}

/// The most models a view tells apart.
pub(crate) const MODELS: u32 = 1 << 24;

impl Record {
    /// The record of `thing`, whose model has the place `model`.
    pub fn of(thing: &Thing, model: u32) -> Self {
        let bit = |on: bool, bit: u32| if on { bit } else { 0 };
        let flags = bit(thing.ghost, flag::GHOST)
            | bit(thing.selected, flag::SELECTED)
            | bit(thing.hidden, flag::HIDDEN)
            | bit(thing.before == Edge::Otherwise, flag::CHANGED)
            | bit(thing.after == Edge::Otherwise, flag::REPLACED)
            | bit(thing.tint.is_some(), flag::TINTED)
            | bit(thing.held, flag::HELD);
        let [r, g, b] = thing.tint.unwrap_or_default().map(u32::from);
        Self {
            cell: thing.cell,
            at: [
                thing.frame.origin.x,
                thing.frame.origin.y,
                thing.frame.origin.z,
            ],
            turn: turn(thing.frame.rotation),
            size: thing.size,
            model: model | u32::from(thing.kind) << 24,
            months: u32::from(thing.first.min(LAST))
                | u32::from(thing.last.min(LAST)) << 16
                | bit(thing.before == Edge::Same, SAME_BEFORE)
                | bit(thing.after == Edge::Same, SAME_AFTER),
            looks: r | g << 8 | b << 16 | flags << 24,
        }
    }

    /// The record of something of the data files: the model with the place `model`, at `frame`.
    pub fn own(kind: u32, cell: u32, frame: &Frame, size: f32, model: u32) -> Self {
        Self {
            cell,
            at: [frame.origin.x, frame.origin.y, frame.origin.z],
            turn: turn(frame.rotation),
            size,
            model: model | kind << 24,
            months: u32::from(LAST) << 16,
            looks: flag::OWN << 24,
        }
    }

    /// The same, selected and hidden as `flags` say.
    pub const fn marked(mut self, flags: u32) -> Self {
        let marks = (flag::SELECTED | flag::HIDDEN) << 24;
        self.looks = self.looks & !marks | flags << 24 & marks;
        self
    }

    /// The place of its model.
    pub const fn model(&self) -> u32 {
        self.model & (MODELS - 1)
    }

    /// Its flags.
    pub const fn flags(&self) -> u32 {
        self.looks >> 24
    }

    /// Where in the world the point `at` of its model is.
    pub fn place(&self, at: Vec3) -> DVec3 {
        let [w, x, y, z] = self.turn.map(f64::from);
        let axis = DVec3::new(x, y, z);
        let v = v3(at).as_dvec3() * f64::from(self.size);
        let turned = v + 2.0 * axis.cross(axis.cross(v) + v * w);
        world(self.cell, self.frame().origin) + turned
    }

    /// Where it stands and how it is turned.
    pub const fn frame(&self) -> Frame {
        let [w, x, y, z] = self.turn;
        Frame {
            origin: Vec3::new(self.at[0], self.at[1], self.at[2]),
            rotation: Quat::new(w, x, y, z),
        }
    }
}

const fn turn(q: Quat) -> [f32; 4] {
    [q.w, q.x, q.y, q.z]
}
