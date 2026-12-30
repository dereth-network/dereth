//! Phasing: the characters of other worlds shown in a world, at their own place in it, as
//! phantoms that move and animate but cannot be touched (`docs/network/02-link-protocol.md`
//! section 11, `03-world-behaviour.md` section 11, `05-hub.md` section 3).
//!
//! A world that phases tells the hub which blocks of the map its phased characters can see
//! ([`PhaseMessage::View`]); the hub tells it which of those another phasing world sees too
//! ([`PhaseMessage::Watched`]), and the world sends where its characters stand there
//! ([`PhaseMessage::State`]: with the actions, effects and jumps they begin), how they look
//! ([`PhaseMessage::Look`]: with what their world shares of them and what they hold), what they
//! say aloud ([`PhaseMessage::Say`]) and when they go ([`PhaseMessage::Gone`]). The hub hands each
//! world the states, looks, lines and goings in the blocks it sees.
//!
//! The phase messages are a family of their own: [`PhaseMessage`] reads them, and
//! [`crate::Message`] skips them as types it does not know, as every reader of a link skips a type
//! it does not know. A world that never sends a view is sent nothing of them.

use serde::{Deserialize, Serialize};

use crate::address::{is_network_slug, Address};
use crate::directory;
use crate::limits::Rate;
use crate::wire::{WireError, MAX_MESSAGE_BYTES};

/// The most blocks a view or a watched set names.
pub const MAX_BLOCKS: usize = 2_000;
/// The most worlds a view keeps apart, and the most the hub names in what it says is watched.
pub const MAX_BLOCKED: usize = 200;
/// The most states, looks or characters gone in one message.
pub const MAX_ENTRIES: usize = 100;
/// The most one-shot motions in one state.
pub const MAX_ACTIONS: usize = 8;
/// The most effects in one state.
pub const MAX_EFFECTS: usize = 8;
/// The most sounds in one state.
pub const MAX_SOUNDS: usize = 8;
/// The largest an effect's intensity or a sound's volume may be, either way.
pub const MAX_INTENSITY: f64 = 100.0;
/// The longest local line, in characters: the longest the final client's chat entry takes.
pub const MAX_SAY_CHARS: usize = crate::text::MAX_LINE_CHARS;
/// The most subpalettes in one look.
pub const MAX_SUBPALETTES: usize = 64;
/// The most texture changes in one look.
pub const MAX_TEXTURES: usize = 128;
/// The most part changes in one look.
pub const MAX_PARTS: usize = 64;
/// The largest a coordinate may be, either way, in meters.
pub const MAX_COORDINATE: f64 = 10_000.0;
/// The largest a motion's speed may be, either way.
pub const MAX_SPEED: f64 = 100.0;
/// The largest a jump's velocity may be on each axis, either way, in meters a second: a world
/// clamps its character's velocity to it.
pub const MAX_JUMP_SPEED: f64 = 20.0;
/// The largest a state's age may be, in seconds: how long since its character's client said where it
/// stands, as its world counts it and the hub adds the time it held the state.
pub const MAX_AGE_SECS: f64 = 60.0;
/// The smallest and largest scale of a look.
pub const SCALE: (f64, f64) = (0.01, 100.0);
/// The most items one character holds, as `phase.held` names them.
pub const MAX_HELD: usize = 4;
/// The places on a character an item may be held, as the game numbers them: 1, the right hand, to
/// 9.
pub const HELD_LOCATIONS: std::ops::RangeInclusive<u32> = 1..=9;
/// The largest placement frame a held item may name, as the game numbers them.
pub const MAX_PLACEMENT: u32 = 1_000;
/// The most subpalettes of one held item.
pub const MAX_HELD_SUBPALETTES: usize = 16;
/// The most texture changes of one held item.
pub const MAX_HELD_TEXTURES: usize = 16;
/// The most part changes of one held item.
pub const MAX_HELD_PARTS: usize = 8;
/// The longest name of a held item, in characters: a profile's title's.
pub const MAX_HELD_NAME_CHARS: usize = directory::MAX_TITLE_CHARS;

/// The most characters of other worlds the hub hands one world.
pub const MAX_HANDED: usize = 2_000;

/// Phase messages go on a link, to the hub or from it, only while fewer bytes than these wait to
/// be written to it: nothing else waits behind more of them, and a link that is behind carries the
/// latest once it catches up.
pub const LINK_ROOM: usize = 64 * 1024;
/// A local line that has waited this long for a link, in seconds, goes nowhere.
pub const SAY_WAITS_SECS: f64 = 10.0;

/// The pace of a world's phase messages to the hub, and of the hub's to a world, apart from
/// `messages_per_world`: what [`crate::limits::Limits::phase_per_world`] is unless the hub's operator
/// lowers it.
pub const PACE: Rate = Rate {
    burst: 40.0,
    per_sec: 10.0,
};
/// A world sends its view at most this often, in seconds; the latest view wins.
pub const VIEW_EVERY_SECS: f64 = 1.0;
/// The hub tells a world its watched blocks at most this often, in seconds; the latest wins.
pub const WATCHED_EVERY_SECS: f64 = 1.0;
/// The most states a world sends of one character in a second that change only where it stands
/// while its motion does not move it: a state that changes its motion, or begins an action, an
/// effect or a jump, goes at once.
pub const STATES_PER_SEC: f64 = 2.0;
/// A character its motion moves is where its last state has it by now, or a state goes at once:
/// within this of where that motion has carried it since, in meters, and turned no farther from
/// where it has turned it, in degrees.
pub const OFF_COURSE: f64 = 0.5;
/// See [`OFF_COURSE`].
pub const OFF_HEADING: f64 = 10.0;
/// How often the place of a character its motion moves goes while it is where its last state has
/// it, in seconds: as often as the final client says where it is.
pub const MOVING_EVERY_SECS: f64 = 1.0;
/// [`MOVING_EVERY_SECS`] in a building or a dungeon, where a client holds a body back sooner and the
/// final client says where it is at each room it enters.
pub const MOVING_EVERY_SECS_INDOORS: f64 = 0.5;

/// How often the place of a character its motion moves goes while it is where its last state has
/// it, standing in `cell`: [`MOVING_EVERY_SECS`], or indoors [`MOVING_EVERY_SECS_INDOORS`].
#[must_use]
pub fn moving_every_secs(cell: u32) -> f64 {
    if is_outdoors(cell) {
        MOVING_EVERY_SECS
    } else {
        MOVING_EVERY_SECS_INDOORS
    }
}
/// The most states a world sends of one character in a second, of every kind together.
pub const MOST_STATES_PER_SEC: f64 = 5.0;
/// A world sends a character's state at least this often while it stands in a watched block,
/// in seconds, whether or not it changed.
pub const STATE_EVERY_SECS: f64 = 10.0;
/// A character its world has said nothing of for this long, in seconds, is gone: the hub says so.
pub const FORGET_SECS: f64 = 30.0;
/// A world sends each character's look, details and held items again this often, in seconds,
/// whether or not they changed, so that one lost on the way is made good.
pub const LOOK_AGAIN_SECS: f64 = 60.0;
/// The local lines one character says for other worlds to hear: its world sends no more, the hub
/// carries no more and a world shows no more.
pub const SAYS_PER_CHARACTER: Rate = Rate {
    burst: 10.0,
    per_sec: 0.5,
};
/// The local lines of one world's characters together, held to as [`SAYS_PER_CHARACTER`].
pub const SAYS_PER_WORLD: Rate = Rate {
    burst: 40.0,
    per_sec: 10.0,
};

/// The motion stance a state names when the character is at peace: `NonCombat`.
pub const NON_COMBAT: u32 = 0x8000_003D;
/// The forward command a state names when the character stands: `Ready`.
pub const READY: u32 = 0x4100_0003;

/// The kind of dat file each id of a look names, by its high byte.
pub mod kind {
    /// A model (`0x01`), as a part change's.
    pub const MODEL: u32 = 0x01;
    /// A setup (`0x02`).
    pub const SETUP: u32 = 0x02;
    /// A palette (`0x04`), as the base palette's and a subpalette's.
    pub const PALETTE: u32 = 0x04;
    /// A texture (`0x05`), as a texture change's.
    pub const TEXTURE: u32 = 0x05;
    /// A motion table (`0x09`).
    pub const MOTION_TABLE: u32 = 0x09;
    /// A sound table (`0x20`).
    pub const SOUND_TABLE: u32 = 0x20;
    /// A table of physics effects (`0x34`).
    pub const EFFECT_TABLE: u32 = 0x34;

    /// Whether `id` is an id of `kind` (its high byte), and not the kind's bare base.
    #[must_use]
    pub fn is(id: u32, kind: u32) -> bool {
        id >> 24 == kind && id & 0x00FF_FFFF != 0
    }
}

/// One of the phase messages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum PhaseMessage {
    /// World to hub: the blocks its phased characters can see, and the worlds its operator keeps
    /// apart from it. The latest view replaces the last; an empty one sees nothing. `off`: the
    /// world phases no more, though its link stays up, until its next view without it.
    #[serde(rename = "phase.view")]
    View {
        blocks: Vec<u16>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        blocked: Vec<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        off: bool,
    },
    /// Hub to world: the blocks of its own view that another phasing world's view names too,
    /// where its characters would be seen; and the worlds it sees and is seen by now. The latest
    /// replaces the last.
    #[serde(rename = "phase.watched")]
    Watched {
        blocks: Vec<u16>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        worlds: Vec<String>,
    },
    /// Either way: where characters stand and how they move.
    #[serde(rename = "phase.state")]
    State { states: Vec<PhaseState> },
    /// Either way: how characters look.
    #[serde(rename = "phase.look")]
    Look { looks: Vec<Look> },
    /// Either way: what characters' worlds share of them.
    #[serde(rename = "phase.details")]
    Details { details: Vec<Details> },
    /// Either way: what characters hold (a weapon, a wand, a shield), as their worlds show it held.
    #[serde(rename = "phase.held")]
    Held { held: Vec<Held> },
    /// Either way: characters no longer seen.
    #[serde(rename = "phase.gone")]
    Gone { who: Vec<Address> },
    /// Either way: a line a character said where it stands, aloud or as an emote, for the players
    /// near its phantom.
    #[serde(rename = "phase.say")]
    Say {
        who: Address,
        how: Speech,
        text: String,
    },
}

/// How a character said a local line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speech {
    /// Aloud, to those near it.
    Say,
    /// As a text emote: the line is what the character does, after its name.
    Emote,
    /// As a soul emote: an emote that goes with an animation the character plays.
    SoulEmote,
}

/// Where a character stands, and how it moves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseState {
    pub who: Address,
    /// The cell it stands in, as the game numbers cells: its block in the high half, the cell
    /// within the block in the low.
    pub cell: u32,
    /// Its place in the block, in meters from the block's corner: east, north and up.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// The way it faces, in degrees clockwise from north, as the game's own heading.
    pub heading: f64,
    pub motion: Motion,
    /// Whether it stands on walkable ground: false while it is in the air, a jump or a fall. A
    /// state that leaves it out (from a world that predates it) stands.
    #[serde(default = "standing")]
    pub grounded: bool,
    /// The one-shot motions (an emote, a wave) it began since its last state, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
    /// The effects its world played on it since its last state, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    /// The sounds its world played on it since its last state, apart from its effects and
    /// motions, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<Sound>,
    /// The velocity it left the ground with, when it jumped since its last state (the latest
    /// jump when it jumped more than once): in meters a second east, north and up, as the game
    /// keeps a moving object's velocity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump: Option<[f64; 3]>,
    /// How long ago, in seconds, its client said where it stands (the place and heading above), as
    /// its world counts time when it sends the state, the time the hub held it added: a character
    /// that moves has gone on since, by its motion. Left out, 0 (a world that predates it).
    #[serde(
        default,
        skip_serializing_if = "is_zero",
        deserialize_with = "zero_when_null"
    )]
    pub age: f64,
}

fn standing() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)] // the signature serde's `skip_serializing_if` calls
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// A number that may be written `null`, as left out: 0.
fn zero_when_null<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(0.0))
}

/// An age as a state carries it, from `secs` (how long since its character's client said where it
/// stands): within its bounds, to the millisecond; 0 for one that is not a number.
#[must_use]
pub fn age_of(secs: f64) -> f64 {
    if secs.is_finite() {
        (secs.clamp(0.0, MAX_AGE_SECS) * 1000.0).round() / 1000.0
    } else {
        0.0
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)] // the signature serde's `skip_serializing_if` calls
fn is_false(b: &bool) -> bool {
    !*b
}

/// An effect a world played on a character: one of the game's effect types, which the object's
/// table of physics effects resolves to a script, at an intensity (1 when left out).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub script: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intensity: Option<f64>,
}

/// A sound a world played on a character: one of the game's sound types, which the object's sound
/// table resolves, at a volume (1 when left out).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    pub sound: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
}

/// A character's motion, as the game keeps a moving object's: its stance, and what it does
/// forward, to the side and turning, each with its speed. Commands are the final client's
/// numbers (June 2015); a command left out is none (forward: standing, [`READY`]), and a speed
/// left out is 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub stance: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward_speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side_speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_speed: Option<f64>,
}

impl Motion {
    /// A character at peace, standing.
    #[must_use]
    pub fn standing() -> Self {
        Self {
            stance: NON_COMBAT,
            forward: None,
            forward_speed: None,
            side: None,
            side_speed: None,
            turn: None,
            turn_speed: None,
        }
    }
}

/// A one-shot motion, in the final client's numbers, and its speed (1 when left out).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub command: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
}

/// How a character looks: the ids of its world's dat files that draw it, as the game's own
/// description of an object names them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub who: Address,
    pub setup: u32,
    pub motion_table: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_table: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_table: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subpalettes: Vec<Subpalette>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<TextureChange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
}

/// What a character's world shares of it, for a player who examines its phantom: its level, its
/// heritage group (1, Aluvian, to 13, as the game numbers them), its gender (1, male, or 2,
/// female), the title it shows and its face, those its world gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Details {
    pub who: Address,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heritage: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gender: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<Face>,
}

/// A character's face, as the game keeps a character's: the textures of its eyes, nose and mouth
/// and the palettes of its eyes, hair and skin, each an id of its world's dat files. A world sends
/// it whole or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Face {
    pub eyes_texture: u32,
    pub nose_texture: u32,
    pub mouth_texture: u32,
    pub eyes_palette: u32,
    pub hair_palette: u32,
    pub skin_palette: u32,
}

impl Face {
    /// Whether each of its ids is one of its kind: a texture's (`0x05`) or a palette's (`0x04`).
    #[must_use]
    pub fn is_within_bounds(&self) -> bool {
        [self.eyes_texture, self.nose_texture, self.mouth_texture]
            .iter()
            .all(|&t| kind::is(t, kind::TEXTURE))
            && [self.eyes_palette, self.hair_palette, self.skin_palette]
                .iter()
                .all(|&p| kind::is(p, kind::PALETTE))
    }
}

/// What a character holds, as its world shows it held: no items when it holds nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Held {
    pub who: Address,
    pub items: Vec<HeldItem>,
}

/// One item a character holds: where on the character and how it is held, and the ids of its
/// world's dat files that draw it, as a look names them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeldItem {
    /// Where on the character it is held, as the game numbers holding places: 1 the right hand, 2
    /// the left hand, 3 a shield, 8 a left-hand weapon, and so on.
    pub location: u32,
    /// How it is held there, as the game numbers placement frames: 1 the right hand in combat, 3
    /// the left hand, 6 a shield, and so on.
    pub placement: u32,
    pub setup: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subpalettes: Vec<Subpalette>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<TextureChange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartChange>,
    /// Its scale, when it is not 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// How translucent it is drawn, when it is at all: above 0, at most 1 (unseen).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translucency: Option<f64>,
    pub name: String,
}

/// A range of the palette replaced: `offset` and `length` as the object description's wire bytes
/// write them, in eights of entries (a length of 0 is 256 eights).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subpalette {
    pub id: u32,
    pub offset: u8,
    pub length: u8,
}

/// A texture of one part replaced by another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextureChange {
    pub part: u8,
    pub old: u32,
    pub new: u32,
}

/// A part's model replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartChange {
    pub part: u8,
    pub id: u32,
}

/// Every `type` of the phase messages.
pub const TYPES: &[&str] = &[
    "phase.view",
    "phase.watched",
    "phase.state",
    "phase.look",
    "phase.details",
    "phase.held",
    "phase.gone",
    "phase.say",
];

/// A phase message as it was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub message: PhaseMessage,
    /// What was wrong with the first of its entries left out, when any was.
    pub left_out: Option<&'static str>,
}

impl PhaseMessage {
    /// Reads one frame ([`PhaseMessage::read`]), saying nothing of the entries left out.
    ///
    /// # Errors
    /// As [`PhaseMessage::read`].
    pub fn from_json(text: &str) -> Result<Self, WireError> {
        Self::read(text).map(|r| r.message)
    }

    /// Reads one frame. An entry (a state, a look, a character's details or what it holds) out of
    /// its bounds is left out, and the rest of the message stands.
    ///
    /// # Errors
    /// [`WireError::Unknown`] for a type that is not one of the phase messages,
    /// [`WireError::Malformed`] for anything else that is not one of them, a message with no entry
    /// left among them.
    pub fn read(text: &str) -> Result<Read, WireError> {
        if text.len() > MAX_MESSAGE_BYTES {
            return Err(WireError::Malformed("longer than the limit".into()));
        }
        let kind = type_of(text).map_err(|e| WireError::Malformed(e.to_string()))?;
        if !TYPES.contains(&kind.as_ref()) {
            return Err(WireError::Unknown(kind.into_owned()));
        }
        let mut message: Self = serde_json::from_str(text)
            .map_err(|e| WireError::Malformed(format!("{kind}: {}", unlike(&e))))?;
        let left_out = message
            .check()
            .map_err(|why| WireError::Malformed(format!("{kind}: {why}")))?;
        Ok(Read { message, left_out })
    }

    /// Writes one frame.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| String::from("{}"))
    }

    /// The message's `type`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::View { .. } => "phase.view",
            Self::Watched { .. } => "phase.watched",
            Self::State { .. } => "phase.state",
            Self::Look { .. } => "phase.look",
            Self::Details { .. } => "phase.details",
            Self::Held { .. } => "phase.held",
            Self::Gone { .. } => "phase.gone",
            Self::Say { .. } => "phase.say",
        }
    }

    /// Whether only the hub sends it.
    #[must_use]
    pub fn hub_only(&self) -> bool {
        matches!(self, Self::Watched { .. })
    }

    /// Whether only a world sends it.
    #[must_use]
    pub fn world_only(&self) -> bool {
        matches!(self, Self::View { .. })
    }

    /// The characters it speaks for: each must be the sending world's own when a world sends it.
    #[must_use]
    pub fn characters(&self) -> Vec<&Address> {
        match self {
            Self::View { .. } | Self::Watched { .. } => Vec::new(),
            Self::State { states } => states.iter().map(|s| &s.who).collect(),
            Self::Look { looks } => looks.iter().map(|l| &l.who).collect(),
            Self::Details { details } => details.iter().map(|d| &d.who).collect(),
            Self::Held { held } => held.iter().map(|h| &h.who).collect(),
            Self::Gone { who } => who.iter().collect(),
            Self::Say { who, .. } => vec![who],
        }
    }

    /// The checks serde does not make. The entries out of their bounds are left out: what was
    /// wrong with the first, when any was.
    fn check(&mut self) -> Result<Option<&'static str>, &'static str> {
        match self {
            Self::View {
                blocks, blocked, ..
            } => {
                check_blocks(blocks)?;
                check_worlds(blocked)?;
                Ok(None)
            }
            Self::Watched { blocks, worlds } => {
                check_blocks(blocks)?;
                check_worlds(worlds)?;
                Ok(None)
            }
            Self::State { states } => {
                entries(states.len())?;
                once(states.iter().map(|s| &s.who))?;
                sound(states, PhaseState::check)
            }
            Self::Look { looks } => {
                entries(looks.len())?;
                once(looks.iter().map(|l| &l.who))?;
                sound(looks, Look::check)
            }
            Self::Details { details } => {
                entries(details.len())?;
                once(details.iter().map(|d| &d.who))?;
                sound(details, Details::check)
            }
            Self::Held { held } => {
                entries(held.len())?;
                once(held.iter().map(|h| &h.who))?;
                sound(held, Held::check)
            }
            Self::Gone { who } => {
                entries(who.len())?;
                if who.iter().any(Address::is_channel) {
                    return Err("a character, never a channel");
                }
                once(who.iter())?;
                Ok(None)
            }
            Self::Say { who, text, .. } => {
                if who.is_channel() {
                    return Err("a character, never a channel");
                }
                if !(1..=MAX_SAY_CHARS).contains(&text.chars().count()) {
                    return Err("a line empty, or longer than a line holds");
                }
                Ok(None)
            }
        }
    }

    /// `states` in as few `phase.state` messages as fit, each within a frame and
    /// [`MAX_ENTRIES`], in order.
    #[must_use]
    pub fn states(states: Vec<PhaseState>) -> Vec<Self> {
        pack(states, |states| Self::State { states })
    }

    /// `looks` in as few `phase.look` messages as fit, as [`PhaseMessage::states`].
    #[must_use]
    pub fn looks(looks: Vec<Look>) -> Vec<Self> {
        pack(looks, |looks| Self::Look { looks })
    }

    /// `details` in as few `phase.details` messages as fit, as [`PhaseMessage::states`].
    #[must_use]
    pub fn details(details: Vec<Details>) -> Vec<Self> {
        pack(details, |details| Self::Details { details })
    }

    /// `held` in as few `phase.held` messages as fit, as [`PhaseMessage::states`].
    #[must_use]
    pub fn held(held: Vec<Held>) -> Vec<Self> {
        pack(held, |held| Self::Held { held })
    }

    /// `who` in as few `phase.gone` messages as fit, as [`PhaseMessage::states`].
    #[must_use]
    pub fn gone(who: Vec<Address>) -> Vec<Self> {
        pack(who, |who| Self::Gone { who })
    }
}

impl PhaseState {
    /// The block the character stands in.
    #[must_use]
    pub fn block(&self) -> u16 {
        block_of(self.cell)
    }

    /// The state with its numbers as they go on the link: a place and a jump to the millimeter, a
    /// heading to a hundredth of a degree, speeds to four places, intensities and volumes to
    /// three. Finer than that nobody sees, and every digit is sent to every world that watches.
    #[must_use]
    pub fn rounded(mut self) -> Self {
        for v in [&mut self.x, &mut self.y, &mut self.z] {
            *v = round(*v, 3);
        }
        self.heading = round(self.heading, 2);
        if self.heading >= 360.0 {
            self.heading = 0.0;
        }
        let m = &mut self.motion;
        let speeds = [&mut m.forward_speed, &mut m.side_speed, &mut m.turn_speed];
        let begun = self.actions.iter_mut().map(|a| &mut a.speed);
        for v in speeds.into_iter().chain(begun).flatten() {
            *v = round(*v, 4);
        }
        let effects = self.effects.iter_mut().map(|e| &mut e.intensity);
        let sounds = self.sounds.iter_mut().map(|s| &mut s.volume);
        for v in effects.chain(sounds).flatten() {
            *v = round(*v, 3);
        }
        for v in self.jump.iter_mut().flatten() {
            *v = round(*v, 3);
        }
        self
    }

    /// Whether it is within its bounds, as a state must be to go on the link.
    ///
    /// # Errors
    /// What is out of its bounds.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.who.is_channel() {
            return Err("a character, never a channel");
        }
        if !is_cell(self.cell) {
            return Err("a cell the game does not number");
        }
        if ![self.x, self.y, self.z]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= MAX_COORDINATE)
        {
            return Err("a coordinate out of its bounds");
        }
        if !(self.heading.is_finite() && (0.0..360.0).contains(&self.heading)) {
            return Err("a heading out of its bounds");
        }
        self.motion.check()?;
        if self.actions.len() > MAX_ACTIONS {
            return Err("more actions than a state holds");
        }
        for a in &self.actions {
            command(a.command)?;
            speed(a.speed)?;
        }
        if self.effects.len() > MAX_EFFECTS {
            return Err("more effects than a state holds");
        }
        for e in &self.effects {
            if e.script == 0 {
                return Err("an effect of 0");
            }
            intensity(e.intensity)?;
        }
        if self.sounds.len() > MAX_SOUNDS {
            return Err("more sounds than a state holds");
        }
        for s in &self.sounds {
            if s.sound == 0 {
                return Err("a sound of 0");
            }
            intensity(s.volume)?;
        }
        if let Some(j) = self.jump {
            if !j.iter().all(|v| v.is_finite() && v.abs() <= MAX_JUMP_SPEED) {
                return Err("a jump's velocity out of its bounds");
            }
        }
        if !(self.age.is_finite() && (0.0..=MAX_AGE_SECS).contains(&self.age)) {
            return Err("an age out of its bounds");
        }
        Ok(())
    }

    /// Whether it begins anything: an action, an effect, a sound or a jump.
    #[must_use]
    pub fn begins(&self) -> bool {
        !self.actions.is_empty()
            || !self.effects.is_empty()
            || !self.sounds.is_empty()
            || self.jump.is_some()
    }

    /// The same state beginning nothing: where the character stands and how it moves, for a
    /// world that is handed it after the moment its actions, effects, sounds and jump began.
    #[must_use]
    pub fn settled(&self) -> Self {
        Self {
            actions: Vec::new(),
            effects: Vec::new(),
            sounds: Vec::new(),
            jump: None,
            ..self.clone()
        }
    }

    /// Takes in what `earlier`, a state of the same character this one replaces before it was
    /// sent, began: its actions, effects and sounds before this one's, the latest kept within the
    /// bounds, and its jump when this one begins none and is still in the air (a jump that landed
    /// again is over).
    pub fn take_in(&mut self, earlier: Self) {
        fn latest<T>(mut before: Vec<T>, after: Vec<T>, most: usize) -> Vec<T> {
            before.extend(after);
            let over = before.len().saturating_sub(most);
            before.drain(..over);
            before
        }
        self.actions = latest(
            earlier.actions,
            std::mem::take(&mut self.actions),
            MAX_ACTIONS,
        );
        self.effects = latest(
            earlier.effects,
            std::mem::take(&mut self.effects),
            MAX_EFFECTS,
        );
        self.sounds = latest(earlier.sounds, std::mem::take(&mut self.sounds), MAX_SOUNDS);
        if self.jump.is_none() && !self.grounded {
            self.jump = earlier.jump;
        }
    }
}

fn intensity(v: Option<f64>) -> Result<(), &'static str> {
    match v {
        Some(v) if !(v.is_finite() && v.abs() <= MAX_INTENSITY) => {
            Err("an intensity or a volume out of its bounds")
        }
        _ => Ok(()),
    }
}

impl Motion {
    fn check(&self) -> Result<(), &'static str> {
        command(self.stance)?;
        for c in [self.forward, self.side, self.turn].into_iter().flatten() {
            command(c)?;
        }
        for s in [self.forward_speed, self.side_speed, self.turn_speed] {
            speed(s)?;
        }
        Ok(())
    }
}

impl Look {
    /// Whether it is within its bounds, as a look must be to go on the link.
    ///
    /// # Errors
    /// What is out of its bounds.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.who.is_channel() {
            return Err("a character, never a channel");
        }
        let of = |id: u32, k: u32| {
            if kind::is(id, k) {
                Ok(())
            } else {
                Err("an id of another kind than its field names")
            }
        };
        of(self.setup, kind::SETUP)?;
        of(self.motion_table, kind::MOTION_TABLE)?;
        if let Some(id) = self.sound_table {
            of(id, kind::SOUND_TABLE)?;
        }
        if let Some(id) = self.effect_table {
            of(id, kind::EFFECT_TABLE)?;
        }
        if let Some(id) = self.palette {
            of(id, kind::PALETTE)?;
        }
        if self.subpalettes.len() > MAX_SUBPALETTES
            || self.textures.len() > MAX_TEXTURES
            || self.parts.len() > MAX_PARTS
        {
            return Err("more changes than a look holds");
        }
        for p in &self.subpalettes {
            of(p.id, kind::PALETTE)?;
        }
        for t in &self.textures {
            of(t.old, kind::TEXTURE)?;
            of(t.new, kind::TEXTURE)?;
        }
        for p in &self.parts {
            of(p.id, kind::MODEL)?;
        }
        if let Some(s) = self.scale {
            if !(s.is_finite() && (SCALE.0..=SCALE.1).contains(&s)) {
                return Err("a scale out of its bounds");
            }
        }
        Ok(())
    }
}

impl Details {
    /// Whether they are within their bounds, as details must be to go on the link.
    ///
    /// # Errors
    /// What is out of its bounds.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.who.is_channel() {
            return Err("a character, never a channel");
        }
        if self
            .level
            .is_some_and(|l| !(1..=directory::MAX_LEVEL).contains(&l))
        {
            return Err("a level out of its bounds");
        }
        if self
            .heritage
            .is_some_and(|h| !(1..=directory::MAX_HERITAGE).contains(&h))
        {
            return Err("a heritage group the game does not number");
        }
        if self.gender.is_some_and(|g| !(1..=2).contains(&g)) {
            return Err("a gender the game does not number");
        }
        if self
            .title
            .as_deref()
            .is_some_and(|t| !directory::is_shown_text(t, directory::MAX_TITLE_CHARS))
        {
            return Err("a title empty, too long, or holding what text may not");
        }
        if self.face.is_some_and(|f| !f.is_within_bounds()) {
            return Err("a face whose ids are not of their kinds");
        }
        Ok(())
    }
}

impl Held {
    /// Whether it is within its bounds, as held items must be to go on the link.
    ///
    /// # Errors
    /// What is out of its bounds.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.who.is_channel() {
            return Err("a character, never a channel");
        }
        if self.items.len() > MAX_HELD {
            return Err("more items than a character holds");
        }
        let mut places = std::collections::BTreeSet::new();
        for item in &self.items {
            item.check()?;
            if !places.insert(item.location) {
                return Err("two items held in one place");
            }
        }
        Ok(())
    }
}

impl HeldItem {
    fn check(&self) -> Result<(), &'static str> {
        let of = |id: u32, k: u32| {
            if kind::is(id, k) {
                Ok(())
            } else {
                Err("an id of another kind than its field names")
            }
        };
        if !HELD_LOCATIONS.contains(&self.location) {
            return Err("a place to hold an item the game does not number");
        }
        if self.placement > MAX_PLACEMENT {
            return Err("a placement out of its bounds");
        }
        of(self.setup, kind::SETUP)?;
        if let Some(id) = self.palette {
            of(id, kind::PALETTE)?;
        }
        if self.subpalettes.len() > MAX_HELD_SUBPALETTES
            || self.textures.len() > MAX_HELD_TEXTURES
            || self.parts.len() > MAX_HELD_PARTS
        {
            return Err("more changes than a held item holds");
        }
        for p in &self.subpalettes {
            of(p.id, kind::PALETTE)?;
        }
        for t in &self.textures {
            of(t.old, kind::TEXTURE)?;
            of(t.new, kind::TEXTURE)?;
        }
        for p in &self.parts {
            of(p.id, kind::MODEL)?;
        }
        if let Some(s) = self.scale {
            if !(s.is_finite() && (SCALE.0..=SCALE.1).contains(&s)) {
                return Err("a scale out of its bounds");
            }
        }
        if let Some(t) = self.translucency {
            if !(t.is_finite() && t > 0.0 && t <= 1.0) {
                return Err("a translucency out of its bounds");
            }
        }
        if !directory::is_shown_text(&self.name, MAX_HELD_NAME_CHARS) {
            return Err("a name empty, too long, or holding what text may not");
        }
        Ok(())
    }
}

/// `v` to `places` after the point.
fn round(v: f64, places: i32) -> f64 {
    let unit = 10f64.powi(places);
    let r = (v * unit).round() / unit;
    if r.is_finite() {
        r
    } else {
        v
    }
}

/// Leaves out the entries `check` finds out of their bounds: what was wrong with the first, when
/// any was; an error when none is left.
fn sound<T>(
    entries: &mut Vec<T>,
    check: impl Fn(&T) -> Result<(), &'static str>,
) -> Result<Option<&'static str>, &'static str> {
    let mut wrong = None;
    entries.retain(|e| match check(e) {
        Ok(()) => true,
        Err(why) => {
            wrong.get_or_insert(why);
            false
        }
    });
    match wrong {
        Some(why) if entries.is_empty() => Err(why),
        wrong => Ok(wrong),
    }
}

/// Worlds a message names (kept apart from its own, or phasing with it).
fn check_worlds(worlds: &[String]) -> Result<(), &'static str> {
    if worlds.len() > MAX_BLOCKED {
        return Err("more worlds than a message names");
    }
    let mut seen = std::collections::BTreeSet::new();
    for w in worlds {
        if !is_network_slug(w) {
            return Err("a world that is no network slug");
        }
        if !seen.insert(w.as_str()) {
            return Err("a world twice");
        }
    }
    Ok(())
}

fn check_blocks(blocks: &[u16]) -> Result<(), &'static str> {
    if blocks.len() > MAX_BLOCKS {
        return Err("more blocks than a view holds");
    }
    let mut seen = std::collections::BTreeSet::new();
    if blocks.iter().all(|b| seen.insert(*b)) {
        Ok(())
    } else {
        Err("a block twice")
    }
}

fn entries(n: usize) -> Result<(), &'static str> {
    if (1..=MAX_ENTRIES).contains(&n) {
        Ok(())
    } else {
        Err("none, or more than a message holds")
    }
}

fn once<'a>(who: impl Iterator<Item = &'a Address>) -> Result<(), &'static str> {
    let mut seen = std::collections::BTreeSet::new();
    if who.into_iter().all(|a| seen.insert(a.key())) {
        Ok(())
    } else {
        Err("a character twice")
    }
}

fn command(c: u32) -> Result<(), &'static str> {
    if c == 0 {
        Err("a command of 0")
    } else {
        Ok(())
    }
}

fn speed(s: Option<f64>) -> Result<(), &'static str> {
    match s {
        Some(v) if !(v.is_finite() && v.abs() <= MAX_SPEED) => Err("a speed out of its bounds"),
        _ => Ok(()),
    }
}

/// How full a message of entries is (states, looks, details, held items or characters gone): it
/// takes one more while it holds fewer than [`MAX_ENTRIES`] and stays within a frame
/// ([`MAX_MESSAGE_BYTES`]). Each entry is measured once, however many the message holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Filling {
    entries: usize,
    bytes: usize,
}

/// More than a message's own text takes around its entries: its type, its list's name and the
/// brackets.
const ENVELOPE: usize = 64;

impl Filling {
    /// Puts `entry` in, when there is room for it; false, and nothing put in, when there is none.
    pub fn add<T: Serialize>(&mut self, entry: &T) -> bool {
        // The comma before the next one counts with each.
        let bytes = self.bytes + json_len(entry) + 1;
        if self.entries >= MAX_ENTRIES || ENVELOPE + bytes > MAX_MESSAGE_BYTES {
            return false;
        }
        self.entries += 1;
        self.bytes = bytes;
        true
    }

    /// How long the message is written, at most.
    #[must_use]
    pub fn bytes(&self) -> usize {
        ENVELOPE + self.bytes
    }
}

/// How long `value` is written as JSON, without writing it anywhere.
fn json_len<T: Serialize>(value: &T) -> usize {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    // One that cannot be written fits no frame.
    serde_json::to_writer(&mut count, value).map_or(MAX_MESSAGE_BYTES, |()| count.0)
}

/// Packs `items` into messages made by `make`, each as full as [`Filling`] lets it be, in order.
/// An item too long for a frame of its own is left out (the bounds keep every one within a frame).
fn pack<T: Serialize>(items: Vec<T>, make: impl Fn(Vec<T>) -> PhaseMessage) -> Vec<PhaseMessage> {
    let mut out = Vec::new();
    let mut batch: Vec<T> = Vec::new();
    let mut filling = Filling::default();
    for item in items {
        if !filling.add(&item) {
            if !batch.is_empty() {
                out.push(make(std::mem::take(&mut batch)));
            }
            filling = Filling::default();
            if !filling.add(&item) {
                continue;
            }
        }
        batch.push(item);
    }
    if !batch.is_empty() {
        out.push(make(batch));
    }
    out
}

/// Why `e` read no message, repeating nothing of the message itself: a reader's log may hold it.
fn unlike(e: &serde_json::Error) -> String {
    let why = e.to_string();
    if e.is_data() && why.starts_with("missing field") {
        why
    } else if e.is_data() {
        format!(
            "a field of another type than its own, by byte {}",
            e.column()
        )
    } else {
        format!("not whole, by byte {}", e.column())
    }
}

/// The `type` of the message `text`, without taking in the rest of it.
fn type_of(text: &str) -> Result<std::borrow::Cow<'_, str>, serde_json::Error> {
    #[derive(Deserialize)]
    struct Typed<'a> {
        #[serde(borrow, rename = "type")]
        kind: std::borrow::Cow<'a, str>,
    }
    serde_json::from_str::<Typed>(text).map(|t| t.kind)
}

/// Whether `text` is one of the phase messages by its `type`, without taking in the rest of it: a
/// frame that is none of them, or no message at all, is not.
#[must_use]
pub fn is_phase(text: &str) -> bool {
    type_of(text).is_ok_and(|kind| TYPES.contains(&kind.as_ref()))
}

/// The block a cell is in: the high half of its number.
#[must_use]
pub fn block_of(cell: u32) -> u16 {
    #[allow(clippy::cast_possible_truncation)]
    let b = (cell >> 16) as u16;
    b
}

/// Whether `cell` is a cell the game numbers: within its block, an outdoor cell (`0x0001` to
/// `0x0040`) or an indoor one (`0x0100` to `0xFFFD`).
#[must_use]
pub fn is_cell(cell: u32) -> bool {
    let low = cell & 0xFFFF;
    (0x0001..=0x0040).contains(&low) || (0x0100..=0xFFFD).contains(&low)
}

/// Whether `cell` is outdoors.
#[must_use]
pub fn is_outdoors(cell: u32) -> bool {
    (0x0001..=0x0040).contains(&(cell & 0xFFFF))
}

/// The blocks a character standing in `cell` can see: its own block and the eight around it,
/// within the map; or, for a cell that sees nothing outdoors (`sees_outdoors` false: a dungeon),
/// its own block alone.
#[must_use]
pub fn blocks_in_sight(cell: u32, sees_outdoors: bool) -> Vec<u16> {
    let block = block_of(cell);
    if !sees_outdoors {
        return vec![block];
    }
    let (bx, by) = (i32::from(block >> 8), i32::from(block & 0xFF));
    let mut out = Vec::with_capacity(9);
    for dx in -1..=1 {
        for dy in -1..=1 {
            let (x, y) = (bx + dx, by + dy);
            if (0..=0xFF).contains(&x) && (0..=0xFF).contains(&y) {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                out.push(((x as u16) << 8) | y as u16);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec: link messages: phasing: when a state goes: a moving character's place goes once a
    /// second outdoors, and twice a second in a building or a dungeon.
    #[test]
    fn a_moving_characters_place_goes_twice_as_often_indoors() {
        assert_eq!(moving_every_secs(0xA9B4_0019), MOVING_EVERY_SECS);
        assert_eq!(moving_every_secs(0xA9B4_0150), MOVING_EVERY_SECS_INDOORS);
        const { assert!(MOVING_EVERY_SECS_INDOORS * 2.0 <= MOVING_EVERY_SECS) };
    }
    use crate::{DirectoryMessage, Message, ReachMessage};

    fn a(s: &str) -> Address {
        Address::parse(s).expect("an address")
    }

    fn malformed(text: &str) -> bool {
        matches!(PhaseMessage::from_json(text), Err(WireError::Malformed(_)))
    }

    fn state(who: &str) -> PhaseState {
        PhaseState {
            who: a(who),
            cell: 0xA9B4_0019,
            x: 84.25,
            y: 12.5,
            z: 94.0,
            heading: 270.0,
            motion: Motion {
                forward: Some(0x4400_0007),
                forward_speed: Some(2.9),
                ..Motion::standing()
            },
            grounded: true,
            actions: Vec::new(),
            effects: Vec::new(),
            sounds: Vec::new(),
            jump: None,
            age: 0.0,
        }
    }

    fn look(who: &str) -> Look {
        Look {
            who: a(who),
            setup: 0x0200_0001,
            motion_table: 0x0900_0001,
            sound_table: Some(0x2000_0001),
            effect_table: Some(0x3400_0004),
            palette: Some(0x0400_007E),
            subpalettes: vec![Subpalette {
                id: 0x0400_02BD,
                offset: 0x18,
                length: 0x08,
            }],
            textures: vec![TextureChange {
                part: 16,
                old: 0x0500_0CAD,
                new: 0x0500_0CB2,
            }],
            parts: vec![PartChange {
                part: 16,
                id: 0x0100_0E5C,
            }],
            scale: None,
        }
    }

    fn details(who: &str) -> Details {
        Details {
            who: a(who),
            level: Some(126),
            heritage: Some(1),
            gender: Some(2),
            title: Some("the Bloodletter".into()),
            face: None,
        }
    }

    /// A woman's face: her eyes, nose and mouth, and the palettes of her eyes, hair and skin.
    fn face() -> Face {
        Face {
            eyes_texture: 0x0500_106C,
            nose_texture: 0x0500_1080,
            mouth_texture: 0x0500_10B5,
            eyes_palette: 0x0400_04AE,
            hair_palette: 0x0400_1FD8,
            skin_palette: 0x0400_02BA,
        }
    }

    /// The largest look the bounds allow.
    fn largest_look() -> Look {
        let max = 0x00FF_FFFF;
        Look {
            who: a(&format!(
                "{}@{}",
                "Abcdefghijklmnopqrstuvwxyzabcdef", "abcdefghijkl"
            )),
            setup: 0x0200_0000 | max,
            motion_table: 0x0900_0000 | max,
            sound_table: Some(0x2000_0000 | max),
            effect_table: Some(0x3400_0000 | max),
            palette: Some(0x0400_0000 | max),
            subpalettes: vec![
                Subpalette {
                    id: 0x0400_0000 | max,
                    offset: 255,
                    length: 255,
                };
                MAX_SUBPALETTES
            ],
            textures: vec![
                TextureChange {
                    part: 255,
                    old: 0x0500_0000 | max,
                    new: 0x0500_0000 | max,
                };
                MAX_TEXTURES
            ],
            parts: vec![
                PartChange {
                    part: 255,
                    id: 0x0100_0000 | max,
                };
                MAX_PARTS
            ],
            scale: Some(1.234_567_890_123_456_7),
        }
    }

    /// Spec: link messages: phasing: every phase message round-trips through its JSON form.
    #[test]
    fn every_phase_message_round_trips_through_its_json() {
        let all = [
            PhaseMessage::View {
                blocks: vec![0xA9B4, 0xA9B5],
                blocked: Vec::new(),
                off: false,
            },
            PhaseMessage::View {
                blocks: Vec::new(),
                blocked: vec!["coldeve".into()],
                off: true,
            },
            PhaseMessage::Watched {
                blocks: vec![0xA9B4],
                worlds: Vec::new(),
            },
            PhaseMessage::Watched {
                blocks: Vec::new(),
                worlds: vec!["coldeve".into(), "frost".into()],
            },
            PhaseMessage::State {
                states: vec![state("Ann@frost"), {
                    let mut s = state("Sir Bob@frost");
                    s.actions = vec![Action {
                        command: 0x1300_0087,
                        speed: None,
                    }];
                    s
                }],
            },
            PhaseMessage::Look {
                looks: vec![look("Ann@frost")],
            },
            PhaseMessage::Gone {
                who: vec![a("Ann@frost"), a("Sir Bob@frost")],
            },
            PhaseMessage::Details {
                details: vec![details("Ann@frost")],
            },
            PhaseMessage::Held {
                held: vec![Held {
                    who: a("Ann@frost"),
                    items: vec![staff()],
                }],
            },
            PhaseMessage::Say {
                who: a("Ann@frost"),
                how: Speech::Say,
                text: "evening all".into(),
            },
        ];
        for m in all {
            let json = m.to_json();
            assert!(
                json.contains(&format!("\"type\":\"{}\"", m.kind())),
                "{json}"
            );
            assert_eq!(PhaseMessage::from_json(&json), Ok(m), "{json}");
        }
        assert_eq!(
            PhaseMessage::Gone {
                who: vec![a("Ann@frost")]
            }
            .to_json(),
            r#"{"type":"phase.gone","who":["Ann@frost"]}"#
        );
        assert_eq!(
            PhaseMessage::State {
                states: vec![PhaseState {
                    motion: Motion::standing(),
                    ..state("Ann@frost")
                }]
            }
            .to_json(),
            r#"{"type":"phase.state","states":[{"who":"Ann@frost","cell":2847146009,"x":84.25,"y":12.5,"z":94.0,"heading":270.0,"motion":{"stance":2147483709},"grounded":true}]}"#
        );
    }

    /// Spec: link messages: phasing: a reader that knows only the other link messages skips a phase message as a
    /// type it does not know, and the phase messages' reader skips theirs.
    #[test]
    fn a_reader_without_phasing_skips_its_messages() {
        let frame = PhaseMessage::Gone {
            who: vec![a("Ann@frost")],
        }
        .to_json();
        let unknown = WireError::Unknown("phase.gone".into());
        assert_eq!(Message::from_json(&frame), Err(unknown.clone()));
        assert_eq!(DirectoryMessage::from_json(&frame), Err(unknown.clone()));
        assert_eq!(ReachMessage::from_json(&frame), Err(unknown));
        assert_eq!(
            PhaseMessage::from_json(r#"{"type":"tell.result","id":"t1","outcome":"offline"}"#),
            Err(WireError::Unknown("tell.result".into()))
        );
    }

    /// Spec: link messages: phasing: an entry out of its bounds (a state, a look, a character's
    /// details or what it holds) is left out, the reader told why, and the rest of its message
    /// stands; a message with no entry left is malformed.
    #[test]
    fn an_entry_out_of_its_bounds_is_left_out_and_the_rest_stand() {
        let far = PhaseState {
            x: 2.0 * MAX_COORDINATE,
            ..state("Bob@frost")
        };
        let huge = Look {
            scale: Some(1_000.0),
            ..look("Bob@frost")
        };
        let ageless = Details {
            level: Some(directory::MAX_LEVEL + 1),
            ..details("Bob@frost")
        };
        let laden = |who: &str, n: usize| Held {
            who: a(who),
            items: vec![staff(); n],
        };
        let cases = [
            (
                PhaseMessage::State {
                    states: vec![state("Ann@frost"), far.clone(), state("Cy@frost")],
                },
                PhaseMessage::State { states: vec![far] },
            ),
            (
                PhaseMessage::Look {
                    looks: vec![look("Ann@frost"), huge.clone(), look("Cy@frost")],
                },
                PhaseMessage::Look { looks: vec![huge] },
            ),
            (
                PhaseMessage::Details {
                    details: vec![details("Ann@frost"), ageless.clone(), details("Cy@frost")],
                },
                PhaseMessage::Details {
                    details: vec![ageless],
                },
            ),
            (
                PhaseMessage::Held {
                    held: vec![
                        laden("Ann@frost", 1),
                        laden("Bob@frost", 2),
                        laden("Cy@frost", 0),
                    ],
                },
                PhaseMessage::Held {
                    held: vec![laden("Bob@frost", 2)],
                },
            ),
        ];
        for (some, none) in cases {
            let read = PhaseMessage::read(&some.to_json()).expect("the rest stand");
            let left: Vec<String> = read
                .message
                .characters()
                .iter()
                .map(ToString::to_string)
                .collect();
            assert_eq!(left, ["Ann@frost", "Cy@frost"], "{}", some.kind());
            assert!(read.left_out.is_some(), "{}", some.kind());
            assert!(malformed(&none.to_json()), "{}", none.kind());
        }
        let whole = PhaseMessage::State {
            states: vec![state("Ann@frost")],
        };
        let read = PhaseMessage::read(&whole.to_json()).expect("a message");
        assert_eq!(read.left_out, None);
    }

    /// Spec: link messages: phasing: a view says that its world phases no more only when it does, and what is
    /// watched names worlds only when there are any, so that a hub and a world that predate either
    /// read what they always did.
    #[test]
    fn a_view_that_ends_and_the_worlds_seen_are_written_only_when_there_are_any() {
        let view = |off| PhaseMessage::View {
            blocks: vec![7],
            blocked: Vec::new(),
            off,
        };
        assert_eq!(
            view(false).to_json(),
            r#"{"type":"phase.view","blocks":[7]}"#
        );
        assert_eq!(
            view(true).to_json(),
            r#"{"type":"phase.view","blocks":[7],"off":true}"#
        );
        assert_eq!(
            PhaseMessage::from_json(r#"{"type":"phase.watched","blocks":[7]}"#),
            Ok(PhaseMessage::Watched {
                blocks: vec![7],
                worlds: Vec::new()
            })
        );
        for worlds in [r#"["Cold Eve"]"#, r#"["frost","frost"]"#] {
            assert!(malformed(&format!(
                r#"{{"type":"phase.watched","blocks":[7],"worlds":{worlds}}}"#
            )));
        }
    }

    /// Spec: link messages: phasing: a state's numbers go on the link rounded, a place and a jump to the
    /// millimeter and a heading to a hundredth of a degree, and one just short of a full turn is
    /// north.
    #[test]
    fn a_states_numbers_are_rounded_to_what_can_be_seen() {
        let s = PhaseState {
            x: 84.123_456_789,
            y: f64::from(12.3_f32),
            z: -0.000_1,
            heading: 359.998,
            motion: Motion {
                forward: Some(0x4400_0007),
                forward_speed: Some(f64::from(2.85_f32)),
                turn: Some(0x6500_000D),
                turn_speed: Some(1.5),
                ..Motion::standing()
            },
            actions: vec![Action {
                command: 0x1300_0087,
                speed: Some(1.234_56),
            }],
            effects: vec![Effect {
                script: 5,
                intensity: Some(0.123_456),
            }],
            sounds: vec![Sound {
                sound: 9,
                volume: Some(0.5),
            }],
            jump: Some([1.000_4, -2.000_6, 9.999_9]),
            ..state("Ann@frost")
        }
        .rounded();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(
            near(s.x, 84.123) && near(s.y, 12.3) && near(s.z, 0.0),
            "{s:?}"
        );
        assert!(near(s.heading, 0.0), "{}", s.heading);
        assert_eq!(s.motion.forward_speed, Some(2.85));
        assert_eq!(s.motion.turn_speed, Some(1.5));
        assert_eq!(s.actions[0].speed, Some(1.2346));
        assert_eq!(s.effects[0].intensity, Some(0.123));
        assert_eq!(s.sounds[0].volume, Some(0.5));
        assert_eq!(s.jump, Some([1.0, -2.001, 10.0]));
        assert_eq!(s.check(), Ok(()));
    }

    /// Spec: link messages: phasing: why a message was not read says nothing of what the message said, so that
    /// a reader may write it in its log.
    #[test]
    fn why_a_message_was_not_read_repeats_nothing_of_it() {
        for text in [
            r#"{"type":"phase.say","who":"Ann@frost","how":"a secret","text":"a secret"}"#,
            r#"{"type":"phase.say","who":"Ann@frost","how":"say","text":["a secret"]}"#,
            r#"{"type":"phase.gone","who":"a secret"}"#,
            r#"{"type":"phase.say","who":"Ann@frost","text":"a secret"}"#,
        ] {
            let Err(WireError::Malformed(why)) = PhaseMessage::read(text) else {
                panic!("read: {text}");
            };
            assert!(!why.contains("secret"), "{why}");
            assert!(why.starts_with("phase."), "names the message's type: {why}");
        }
    }

    /// Spec: link messages: phasing: a jump whose character stands again by the time its state goes is over:
    /// the state that takes the jump's place says nothing of it.
    #[test]
    fn a_jump_that_has_landed_is_not_told() {
        let mut jumped = state("Ann@frost");
        jumped.grounded = false;
        jumped.jump = Some([0.0, 0.0, 4.0]);
        let mut landed = state("Ann@frost");
        landed.take_in(jumped.clone());
        assert_eq!(landed.jump, None);
        let mut aloft = state("Ann@frost");
        aloft.grounded = false;
        aloft.take_in(jumped.clone());
        assert_eq!(aloft.jump, jumped.jump, "one still in the air says it");
    }

    /// Spec: link messages: phasing: each field is held to its bounds, and a message whose only entry has one
    /// out of them is malformed.
    #[test]
    fn a_phase_message_out_of_its_bounds_is_malformed() {
        let st = |f: &str| format!(r#"{{"type":"phase.state","states":[{f}]}}"#);
        let good = r#"{"who":"Ann@frost","cell":2847146009,"x":1,"y":2,"z":3,"heading":0,"motion":{"stance":2147483709}}"#;
        assert!(!malformed(&st(good)));
        for bad in [
            good.replace("Ann@frost", "oldguard@channel"),
            good.replace("Ann@frost", "Ann"),
            // Cells 0x0041, 0x00C0, 0x0000 and 0xFFFE of their block.
            good.replace("2847146009", "2847146049"),
            good.replace("2847146009", "2847146176"),
            good.replace("2847146009", "2847145984"),
            good.replace("2847146009", "2847211518"),
            good.replace("\"x\":1", "\"x\":10001"),
            good.replace("\"z\":3", "\"z\":-10001"),
            good.replace("\"heading\":0", "\"heading\":360"),
            good.replace("\"heading\":0", "\"heading\":-1"),
            good.replace("2147483709}", "0}"),
            good.replace("2147483709}", "2147483709,\"forward_speed\":101}"),
            good.replace("2147483709}", "2147483709,\"turn\":0}"),
            good.replace("\"cell\":2847146009,", ""),
            good.replace(",\"motion\":{\"stance\":2147483709}", ""),
        ] {
            assert!(malformed(&st(&bad)), "{bad}");
        }
        assert!(malformed(&st(&[good, good].join(","))), "a character twice");
        assert!(malformed(r#"{"type":"phase.state","states":[]}"#));
        let many = vec![good; MAX_ENTRIES + 1].join(",");
        assert!(malformed(&st(&many)) || many.len() > MAX_MESSAGE_BYTES);
        let actions = [r#"{"command":318767239}"#; MAX_ACTIONS + 1].join(",");
        assert!(malformed(&st(
            &good.replace("}}", &format!("}},\"actions\":[{actions}]}}"))
        )));

        assert!(malformed(r#"{"type":"phase.view","blocks":[1,1]}"#));
        assert!(malformed(r#"{"type":"phase.view","blocks":[65536]}"#));
        assert!(malformed(r#"{"type":"phase.view","blocks":[-1]}"#));
        assert!(malformed(r#"{"type":"phase.view"}"#));
        assert!(malformed(
            r#"{"type":"phase.view","blocks":[],"blocked":["darktide"]}"#
        ));
        assert!(malformed(
            r#"{"type":"phase.view","blocks":[],"blocked":["coldeve","coldeve"]}"#
        ));
        assert!(malformed(r#"{"type":"phase.watched","blocks":[2,2]}"#));
        assert!(malformed(r#"{"type":"phase.gone","who":[]}"#));
        assert!(malformed(
            r#"{"type":"phase.gone","who":["oldguard@channel"]}"#
        ));
        assert!(malformed(
            r#"{"type":"phase.gone","who":["Ann@frost","ann@frost"]}"#
        ));

        let lk = |f: &str| {
            format!(
                r#"{{"type":"phase.look","looks":[{{"who":"Ann@frost","setup":33554433,"motion_table":150994945{f}}}]}}"#
            )
        };
        assert!(!malformed(&lk("")));
        for bad in [
            r#","sound_table":150994945"#,
            r#","palette":33554433"#,
            r#","subpalettes":[{"id":83886081,"offset":0,"length":0}]"#,
            r#","subpalettes":[{"id":67108865,"offset":256,"length":0}]"#,
            r#","textures":[{"part":0,"old":83886081,"new":16777217}]"#,
            r#","parts":[{"part":256,"id":16777217}]"#,
            r#","parts":[{"part":0,"id":16777216}]"#,
            r#","scale":0"#,
            r#","scale":101"#,
        ] {
            assert!(malformed(&lk(bad)), "{bad}");
        }
        assert!(malformed(
            r#"{"type":"phase.look","looks":[{"who":"Ann@frost","setup":150994945,"motion_table":150994945}]}"#
        ));
        assert!(
            PhaseMessage::from_json(&lk(r#","later":true"#)).is_ok(),
            "a field this version does not know is ignored"
        );
    }

    /// Spec: link messages: phasing: a state carries the effects and sounds its world played on the
    /// character and the jump it began, and a character's details what its world shares of it;
    /// each is left out when there is none, and reads back as written.
    #[test]
    fn effects_jumps_and_shared_details_round_trip() {
        let mut s = state("Ann@frost");
        s.effects = vec![
            Effect {
                script: 0x89,
                intensity: None,
            },
            Effect {
                script: 0x52,
                intensity: Some(0.5),
            },
        ];
        s.sounds = vec![Sound {
            sound: 0x5A,
            volume: Some(0.5),
        }];
        s.grounded = false;
        s.jump = Some([0.0, -3.25, 7.5]);
        let m = PhaseMessage::State { states: vec![s] };
        let json = m.to_json();
        assert!(
            json.contains(r#""grounded":false,"effects":[{"script":137},{"script":82,"intensity":0.5}],"sounds":[{"sound":90,"volume":0.5}],"jump":[0.0,-3.25,7.5]"#),
            "{json}"
        );
        assert_eq!(PhaseMessage::from_json(&json), Ok(m));

        let m = PhaseMessage::Details {
            details: vec![details("Ann@frost"), {
                let mut d = details("Bob@frost");
                d.level = None;
                d.title = None;
                d
            }],
        };
        let json = m.to_json();
        assert_eq!(
            json,
            r#"{"type":"phase.details","details":[{"who":"Ann@frost","level":126,"heritage":1,"gender":2,"title":"the Bloodletter"},{"who":"Bob@frost","heritage":1,"gender":2}]}"#
        );
        assert_eq!(PhaseMessage::from_json(&json), Ok(m));
        let bare = Details {
            who: a("Ann@frost"),
            level: None,
            heritage: None,
            gender: None,
            title: None,
            face: None,
        };
        assert_eq!(
            PhaseMessage::Details {
                details: vec![bare]
            }
            .to_json(),
            r#"{"type":"phase.details","details":[{"who":"Ann@frost"}]}"#,
            "a world that shares nothing of a character"
        );

        let json = PhaseMessage::State {
            states: vec![state("Ann@frost")],
        }
        .to_json();
        for field in ["effects", "sounds", "jump", "actions"] {
            assert!(!json.contains(field), "{field} left out: {json}");
        }
        assert!(
            json.contains(r#""grounded":true"#),
            "always written: {json}"
        );
        let earlier = r#"{"type":"phase.state","states":[{"who":"Ann@frost","cell":2847146009,"x":1,"y":2,"z":3,"heading":0,"motion":{"stance":2147483709}}]}"#;
        match PhaseMessage::from_json(earlier) {
            Ok(PhaseMessage::State { states }) => {
                assert!(states[0].grounded, "a state that leaves it out stands");
            }
            other => panic!("{other:?}"),
        }
    }

    /// Spec: link messages: phasing: a character's details carry its face, the textures of its eyes,
    /// nose and mouth and the palettes of its eyes, hair and skin, whole or not at all; details
    /// without one read as before, and a face missing an id or naming one of another kind is
    /// malformed.
    #[test]
    fn a_characters_face_goes_whole_in_its_details() {
        let m = PhaseMessage::Details {
            details: vec![Details {
                face: Some(face()),
                ..details("Ann@frost")
            }],
        };
        let json = m.to_json();
        assert!(
            json.contains(r#""face":{"eyes_texture":83890284,"nose_texture":83890304,"mouth_texture":83890357,"eyes_palette":67110062,"hair_palette":67117016,"skin_palette":67109562}"#),
            "{json}"
        );
        assert_eq!(PhaseMessage::from_json(&json), Ok(m));
        assert!(
            !PhaseMessage::Details {
                details: vec![details("Ann@frost")]
            }
            .to_json()
            .contains("face"),
            "no face, nothing written"
        );

        let with = |f: &str| {
            format!(
                r#"{{"type":"phase.details","details":[{{"who":"Ann@frost","face":{{{f}}}}}]}}"#
            )
        };
        let whole = r#""eyes_texture":83890284,"nose_texture":83890304,"mouth_texture":83890357,"eyes_palette":67110062,"hair_palette":67117016,"skin_palette":67109562"#;
        assert!(!malformed(&with(whole)));
        for bad in [
            whole.replace(r#","skin_palette":67109562"#, ""),
            whole.replace(r#""eyes_texture":83890284,"#, ""),
            whole.replace("83890304", "67110062"),
            whole.replace("67117016", "83890304"),
            whole.replace("83890357", "83886080"),
            whole.replace("67109562", "67108864"),
            whole.replace("67110062", "-1"),
        ] {
            assert!(malformed(&with(&bad)), "{bad}");
        }
        assert!(malformed(
            r#"{"type":"phase.details","details":[{"who":"Ann@frost","face":83890284}]}"#
        ));
    }

    /// Spec: link messages: phasing: a local line names its character, how it was said (aloud, as a
    /// text emote or as a soul emote) and its text, and nothing else is read as one.
    #[test]
    fn a_local_line_is_said_aloud_or_as_an_emote() {
        for (how, word) in [
            (Speech::Say, "say"),
            (Speech::Emote, "emote"),
            (Speech::SoulEmote, "soul_emote"),
        ] {
            let m = PhaseMessage::Say {
                who: a("Sir Bob@frost"),
                how,
                text: "waves".into(),
            };
            let json = m.to_json();
            assert_eq!(
                json,
                format!(
                    r#"{{"type":"phase.say","who":"Sir Bob@frost","how":"{word}","text":"waves"}}"#
                )
            );
            assert_eq!(PhaseMessage::from_json(&json), Ok(m.clone()));
            assert_eq!(m.characters(), vec![&a("Sir Bob@frost")]);
            assert!(!m.hub_only() && !m.world_only(), "either way");
        }
        let say = |f: &str| format!(r#"{{"type":"phase.say","who":"Ann@frost"{f}}}"#);
        assert!(!malformed(&say(r#","how":"say","text":"x""#)));
        assert!(!malformed(&say(&format!(
            r#","how":"say","text":"{}""#,
            "\u{1F409}".repeat(MAX_SAY_CHARS)
        ))));
        for bad in [
            String::new(),
            r#","how":"say""#.into(),
            r#","text":"evening all""#.into(),
            r#","how":"shout","text":"evening all""#.into(),
            r#","how":"say","text":"""#.into(),
            r#","how":"say","text":7"#.into(),
            format!(r#","how":"say","text":"{}""#, "x".repeat(MAX_SAY_CHARS + 1)),
        ] {
            assert!(malformed(&say(&bad)), "{bad}");
        }
        assert!(malformed(
            r#"{"type":"phase.say","who":"oldguard@channel","how":"say","text":"x"}"#
        ));
        assert!(malformed(
            r#"{"type":"phase.say","who":"Ann","how":"say","text":"x"}"#
        ));
    }

    /// Spec: link messages: phasing: each effect, sound, jump and shared detail is held to its
    /// bounds, and one out of them makes the whole message malformed.
    #[test]
    fn effects_jumps_and_shared_details_out_of_their_bounds_are_malformed() {
        let st = |f: &str| {
            format!(
                r#"{{"type":"phase.state","states":[{{"who":"Ann@frost","cell":2847146009,"x":1,"y":2,"z":3,"heading":0,"motion":{{"stance":2147483709}}{f}}}]}}"#
            )
        };
        let effects = |n: usize| {
            format!(
                r#","effects":[{}]"#,
                vec![r#"{"script":137,"intensity":1}"#; n].join(",")
            )
        };
        assert!(!malformed(&st(&effects(MAX_EFFECTS))));
        assert!(!malformed(&st(
            r#","effects":[{"script":137,"intensity":-100}]"#
        )));
        assert!(!malformed(&st(r#","jump":[-20,20,0],"grounded":false"#)));
        let sounds = |n: usize| {
            format!(
                r#","sounds":[{}]"#,
                vec![r#"{"sound":90,"volume":1}"#; n].join(",")
            )
        };
        assert!(!malformed(&st(&sounds(MAX_SOUNDS))));
        for bad in [
            effects(MAX_EFFECTS + 1),
            r#","effects":[{"script":0}]"#.into(),
            r#","effects":[{"script":-1}]"#.into(),
            r#","effects":[{"intensity":1}]"#.into(),
            r#","effects":[{"script":137,"intensity":100.5}]"#.into(),
            r#","effects":{"script":137}"#.into(),
            sounds(MAX_SOUNDS + 1),
            r#","sounds":[{"sound":0}]"#.into(),
            r#","sounds":[{"volume":1}]"#.into(),
            r#","sounds":[{"sound":90,"volume":-100.5}]"#.into(),
            r#","jump":[0,0,20.5]"#.into(),
            r#","jump":[-20.5,0,1]"#.into(),
            r#","jump":[0,0]"#.into(),
            r#","jump":[0,0,1,1]"#.into(),
            r#","jump":{"x":0,"y":0,"z":1}"#.into(),
            r#","grounded":1"#.into(),
            r#","grounded":"yes""#.into(),
        ] {
            assert!(malformed(&st(&bad)), "{bad}");
        }

        let lk =
            |f: &str| format!(r#"{{"type":"phase.details","details":[{{"who":"Ann@frost"{f}}}]}}"#);
        let longest = "x".repeat(directory::MAX_TITLE_CHARS);
        assert!(!malformed(&lk("")));
        assert!(!malformed(&lk(&format!(
            r#","level":100000,"heritage":13,"gender":1,"title":"{longest}""#
        ))));
        assert!(!malformed(&lk(r#","level":1,"heritage":1,"gender":2"#)));
        for bad in [
            r#","level":0"#.into(),
            r#","level":100001"#.into(),
            r#","heritage":0"#.into(),
            r#","heritage":14"#.into(),
            r#","gender":0"#.into(),
            r#","gender":3"#.into(),
            r#","title":"""#.into(),
            r#","title":" the Bloodletter""#.into(),
            r#","title":"the <Tell:1:Ann>""#.into(),
            r#","title":"the\u0007Bloodletter""#.into(),
            format!(r#","title":"{longest}x""#),
        ] {
            assert!(malformed(&lk(&bad)), "{bad}");
        }
        assert!(malformed(r#"{"type":"phase.details","details":[]}"#));
        assert!(malformed(
            r#"{"type":"phase.details","details":[{"who":"oldguard@channel"}]}"#
        ));
        assert!(malformed(
            r#"{"type":"phase.details","details":[{"who":"Ann@frost"},{"who":"ann@frost"}]}"#
        ));
        assert!(malformed(
            r#"{"type":"phase.details","details":[{"level":3}]}"#
        ));
    }

    /// Spec: link messages: phasing: a state that takes the place of one not yet sent keeps what
    /// that one began, its actions, effects and sounds first and the latest kept within the
    /// bounds, and its jump when the newer begins none; a state handed on later begins nothing.
    #[test]
    fn a_state_replacing_an_unsent_one_keeps_what_it_began() {
        let action = |c: u32| Action {
            command: c,
            speed: None,
        };
        let effect = |s: u32| Effect {
            script: s,
            intensity: None,
        };
        let sound = |s: u32| Sound {
            sound: s,
            volume: None,
        };
        let jump = |z: f64| [0.0, 0.0, z];
        let mut earlier = state("Ann@frost");
        earlier.actions = (1..=6).map(action).collect();
        earlier.effects = vec![effect(1)];
        earlier.sounds = (1..=8).map(sound).collect();
        earlier.jump = Some(jump(4.0));
        let mut later = state("Ann@frost");
        later.x = 90.0;
        later.grounded = false;
        later.actions = (7..=9).map(action).collect();
        later.effects = vec![effect(2)];
        later.sounds = vec![sound(9)];
        let mut merged = later.clone();
        merged.take_in(earlier.clone());
        assert!((merged.x - 90.0).abs() < 1e-9, "where it stands now");
        assert!(!merged.grounded, "whether it stands now");
        assert_eq!(
            merged.actions,
            (2..=9).map(action).collect::<Vec<_>>(),
            "oldest first, the latest {MAX_ACTIONS} kept"
        );
        assert_eq!(merged.effects, vec![effect(1), effect(2)]);
        assert_eq!(merged.sounds, (2..=9).map(sound).collect::<Vec<_>>());
        assert_eq!(merged.jump, Some(jump(4.0)), "the earlier jump kept");
        later.jump = Some(jump(6.0));
        later.take_in(earlier);
        assert_eq!(later.jump, Some(jump(6.0)), "the later jump wins");
        assert!(merged.begins());
        let settled = merged.settled();
        assert!(!settled.begins());
        assert!(!settled.grounded, "standing is no beginning");
        assert_eq!(
            PhaseState {
                actions: merged.actions.clone(),
                effects: merged.effects.clone(),
                sounds: merged.sounds.clone(),
                jump: merged.jump,
                ..settled
            },
            merged
        );
    }

    /// Spec: link messages: phasing: the largest look the bounds allow fits one frame, and a world's looks,
    /// states and goings are packed into as few frames as fit.
    #[test]
    fn the_largest_look_fits_a_frame_and_many_are_packed_into_frames() {
        let big = PhaseMessage::Look {
            looks: vec![largest_look()],
        };
        assert!(
            big.to_json().len() <= MAX_MESSAGE_BYTES,
            "{}",
            big.to_json().len()
        );
        assert_eq!(PhaseMessage::from_json(&big.to_json()), Ok(big));

        let looks: Vec<Look> = (0..5)
            .map(|i| Look {
                who: a(&format!("Ann {}@frost", ["a", "b", "c", "d", "e"][i])),
                ..largest_look()
            })
            .collect();
        let frames = PhaseMessage::looks(looks.clone());
        assert_eq!(frames.len(), 5, "one of the largest looks to a frame");
        let states: Vec<PhaseState> = (0..250)
            .map(|i| state(&format!("Ann {}@frost", name_of(i))))
            .collect();
        let frames = PhaseMessage::states(states.clone());
        assert!(frames.len() >= 3, "{}", frames.len());
        let mut again = Vec::new();
        for f in frames {
            let json = f.to_json();
            assert!(json.len() <= MAX_MESSAGE_BYTES);
            match PhaseMessage::from_json(&json) {
                Ok(PhaseMessage::State { states }) => again.extend(states),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(again, states, "every state, in order");

        // The largest details the bounds allow, a hundred characters of them.
        let details: Vec<Details> = (0..MAX_ENTRIES)
            .map(|i| Details {
                who: a(&format!(
                    "Abcdefghijklmnopqrstuvwxyzabc{}@abcdefghijkl",
                    name_of(i)
                )),
                level: Some(directory::MAX_LEVEL),
                heritage: Some(directory::MAX_HERITAGE),
                gender: Some(2),
                title: Some("\u{1F409}".repeat(directory::MAX_TITLE_CHARS)),
                face: Some(Face {
                    eyes_texture: 0x05FF_FFFF,
                    nose_texture: 0x05FF_FFFF,
                    mouth_texture: 0x05FF_FFFF,
                    eyes_palette: 0x04FF_FFFF,
                    hair_palette: 0x04FF_FFFF,
                    skin_palette: 0x04FF_FFFF,
                }),
            })
            .collect();
        let frames = PhaseMessage::details(details.clone());
        assert!(frames.len() >= 2, "{}", frames.len());
        let mut again = Vec::new();
        for f in frames {
            let json = f.to_json();
            assert!(json.len() <= MAX_MESSAGE_BYTES);
            match PhaseMessage::from_json(&json) {
                Ok(PhaseMessage::Details { details }) => again.extend(details),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(again, details, "every character's details, in order");
    }

    fn name_of(i: usize) -> String {
        let letters = b"abcdefghijklmnopqrstuvwxyz";
        format!(
            "{}{}",
            char::from(letters[i / 26 % 26]),
            char::from(letters[i % 26])
        )
    }

    /// A staff in the right hand, the least a held item names but its palette.
    fn staff() -> HeldItem {
        HeldItem {
            location: 1,
            placement: 1,
            setup: 0x0200_0E00,
            palette: Some(0x0400_007E),
            subpalettes: Vec::new(),
            textures: Vec::new(),
            parts: Vec::new(),
            scale: None,
            translucency: None,
            name: "Ebon Staff".into(),
        }
    }

    /// The largest held item the bounds allow, held at `location`.
    fn largest_item(location: u32) -> HeldItem {
        let max = 0x00FF_FFFF;
        HeldItem {
            location,
            placement: MAX_PLACEMENT,
            setup: 0x0200_0000 | max,
            palette: Some(0x0400_0000 | max),
            subpalettes: vec![
                Subpalette {
                    id: 0x0400_0000 | max,
                    offset: 255,
                    length: 255,
                };
                MAX_HELD_SUBPALETTES
            ],
            textures: vec![
                TextureChange {
                    part: 255,
                    old: 0x0500_0000 | max,
                    new: 0x0500_0000 | max,
                };
                MAX_HELD_TEXTURES
            ],
            parts: vec![
                PartChange {
                    part: 255,
                    id: 0x0100_0000 | max,
                };
                MAX_HELD_PARTS
            ],
            scale: Some(1.234_567_890_123_456_7),
            translucency: Some(0.123_456_789_012_345_67),
            name: "\u{1F409}".repeat(MAX_HELD_NAME_CHARS),
        }
    }

    /// Spec: link messages: phasing: what a character holds names, for each item, where on the
    /// character and how it is held, its setup, palette, changes, scale, translucency and name;
    /// each field left out when it has none, the items written even when there are none, and it
    /// reads back as written.
    #[test]
    fn what_a_character_holds_round_trips_through_its_json() {
        let m = PhaseMessage::Held {
            held: vec![
                Held {
                    who: a("Ann@frost"),
                    items: vec![HeldItem {
                        subpalettes: vec![Subpalette {
                            id: 0x0400_08C7,
                            offset: 0,
                            length: 0,
                        }],
                        ..staff()
                    }],
                },
                Held {
                    who: a("Sir Bob@frost"),
                    items: Vec::new(),
                },
            ],
        };
        let json = m.to_json();
        assert_eq!(
            json,
            r#"{"type":"phase.held","held":[{"who":"Ann@frost","items":[{"location":1,"placement":1,"setup":33558016,"palette":67108990,"subpalettes":[{"id":67111111,"offset":0,"length":0}],"name":"Ebon Staff"}]},{"who":"Sir Bob@frost","items":[]}]}"#
        );
        assert_eq!(PhaseMessage::from_json(&json), Ok(m.clone()));
        assert_eq!(m.characters(), vec![&a("Ann@frost"), &a("Sir Bob@frost")]);
        assert!(!m.hub_only() && !m.world_only(), "either way");

        let mut all = largest_item(2);
        all.location = 3;
        all.placement = 6;
        let m = PhaseMessage::Held {
            held: vec![Held {
                who: a("Ann@frost"),
                items: vec![staff(), all],
            }],
        };
        let json = m.to_json();
        for field in [
            "\"textures\":[",
            "\"parts\":[",
            "\"scale\":1.2345678901234567",
            "\"translucency\":0.12345678901234566",
        ] {
            assert!(json.contains(field), "{field}: {json}");
        }
        assert_eq!(PhaseMessage::from_json(&json), Ok(m));

        // A world that predates them never sends one, and a reader that knows only the other link
        // messages skips one as a type it does not know.
        let unknown = WireError::Unknown("phase.held".into());
        assert_eq!(Message::from_json(&json), Err(unknown.clone()));
        assert_eq!(DirectoryMessage::from_json(&json), Err(unknown.clone()));
        assert_eq!(ReachMessage::from_json(&json), Err(unknown));
    }

    /// Spec: link messages: phasing: each held item is held to its bounds (at most four to a
    /// character, each place at most once, a place 1 to 9, a placement 0 to 1,000, ids of their
    /// kinds, at most 16 subpalettes, 16 textures and 8 parts, a scale 0.01 to 100, a
    /// translucency above 0 and at most 1, a name as a title), and one out of them makes the whole
    /// message malformed.
    #[test]
    fn a_held_item_out_of_its_bounds_is_malformed() {
        let hd = |items: &str| {
            format!(r#"{{"type":"phase.held","held":[{{"who":"Ann@frost","items":[{items}]}}]}}"#)
        };
        let item = |f: &str| {
            format!(r#"{{"location":1,"placement":1,"setup":33558016,"name":"Ebon Staff"{f}}}"#)
        };
        let at = |location: u32| {
            format!(r#"{{"location":{location},"placement":0,"setup":33558016,"name":"x"}}"#)
        };
        let changes =
            |name: &str, one: &str, n: usize| format!(r#","{name}":[{}]"#, vec![one; n].join(","));
        let subpalette = r#"{"id":67111111,"offset":0,"length":0}"#;
        let texture = r#"{"part":0,"old":83886081,"new":83886082}"#;
        let part = r#"{"part":0,"id":16777217}"#;
        assert!(!malformed(&hd("")), "a character holding nothing");
        assert!(!malformed(&hd(&item(""))));
        assert!(!malformed(&hd(&[at(1), at(2), at(3), at(9)].join(","))));
        let longest = "x".repeat(MAX_HELD_NAME_CHARS);
        for good in [
            r#"{"location":9,"placement":1000,"setup":33558016,"name":"x"}"#.to_owned(),
            format!(r#"{{"location":1,"placement":0,"setup":33558016,"name":"{longest}"}}"#),
            item(r#","scale":0.01,"translucency":1"#),
            item(r#","scale":100,"translucency":0.001"#),
            item(&changes("subpalettes", subpalette, MAX_HELD_SUBPALETTES)),
            item(&changes("textures", texture, MAX_HELD_TEXTURES)),
            item(&changes("parts", part, MAX_HELD_PARTS)),
        ] {
            assert!(!malformed(&hd(&good)), "{good}");
        }
        for bad in [
            [at(1), at(2), at(3), at(4), at(5)].join(","),
            [at(1), at(1)].join(","),
            at(0),
            at(10),
            item(r#","palette":33554433"#),
            item(&changes(
                "subpalettes",
                subpalette,
                MAX_HELD_SUBPALETTES + 1,
            )),
            item(&changes("textures", texture, MAX_HELD_TEXTURES + 1)),
            item(&changes("parts", part, MAX_HELD_PARTS + 1)),
            item(r#","subpalettes":[{"id":83886081,"offset":0,"length":0}]"#),
            item(r#","textures":[{"part":0,"old":83886081,"new":16777217}]"#),
            item(r#","parts":[{"part":0,"id":16777216}]"#),
            item(r#","scale":0"#),
            item(r#","scale":100.5"#),
            item(r#","translucency":0"#),
            item(r#","translucency":1.5"#),
            item(r#","translucency":-0.5"#),
        ] {
            assert!(malformed(&hd(&bad)), "{bad}");
        }
        for bad_field in [
            r#"{"location":1,"placement":1001,"setup":33558016,"name":"x"}"#.to_owned(),
            r#"{"location":1,"placement":-1,"setup":33558016,"name":"x"}"#.into(),
            r#"{"location":1,"placement":1,"setup":150994945,"name":"x"}"#.into(),
            r#"{"location":1,"placement":1,"setup":33554432,"name":"x"}"#.into(),
            r#"{"location":1,"placement":1,"setup":33558016,"name":""}"#.into(),
            r#"{"location":1,"placement":1,"setup":33558016,"name":" Ebon Staff"}"#.into(),
            r#"{"location":1,"placement":1,"setup":33558016,"name":"Ebon <Staff>"}"#.into(),
            format!(r#"{{"location":1,"placement":1,"setup":33558016,"name":"{longest}x"}}"#),
            r#"{"location":1,"placement":1,"setup":33558016}"#.into(),
            r#"{"location":1,"setup":33558016,"name":"x"}"#.into(),
            r#"{"placement":1,"setup":33558016,"name":"x"}"#.into(),
            r#"{"location":1,"placement":1,"name":"x"}"#.into(),
        ] {
            assert!(malformed(&hd(&bad_field)), "{bad_field}");
        }
        assert!(malformed(r#"{"type":"phase.held","held":[]}"#));
        assert!(malformed(r#"{"type":"phase.held"}"#));
        assert!(malformed(
            r#"{"type":"phase.held","held":[{"who":"Ann@frost"}]}"#
        ));
        assert!(malformed(
            r#"{"type":"phase.held","held":[{"who":"oldguard@channel","items":[]}]}"#
        ));
        assert!(malformed(
            r#"{"type":"phase.held","held":[{"who":"Ann@frost","items":[]},{"who":"ANN@frost","items":[]}]}"#
        ));
        assert!(
            PhaseMessage::from_json(&hd(&item(r#","glow":true"#))).is_ok(),
            "a field this version does not know is ignored"
        );
    }

    /// Spec: link messages: phasing: the largest entry of what a character holds that the bounds
    /// allow fits one frame, and many characters' are packed into as few frames as fit.
    #[test]
    fn the_largest_held_entry_fits_a_frame_and_many_are_packed_into_frames() {
        let largest = |who: &str| Held {
            who: a(who),
            items: (1..=4).map(largest_item).collect(),
        };
        let longest = format!("{}@{}", "Abcdefghijklmnopqrstuvwxyzabcdef", "abcdefghijkl");
        let big = PhaseMessage::Held {
            held: vec![largest(&longest)],
        };
        let json = big.to_json();
        assert!(json.len() <= MAX_MESSAGE_BYTES, "{}", json.len());
        assert_eq!(PhaseMessage::from_json(&json), Ok(big));

        let many: Vec<Held> = (0..10)
            .map(|i| {
                largest(&format!(
                    "Abcdefghijklmnopqrstuvwxyzabc{}@abcdefghijkl",
                    name_of(i)
                ))
            })
            .collect();
        let frames = PhaseMessage::held(many.clone());
        assert!(frames.len() >= 5, "{}", frames.len());
        let mut again = Vec::new();
        for f in frames {
            let json = f.to_json();
            assert!(json.len() <= MAX_MESSAGE_BYTES);
            match PhaseMessage::from_json(&json) {
                Ok(PhaseMessage::Held { held }) => again.extend(held),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(again, many, "every character's, in order");
    }

    /// Spec: link messages: phasing: a state says how long ago its character's client said where
    /// it stands, in seconds: written only when above 0, to the millisecond, at most a minute; one
    /// that leaves it out (from a world that predates it) is as old as 0.
    #[test]
    fn a_states_age_is_written_only_when_above_nothing_and_within_its_bounds() {
        let json = PhaseMessage::State {
            states: vec![state("Ann@frost")],
        }
        .to_json();
        assert!(!json.contains("age"), "{json}");
        let aged = PhaseMessage::State {
            states: vec![PhaseState {
                age: age_of(0.183_400_2),
                ..state("Ann@frost")
            }],
        };
        let json = aged.to_json();
        assert!(
            json.ends_with(r#""grounded":true,"age":0.183}]}"#),
            "{json}"
        );
        assert_eq!(PhaseMessage::from_json(&json), Ok(aged));
        let st = |f: &str| {
            format!(
                r#"{{"type":"phase.state","states":[{{"who":"Ann@frost","cell":2847146009,"x":1,"y":2,"z":3,"heading":0,"motion":{{"stance":2147483709}}{f}}}]}}"#
            )
        };
        match PhaseMessage::from_json(&st("")) {
            Ok(PhaseMessage::State { states }) => assert!(states[0].age == 0.0, "left out, 0"),
            other => panic!("{other:?}"),
        }
        match PhaseMessage::from_json(&st(r#","age":60"#)) {
            Ok(PhaseMessage::State { states }) => assert!((states[0].age - 60.0).abs() < 1e-9),
            other => panic!("{other:?}"),
        }
        match PhaseMessage::from_json(&st(r#","age":null"#)) {
            Ok(PhaseMessage::State { states }) => {
                assert!(states[0].age == 0.0, "null, as left out")
            }
            other => panic!("{other:?}"),
        }
        for bad in [r#","age":-0.5"#, r#","age":60.5"#, r#","age":"1""#] {
            assert!(malformed(&st(bad)), "{bad}");
        }
        assert!((age_of(75.0) - MAX_AGE_SECS).abs() < 1e-9);
        assert!(age_of(-1.0) == 0.0 && age_of(f64::NAN) == 0.0);
        // The age goes with the place: the newer state's, which a state handed on later keeps.
        let mut later = PhaseState {
            age: 0.25,
            ..state("Ann@frost")
        };
        later.take_in(PhaseState {
            age: 0.75,
            jump: Some([1.0, 0.0, 4.0]),
            ..state("Ann@frost")
        });
        assert!((later.age - 0.25).abs() < 1e-9);
        assert!((later.settled().age - 0.25).abs() < 1e-9);
    }

    /// Spec: link messages: phasing: a character outdoors sees its block and the eight around it, within the
    /// map; one in a dungeon, its block alone.
    #[test]
    fn a_cell_sees_its_block_and_the_eight_around_it() {
        let mut around = blocks_in_sight(0xA9B4_0019, true);
        around.sort_unstable();
        assert_eq!(
            around,
            vec![0xA8B3, 0xA8B4, 0xA8B5, 0xA9B3, 0xA9B4, 0xA9B5, 0xAAB3, 0xAAB4, 0xAAB5]
        );
        let mut corner = blocks_in_sight(0x0000_0001, true);
        corner.sort_unstable();
        assert_eq!(corner, vec![0x0000, 0x0001, 0x0100, 0x0101]);
        assert_eq!(blocks_in_sight(0x0007_0143, false), vec![0x0007]);
        assert!(is_outdoors(0xA9B4_0040) && !is_outdoors(0xA9B4_0100));
        assert!(is_cell(0xA9B4_0100) && !is_cell(0xA9B4_0041) && !is_cell(0xA9B4_0000));
    }
}
