//! Effects on players and creatures. On a player each is added on its client under an id of its
//! own, with a record of what it is (its saved state), who cast it, at what spellcraft, when and
//! for how long; taken away by that id. On a creature the server alone keeps the records; the
//! clients that see it see what they show.
//!
//! **What an effect does** ([`apply_on`]), by its kind ([`crate::effect_defs`]): an instant change
//! to vitals heals or hurts at once (health: the one changed tells it as a story, then its health;
//! vigor: its vigor alone); a quest moved on (or failed), a recipe learned or forgotten happen at
//! once; a teleport is no record, its player sent to its place when its time is up; a
//! combination looks at the target's effects and adds what it adds; a chain of other effects puts
//! each on at once, in its order, as each does itself (its own appearance, if it names one, played
//! first); an effect that raises a vital's own level ([`raises_for_good`]) adds it to the
//! player's greatest of that vital for good, with no record; a text shows in its player's chat
//! as the text kind its data names, or in a box of its own, its player's name as its variable
//! (2017: 14 of 14 and 7 of 7; a broadcast to those around or to the world shows nothing here, none
//! recorded); any other effect that lasts is added as a record. A player's ids count on from the
//! last one it was given, across its sessions.
//!
//! **A countdown** is a record that, as it runs out, puts its result on its holder, cast as the
//! countdown was (a quest's next phase, a chain of other effects); taken off any other way, it puts
//! on nothing. A result that holds a change over time with a place of its own comes only to a living
//! holder within that place's reach. One its data keeps from its holder's client is never told, as
//! an immunity's is not. One that ran out while its player was away runs out as the player comes
//! back.
//!
//! **A change over time with a place of its own** (a hotspot) changes its player's vitals only
//! while the player is within its radius of the place, in its landblock, and ends at its first
//! change that finds the player outside.
//!
//! **A record** stays on its own clock: its timeout is its effect's duration at its spellcraft,
//! longer by a part of its spread drawn evenly where its data gives one
//! ([`crate::effect_defs::EffectDef::duration_spread_of`]), or the time its cast gives in place of
//! that duration ([`Cast::lasts`]); a new one never replaces or refreshes
//! an older one, each running out at its cast time plus its timeout, when its client is told it is
//! gone, up to the most one target holds ([`MOST_OF_ONE_EFFECT`], [`MOST_FROM_OTHERS`]). Records of
//! a class compete: the one of highest priority (then spellcraft, then the later) is the class's top
//! effect, and only top effects change the qualities. A player's client changes its qualities
//! itself from the records; the server sends no quality for it, except its speed (velocity and
//! acceleration, each as it changes). An effect's appearance shows from the first record holding
//! it to the last one's end, played just before that first record is added (2017: 1,205 of 1,205
//! adds of a lasting effect with its own appearance). A record that changes vitals over time does
//! so every few seconds, by its rate times the seconds since the last change. A player's records
//! still running are carried in the session start, but for those of effects that end at logout,
//! which go as it leaves; the ones a resurrection takes off go then.
//!
//! **On a creature** (2017: every lasting effect a player's skill put on one showed its appearance
//! from its add to cast plus duration, within 0.1 s, 9,621 of 9,621 that stopped): the appearance
//! shows to all who see it, its speed (velocity, acceleration) is sent as its effects change it, and
//! a change over time is told by the creature as a story of the caster's (one hook `0x981`, the
//! change), its first a share of ten seconds after the add, then every 5.6 to 11.3 seconds, and a
//! last one for the seconds left as it runs out. A dead creature's records run out as they would
//! until it leaves the world, when they go with it; its harm over time is still told (2017: 106 of
//! 170 damages over time that ran out after a death ticked after it), and changes nothing.
//!
//! **A combination** ([`crate::effect_defs::Combo`]) tells its caster's client whether it found what
//! it looks for on its target (a private effect: the found one's, or an empty one), takes off what
//! it found as its flags say, then adds its effect and gives back its own.
//!
//! **An aura** ([`aura_on`]) is a record its user holds while it is on (until taken off), with a
//! pulse at once and then every two minutes or so: each pulse puts the aura's pulsed effects on the
//! players it reaches (2017: each a record of three minutes, so two run at a time). One who holds a
//! record from an earlier pulse that this one missed is told (`Effect_PulseMissed`), and its client
//! shows that record running down. Turning it off takes its pulsed records and its own off; so does
//! going into portal space, but for a resurrection's: its auras stay on, and pulse again three
//! seconds after it is back, beside their own round (2017: 0 of 98 auras off at the 44 requests of
//! players holding one listed; 129 of 137 returns by players whose pulses came before it pulsed so,
//! a median 2.97 s after it was told it lives).
//!
//! **A toggled skill that turns on no aura** ([`toggled_on`]) holds a record of each of its effects
//! while it is on, told toggled ([`TOGGLED`]); turning it off, by its use or by portal space as an
//! aura's, takes them off. One whose record takes its user's focus over time (each Hero Chant's)
//! turns off the same way once a tick leaves no focus (Turbine, May 2005: "If the player runs out of
//! Focus, the skill turns off").
//!
//! **A force** ([`crate::effect_defs::Force`]: the heroes' Taunt, Armor and Reflection Force) is
//! such a record held at a price, as the install's descriptions and the guides give it: each attack
//! that reaches its holder costs the focus its data names at its spellcraft (1 to 5, or 2 to 10),
//! and when the holder has less than that it turns off as its skill would, "You stop …" and all; a
//! holder keeps one force of a class at a time, a new one turning off the one it held. A reply
//! that watches its holder's vitals change (Taunt Force's, the one in the data) answers such an
//! attack as it answers a harmful effect. No recording holds a force used: when the price is paid
//! (on each attack, before the answers) and that the holder's focus may be spent to nothing are
//! ours.
//!
//! **Impulses.** An impulse pushes a player once and keeps no record: its client and every client
//! that knows the player are told the player flies from where it stands, a position with the
//! impulse flag and its velocity, and the client moves its body. The velocity goes the ways its
//! effect's flags name, each a unit direction added and made a unit again: along the player's
//! facing or against it, straight up, away from its caster in three dimensions, or up and back or
//! forward halfway between; at its speed by spellcraft, never above [`IMPULSE_TOP_SPEED`]
//! ([`impulse_velocity`]). A creature's body is moved by its watchers' clients alone, and the
//! server keeps no flight of its own: an impulse on a creature changes nothing here.
//!
//! **Lifestone protection.** A player is protected for three minutes as it is resurrected: the
//! protection is added in the request's tick, before portal space, and its glow (the effect the
//! resurrection plays on the player) stays on it. It ends, with "You are no longer protected by
//! the Lifestone's Magic.", the protection taken away and the glow stopped, when its three minutes
//! are up, when the player attacks (after the attack state is raised, before the attack), or when
//! the player comes out of portal space somewhere else (before the use is answered), or when it
//! makes a recipe (2017: 3 of the early ends). Creatures do not take on a protected player.
//!
//! **A city's recall protection** is the same for 30 s, put on as the recall ends (its own record,
//! flags 0x42, and its glow played), and its end says "You are no longer protected by the portal's
//! magic." (2017: 196 of 215 ran out at 30 s; of the 17 cut short with the text, 14 by a recipe
//! made).

use std::collections::HashMap;

use auberean_protocol::physics::{Fx, ObjectEvent, PrivateFx, Scale as WireScale, Word};
use auberean_protocol::types::{PhysicsStory, StoryHook};
use auberean_protocol::ServerMessage;
use auberean_script::args::Arg;
use auberean_script::native_object::TextInfo;
use yalain_net::{BlobKind, ConnId, ServerNet};
use yalain_store::{Store, StoredPosition};

use crate::effect_defs::{
    aura_target, combo_flag, vital, Aura, Combo, EffectDef, EffectTable, Kind,
};
use crate::graph::{tag, Builder, Slot};
use crate::player::quality;
use crate::quests::Move;
use crate::rules::Outcome;
use crate::state::EffectState;
use crate::{progress, quals, session, Clock, Server, Timer};

/// The calls that add an effect to the client's player and take one away, tell it that pulses
/// missed records it holds, and turn a skill's toggle on or off.
pub mod function {
    pub const ADD: u32 = 0x8208_0017;
    pub const REMOVE: u32 = 0x8208_0016;
    pub const PULSE_MISSED: u32 = 0x8208_002E;
    pub const TOGGLE: u32 = 0x8204_0029;
}

/// The script package of an effect's record.
pub const RECORD: u16 = 0x14E;

/// The record's slots (64-bit values take two), as the library declares them.
pub const RECORD_SLOTS: usize = 26;

/// A record's flags.
pub mod record_flag {
    /// It lasts until taken off.
    pub const INFINITE: u32 = 0x1;
    /// It runs out after its timeout.
    pub const NORMAL: u32 = 0x2;
    /// Its timeout was given rather than read from its definition.
    pub const SPECIFIED: u32 = 0x4;
    /// It goes when the player leaves the world.
    pub const LOGOUT: u32 = 0x10;
    pub const TRANSIENT: u32 = 0x40;
    /// It is an item's effect on the one who wears or wields it.
    pub const EQUIPPED: u32 = 0x80;
    /// It is held while its skill is toggled on.
    pub const TOGGLED: u32 = 0x200;
}

/// The flags of an item's effect on its wearer: held until the item comes off, kept across
/// sessions and deaths (2017: 0xC1 on all 2,865 such records, added and at entry).
pub const WORN: u32 = record_flag::INFINITE | record_flag::TRANSIENT | record_flag::EQUIPPED;

/// The flags of a timed effect a skill or a quest gives (2017: 66 on every timed buff, debuff,
/// change over time and quest reward).
pub const TIMED: u32 = record_flag::NORMAL | record_flag::TRANSIENT;

/// The record of an effect a toggled skill turns on: held until the skill is turned off, gone at
/// logout (2017: 0x251 on all 242 auras turned on, and all 31 records of the 17 times Lumbering
/// Might, Brimming Heart and Bolster Metabolism, toggled skills that turn on no aura, were turned on).
pub const TOGGLED: u32 =
    record_flag::INFINITE | record_flag::LOGOUT | record_flag::TRANSIENT | record_flag::TOGGLED;

/// An aura's own record: a toggled one, filed under categories 0x21 (2017: all 242 auras turned
/// on).
pub const AURA_FLAGS: u32 = TOGGLED;
pub const AURA_CATEGORIES: u32 = 0x21;
/// A pulse's record: timed, pulsed, gone at logout (2017: 0xC52 on every pulse).
pub const PULSE_FLAGS: u32 = 0xC52;

/// A pulse's record from an aura a pet holds: as a player's, but for one bit (2017: 0x452 on all 154).
pub const PET_PULSE_FLAGS: u32 = 0x452;

/// An aura's next pulse: the first within one period of its turning on (2017: 0.6-121.6 s, 5% to
/// 95%), then every 121 to 124 seconds (12,036 pulses: quartiles 121.0, 122.4, 123.9).
pub const PULSE_LEAST: f64 = 121.0;
pub const PULSE_MOST: f64 = 124.0;
/// How long after a player is back from a resurrection its auras pulse again.
pub const AURAS_PULSE_AFTER_RETURN: f64 = 3.0;

/// A creature's change over time: the first tick a share of this after the add, then every so
/// many seconds (2017, a creature's single change over time: the first 0.1-10.4 s, then 5.7-11.2 s,
/// 5% to 95% of 6,804 gaps; the last tick at the end).
pub const CREATURE_TICK_FIRST: f64 = 10.4;
pub const CREATURE_TICK_LEAST: f64 = 5.6;
pub const CREATURE_TICK_MOST: f64 = 11.3;

/// The most timed records of one effect from one caster one target holds: past it its oldest goes.
/// Ours: 2017's most on a player was 11, and the most a change over time that harms or heals can come
/// to by its duration over its recovery is 30.
pub const MOST_OF_ONE_EFFECT: usize = 32;

/// The most timed records from others a player holds, each kept in its save: past it the oldest of
/// whoever holds the most goes, so one who stacks them makes room from its own. Ours: 2017's most was
/// 74, from 8 casters; 104 on one player, its own too. A creature keeps nothing, and a crowd may
/// stack on it.
pub const MOST_FROM_OTHERS: usize = 256;

/// The private effect a combination found on its target plays for its caster.
pub const COMBO_FX: u32 = 0x4100_051A;

/// The text of a toggled skill turned off (type 2, the skill's name as its variable).
pub mod toggled_off {
    pub const TEXT: (u32, u32) = (0x1220_3326, 0x2500_0010);
    pub const SKILL_VAR: u32 = 0x67AE_72CD;
}

/// Whom an effect is put on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    /// A player, by its world connection.
    Player(ConnId),
    /// A creature, by its id.
    Creature(u64),
}

/// The records the server keeps on creatures, by creature, and the last id it gave one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CreatureRecords {
    pub counter: u32,
    pub on: HashMap<u64, Vec<EffectState>>,
}

/// How a record is written: its flags, categories and timeout (none: its definition's at the
/// spellcraft), and for whom it was cast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub flags: u32,
    pub categories: Option<u32>,
    pub timeout: Option<f32>,
    pub acting: u64,
}

impl Shape {
    /// A timed effect's (a skill's, a quest's).
    pub const TIMED: Self = Self {
        flags: TIMED,
        categories: None,
        timeout: None,
        acting: 0,
    };
}

/// A record's categories: an ordinary effect, a change over time.
pub mod category {
    pub const ORDINARY: u32 = 1;
    pub const OVER_TIME: u32 = 5;
}

/// The qualities of a player's speed (`type << 16 | quality`: floats 295, 296) and jump.
pub mod speed {
    pub const VELOCITY: u32 = 0x3_0127;
    pub const ACCELERATION: u32 = 0x3_0128;
    /// The jump scale (float 299).
    pub const JUMP: u32 = 0x3_012B;
}

/// A heal's story hook, told by the healed one: kind 1 with the target, its result and the
/// change to its health (a story told by one hurt or healed).
pub const HEAL_HOOK: u32 = 0x981;

/// A change over time's ticks: the first a share of the longest wait after it is added, then every
/// 3.5 to 7.5 seconds (2017: a median 5.2-5.5 s, the first 0-5.6 s after the add).
pub const TICK_FIRST: f64 = 5.6;
pub const TICK_LEAST: f64 = 3.5;
pub const TICK_MOST: f64 = 7.5;

/// What an effect's application tells (type 2, the effect's name and the giver's as variables):
/// the line of the effect's own table, each table's under the one string id (a recipe or a skill
/// granted, an item's effect put on; 2017: 79 of 79 such lines in the effect's own table). An
/// item's effect whose table holds none says "The `<effect>` applies to you." (183 of 183 worn).
pub mod learned {
    pub const LINE: u32 = 0xA727_FC98;
    pub const APPLIES: (u32, u32) = (LINE, 0x2500_0CE5);
    pub const EFFECT_VAR: u32 = 0xB69B_365C;
    pub const GIVER_VAR: u32 = 0x9FD3_465E;
}

/// The line a recipe granted by an effect tells: its own table's, for an effect with a name that
/// someone gave (2017: each of the 46 such lines named who gave it), and none where its table holds
/// none (15 of 15 such grants told nothing) or where it is cast quiet.
#[must_use]
pub fn recipe_line(table: &EffectTable, state: u32, cast: Cast) -> Option<(u32, u32)> {
    let def = table.get(state)?;
    if !matches!(def.kind, Kind::GrantRecipe(_))
        || def.name.is_none()
        || cast.giver.is_none()
        || cast.quiet
    {
        return None;
    }
    table.line(state)
}

/// An effect's application told: its line, naming the effect and who gave it.
fn applied(line: (u32, u32), effect: (u32, u32), giver: Option<(u32, u32)>) -> ServerMessage {
    let mut vars = vec![progress::nested(
        learned::EFFECT_VAR,
        progress::text(effect),
    )];
    if let Some(g) = giver {
        vars.push(progress::nested(learned::GIVER_VAR, progress::text(g)));
    }
    crate::chat::show_text(2, progress::text_with(line, vars))
}

/// The quality of damage added to a player's hits (an integer, 295).
pub const DAMAGE_ADD: u32 = 0x4_0127;

/// The quality of what a player's skills cost above their own (an integer, 296; negative lowers them).
pub const VIGOR_COST_ADD: u32 = 0x4_0128;

/// The quality of armor rating (an integer, 293), and of attack speed (a float, 297: a share of
/// the usual pace, 0 for a hold).
pub const ARMOR_RATING: u32 = 0x4_0125;
pub const ATTACK_SPEED: u32 = 0x3_0129;
/// The stats of skills: this with the skill's value.
pub const SKILL_STAT: u32 = 0x80_0000;
/// The quality of luck (an integer, 421), as effects change it: the install's charms, Lucky Charm and
/// the Gearknight's Accuracy add to it.
pub const LUCK: u32 = 0x4_01A5;

/// Lifestone protection: its saved state, its record's flags and categories, and the text its end
/// shows (type 8). How long it lasts and its glow are its state's.
pub mod protection {
    pub const STATE: u32 = 0x7000_0973;
    pub const FLAGS: u32 = 0x44;
    pub const CATEGORIES: u32 = 1;
    pub const ENDED: (u32, u32) = (0x847E_5E83, 0x2500_000B);
    pub const ENDED_KIND: u32 = 8;
}

/// A city's recall protection: its saved state, its record's flags, the text its end shows. How
/// long it lasts and its glow are its state's.
pub mod recall_protection {
    pub const STATE: u32 = 0x7000_2014;
    pub const FLAGS: u32 = 0x42;
    pub const ENDED: (u32, u32) = (0x6E03_B375, 0x2500_000B);
}

/// A protection: its saved state, how long it lasts and the glow it shows (its state's), its
/// record's flags, the text its end shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Protection {
    pub state: u32,
    pub seconds: f64,
    pub fx: u32,
    pub flags: u32,
    pub ended: (u32, u32),
}

impl Protection {
    /// The protection of a saved state the effects hold: how long it lasts (cast at no
    /// spellcraft) and its glow as the state defines them; none if the state is not held or does
    /// not last.
    #[must_use]
    pub fn of(table: &EffectTable, state: u32, flags: u32, ended: (u32, u32)) -> Option<Self> {
        let d = table.get(state)?;
        Some(Self {
            state,
            seconds: f64::from(d.duration.at(0.0)?),
            fx: d.fx,
            flags,
            ended,
        })
    }
}

/// Lifestone protection, as a player is resurrected (none if the effects lack its state).
#[must_use]
pub fn lifestone_protection(table: &EffectTable) -> Option<Protection> {
    Protection::of(
        table,
        protection::STATE,
        protection::FLAGS,
        protection::ENDED,
    )
}

/// A city's recall protection, as its recall ends (none if the effects lack its state).
#[must_use]
pub fn recall_protection(table: &EffectTable) -> Option<Protection> {
    Protection::of(
        table,
        recall_protection::STATE,
        recall_protection::FLAGS,
        recall_protection::ENDED,
    )
}

/// The slots of a record (its state's singleton at `state_ref`).
#[must_use]
pub fn record_slots(e: &EffectState, state_ref: u32) -> Vec<Slot> {
    let cast = e.cast.to_bits();
    #[allow(clippy::cast_possible_truncation)]
    let (low, high) = (cast as u32, (cast >> 32) as u32);
    vec![
        // Never demoted.
        Slot::Time(-1.0),
        // The cast time as the 2017 servers wrote it: a double over two slots, the low one mixed.
        Slot::Tagged(tag::MIXED_LONG, low),
        Slot::Tagged(tag::HIGH, high),
        Slot::Long(e.caster),
        Slot::Tagged(tag::FLOAT, e.timeout.to_bits()),
        Slot::Tagged(tag::FLOAT, 0),
        Slot::Tagged(tag::FLOAT, e.spellcraft.to_bits()),
        Slot::Int(0),
        Slot::Int(u32::from(e.pk)),
        Slot::Ref(None),
        // Never promoted.
        Slot::Time(-1.0),
        Slot::Ref(Some(state_ref)),
        Slot::Long(e.acting),
        Slot::Int(e.skill),
        Slot::Long(e.item),
        Slot::Int(e.flags),
        Slot::Int(0),
        Slot::Int(0),
        Slot::Int(e.eid),
        Slot::Int(e.categories),
        Slot::Int(0),
    ]
}

/// The call that adds an effect: its record and its id.
#[must_use]
pub fn add_call(e: &EffectState) -> ServerMessage {
    let mut b = Builder::new();
    let root = b.reserve(RECORD);
    let state = b.singleton(e.state);
    b.fill(root, &record_slots(e, state));
    session::call(function::ADD, &[Arg::Object(b.graph()), Arg::Int(e.eid)])
        .expect("an effect record packs")
}

/// The call that takes an effect away.
#[must_use]
pub fn remove_call(eid: u32) -> ServerMessage {
    session::call(function::REMOVE, &[Arg::Int(eid)]).expect("an id packs")
}

/// The next effect id of a player (the last one given, counted on).
pub fn next_eid(p: &mut crate::world::Player) -> u32 {
    p.play.effect_counter = p.play.effect_counter.wrapping_add(1).max(1);
    p.play.effect_counter
}

/// How an effect is cast: by whom, at what spellcraft, as a fight's effect or not, from which
/// skill and item, who gave it (its id and name, for the texts that name the giver), and whether
/// it tells its own line.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cast {
    pub caster: u64,
    pub spellcraft: f32,
    pub pk: bool,
    pub skill: u32,
    pub item: u64,
    pub giver: Option<(u64, Option<(u32, u32)>)>,
    /// It answers another effect, and so is not answered in turn: two holders can't go back and
    /// forth.
    pub answers: bool,
    /// It tells no line of its own: a recipe or a skill it grants is granted in silence (a step's
    /// or a give's `effects_quiet`).
    pub quiet: bool,
    /// How long its record lasts, in seconds, in place of its effect's own duration (a step's or a
    /// give's `effects_lasts`): an effect with none of its own is then a record too. None: the
    /// effect's own.
    pub lasts: Option<f32>,
}

/// The fastest an impulse sends anything, in meters a second (2017: every push of the strongest
/// at 50 m/s exactly, 16 of them players' own and 183 others').
pub const IMPULSE_TOP_SPEED: f32 = 50.0;

/// Which way, and how fast, an impulse of these ways and speed sends its target: the unit
/// direction of each way it names, added and made a unit again, times the speed, at most
/// [`IMPULSE_TOP_SPEED`]. Along the target's facing (`facing`, degrees clockwise from north)
/// forward or back, straight up, or away from its caster (`away`: the offset from the caster to
/// the target; none, or under 0.0002 m, adds nothing); up and back or forward, halfway between
/// (2017: a push away from the caster along that offset in three dimensions, 256 of 256; a push up
/// as (0, 0, speed), 49 of 49). None when its ways name no direction.
#[must_use]
pub fn impulse_velocity(
    ways: u32,
    speed: f32,
    facing: f32,
    away: Option<[f32; 3]>,
) -> Option<[f32; 3]> {
    use crate::effect_defs::impulse_way;
    let unit = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        (l >= 0.0002).then(|| [v[0] / l, v[1] / l, v[2] / l])
    };
    let rad = facing.to_radians();
    let forward = [
        dereth_primitives::num::math::sinf(rad),
        dereth_primitives::num::math::cosf(rad),
        0.0,
    ];
    let back = [-forward[0], -forward[1], 0.0];
    let up = [0.0, 0.0, 1.0];
    let mut parts: Vec<[f32; 3]> = Vec::new();
    let mut add = |bit: u32, v: Option<[f32; 3]>| {
        if ways & bit != 0 {
            parts.extend(v);
        }
    };
    add(impulse_way::FORWARD, Some(forward));
    add(impulse_way::BACKWARD, Some(back));
    add(impulse_way::UP, Some(up));
    add(impulse_way::FROM_CASTER, away.and_then(unit));
    add(impulse_way::UP_AND_BACK, unit([back[0], back[1], 1.0]));
    add(
        impulse_way::UP_AND_FORWARD,
        unit([forward[0], forward[1], 1.0]),
    );
    let sum = parts
        .iter()
        .fold([0.0f32; 3], |a, v| [a[0] + v[0], a[1] + v[1], a[2] + v[2]]);
    let d = unit(sum)?;
    let speed = speed.clamp(0.0, IMPULSE_TOP_SPEED);
    (speed > 0.0).then(|| [d[0] * speed, d[1] * speed, d[2] * speed])
}

/// Where the object of an id stands: a player's character, a thing of the world, or a placed
/// object.
fn stands_at<S: Store>(s: &Server<S>, id: u64) -> Option<yalain_store::StoredPosition> {
    if let Some(p) = s.players.values().find(|p| p.character == id) {
        return Some(p.position);
    }
    if let Some(t) = s.things.get(id) {
        return t.at;
    }
    let i = crate::presence::content_by_id(&s.content.objects, id)?;
    let o = &s.content.objects[i];
    Some(yalain_store::StoredPosition {
        cell: o.cell,
        origin: o.origin,
        rotation: o.rotation,
    })
}

/// A player is pushed by an impulse: its client and every client that knows it are told it flies
/// from where it stands, at the impulse's velocity (a position with the impulse flag, its contact
/// as it was), and the client moves its body; the reports that follow are taken as any are. A push
/// with an upward speed puts it in the air as a jump at that speed would ([`crate::airborne`]).
fn push<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    (ways, speed): (u32, f32),
    caster: u64,
    clock: Clock,
) {
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let facing = f32::from(u8::try_from(p.heading_motion >> 24).unwrap_or(0)) * 360.0 / 255.0;
    let away = stands_at(s, caster)
        .filter(|_| caster != p.character)
        .map(|from| {
            let (dx, dy, dz) = crate::ai::offset(&from, &p.position);
            [dx, dy, dz]
        });
    let Some(v) = impulse_velocity(ways, speed, facing, away) else {
        return;
    };
    let time = net.game_time(clock.local);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    if v[2] > 0.0 {
        p.aloft
            .report(clock.local.0, p.position.origin[2], Some(v[2]));
    }
    let mut m = p.next_position(time, crate::world::ON_GROUND | IMPULSE);
    m.velocity = auberean_primitives::Vec3::new(v[0], v[1], v[2]);
    crate::presence::tell_position(s, net, world, &m, true, false);
}

/// The flag of a position that carries an impulse's velocity.
pub const IMPULSE: u32 = 0x8;

/// The class priority of a record.
fn priority(def: Option<&EffectDef>, e: &EffectState) -> f32 {
    def.and_then(|d| d.priority.at(e.spellcraft)).unwrap_or(0.0)
}

/// The top effects among records: per class, the highest priority, then the higher spellcraft,
/// then the later cast (a record of no class competes with none). Each class and its top record.
#[must_use]
pub fn tops(table: &crate::effect_defs::EffectTable, records: &[EffectState]) -> Vec<(u32, u32)> {
    let mut best: Vec<(u32, &EffectState)> = Vec::new();
    for e in records {
        let def = table.get(e.state);
        let class = def.map_or(0, |d| d.eq_class);
        if class == 0 {
            continue;
        }
        let better = |o: &EffectState| {
            let (a, b) = (priority(def, e), priority(table.get(o.state), o));
            a > b || (a == b && (e.spellcraft, e.cast) > (o.spellcraft, o.cast))
        };
        match best.iter_mut().find(|(c, _)| *c == class) {
            Some((_, o)) => {
                if better(o) {
                    *o = e;
                }
            }
            None => best.push((class, e)),
        }
    }
    best.into_iter().map(|(c, e)| (c, e.eid)).collect()
}

/// The records that change the player's qualities: the top one of each class and every record
/// of no class.
fn applying<'a>(
    table: &crate::effect_defs::EffectTable,
    records: &'a [EffectState],
) -> Vec<&'a EffectState> {
    let top = tops(table, records);
    records
        .iter()
        .filter(|e| {
            let class = table.get(e.state).map_or(0, |d| d.eq_class);
            class == 0 || top.iter().any(|(_, eid)| *eid == e.eid)
        })
        .collect()
}

/// What the player's effects make of one of its qualities (`type << 16 | quality`): the sum added
/// to it and the product multiplying it. While it holds an effect that holds back the quality's
/// rises, a rise any other effect gives it (an amount above 0 added, a factor above 1) counts for
/// nothing, but those of the effects the rule spares.
#[must_use]
pub fn modifier(
    table: &crate::effect_defs::EffectTable,
    records: &[EffectState],
    stat: u32,
) -> (f32, f32) {
    let applying = applying(table, records);
    let holders: Vec<(u32, &crate::effect_defs::HoldBack)> = applying
        .iter()
        .filter_map(|e| table.holds_back.get(&e.state).map(|h| (e.state, h)))
        .filter(|(_, h)| h.quality == stat)
        .collect();
    let held_back = |state: u32| {
        holders
            .iter()
            .any(|(by, h)| *by != state && !h.except.contains(&state))
    };
    let (mut add, mut mult) = (0.0, 1.0);
    for e in applying {
        let Some(d) = table.get(e.state) else {
            continue;
        };
        for (s, m, v) in d.changes(e.spellcraft) {
            let rise = if m { v > 1.0 } else { v > 0.0 };
            if s == stat && !(rise && held_back(e.state)) {
                if m {
                    mult *= v;
                } else {
                    add += v;
                }
            }
        }
    }
    (add, mult)
}

/// The quality a player's own effects change to raise or lower what its kills pay it: a factor,
/// 1 when no effect changes it.
pub const KILL_EXPERIENCE: u32 = 0x3_157C;

/// The quality a creature's effects change to raise what its death is worth: its death
/// experience.
pub const DEATH_EXPERIENCE: u32 = 0xC_0138;

/// The records that change `stat`, each with its definition, as they change it in turn: the top
/// record of each class, the highest class first, up to and with one that breaks the chain. A
/// record of no class is in no chain.
fn chain<'a>(
    table: &'a crate::effect_defs::EffectTable,
    records: &'a [EffectState],
    stat: u32,
) -> Vec<(&'a EffectDef, f32)> {
    let mut top = tops(table, records);
    top.sort_by_key(|t| std::cmp::Reverse(t.0));
    let mut out = Vec::new();
    for (_, eid) in top {
        let Some(e) = records.iter().find(|e| e.eid == eid) else {
            continue;
        };
        let Some(d) = table.get(e.state) else {
            continue;
        };
        if !d
            .numeric_changes(e.spellcraft)
            .iter()
            .any(|(s, _, _)| *s == stat)
        {
            continue;
        }
        out.push((d, e.spellcraft));
        if d.internal_flags & crate::effect_defs::CHAIN_BREAKER != 0 {
            break;
        }
    }
    out
}

/// What a holder's effects make of a float quality from `value`: each change of each record of
/// the chain ([`chain`]) in turn, by its own flags: its magnitude added, multiplying, or in its
/// place; one that keeps to a sign leaves nothing (or, kept from nothing, a thousandth) where the
/// value would cross it.
#[must_use]
pub fn chained_float(
    table: &crate::effect_defs::EffectTable,
    records: &[EffectState],
    stat: u32,
    value: f32,
) -> f32 {
    use crate::effect_defs::numeric;
    let mut v = value;
    for (d, spellcraft) in chain(table, records, stat) {
        for (s, flags, m) in d.numeric_changes(spellcraft) {
            if s != stat {
                continue;
            }
            v = if flags & numeric::ADD != 0 {
                v + m
            } else if flags & numeric::MULTIPLY != 0 {
                v * m
            } else if flags & numeric::OVERRIDE != 0 {
                m
            } else {
                v
            };
            let least = if flags & numeric::NON_ZERO != 0 {
                0.001
            } else {
                0.0
            };
            if flags & numeric::POSITIVE_ONLY != 0 && v <= 0.0 {
                v = least;
            } else if flags & numeric::NEGATIVE_ONLY != 0 && v >= 0.0 {
                v = -least;
            }
        }
    }
    v
}

/// What a holder's effects make of a perk's quality ([`crate::skills::perk_quality`]) from what its
/// skills give (`held`): from that, or from 0 without it, each change of the chain in turn as
/// [`chained_float`] makes them, with a perk's own precision. One whose effects change the quality
/// has the perk though it holds no skill of it; none when it holds none and nothing in the chain
/// changes it.
#[must_use]
pub fn chained_perk(
    table: &crate::effect_defs::EffectTable,
    records: &[EffectState],
    stat: u32,
    held: Option<f64>,
) -> Option<f64> {
    use crate::effect_defs::numeric;
    let chain = chain(table, records, stat);
    if chain.is_empty() {
        return held;
    }
    let mut v = held.unwrap_or(0.0);
    for (d, spellcraft) in chain {
        for (s, flags, m) in d.numeric_changes(spellcraft) {
            if s != stat {
                continue;
            }
            let m = f64::from(m);
            v = if flags & numeric::ADD != 0 {
                v + m
            } else if flags & numeric::MULTIPLY != 0 {
                v * m
            } else if flags & numeric::OVERRIDE != 0 {
                m
            } else {
                v
            };
            let least = if flags & numeric::NON_ZERO != 0 {
                0.001
            } else {
                0.0
            };
            if flags & numeric::POSITIVE_ONLY != 0 && v <= 0.0 {
                v = least;
            } else if flags & numeric::NEGATIVE_ONLY != 0 && v >= 0.0 {
                v = -least;
            }
        }
    }
    Some(v)
}

/// What a holder's effects make of a whole-number quality from `value`, as [`chained_float`] does
/// with whole numbers: a magnitude added is cut to a whole number first, a product is cut to one
/// after, and a value kept from nothing is one.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn chained_long(
    table: &crate::effect_defs::EffectTable,
    records: &[EffectState],
    stat: u32,
    value: i64,
) -> i64 {
    use crate::effect_defs::numeric;
    let mut v = value;
    for (d, spellcraft) in chain(table, records, stat) {
        for (s, flags, m) in d.numeric_changes(spellcraft) {
            if s != stat {
                continue;
            }
            let m = f64::from(m);
            v = if flags & numeric::ADD != 0 {
                v.saturating_add(m as i64)
            } else if flags & numeric::MULTIPLY != 0 {
                (v as f64 * m) as i64
            } else if flags & numeric::OVERRIDE != 0 {
                m as i64
            } else {
                v
            };
            let least = i64::from(flags & numeric::NON_ZERO != 0);
            if flags & numeric::POSITIVE_ONLY != 0 && v <= 0 {
                v = least;
            } else if flags & numeric::NEGATIVE_ONLY != 0 && v >= 0 {
                v = -least;
            }
        }
    }
    v
}

/// What a holder's effects make of its rating in a skill: each change in turn, a whole number of
/// points added or the rating multiplied, what is left never below nothing (2017: a change of 6.82
/// raised a rating of 40 to 46).
#[must_use]
pub fn skill_rating(
    table: &crate::effect_defs::EffectTable,
    records: &[EffectState],
    skill: u32,
    rating: u32,
) -> u32 {
    let stat = SKILL_STAT | skill;
    let mut out = i64::from(rating);
    for e in applying(table, records) {
        let Some(d) = table.get(e.state) else {
            continue;
        };
        for (s, multiplies, v) in d.changes(e.spellcraft) {
            if s == stat {
                #[allow(clippy::cast_precision_loss)]
                let then = if multiplies { out as f32 * v } else { v };
                let then = i64::from(dereth_primitives::num::to_i32(then.trunc()));
                out = if multiplies { then } else { out + then };
            }
        }
    }
    u32::try_from(out.max(0)).unwrap_or(rating)
}

/// What a player's skills add to a vital's greatest, by the attribute category and the kind of perk
/// each vital names: its rating times the skill's measure of it, and the perk's value, each a whole
/// number (the client counts the same way; 2017: no character held such a skill of health or focus).
fn added_by_skills<S: Store>(s: &Server<S>, p: &crate::world::Player, max_quality: u32) -> i32 {
    let (category, kind) = match max_quality {
        quality::HEALTH_MAX => (1, crate::skills::perk_kind::VITALITY),
        quality::VIGOR_MAX => (2, crate::skills::perk_kind::INTELLIGENCE),
        quality::FOCUS_MAX => (4, crate::skills::perk_kind::HEROISM),
        _ => return 0,
    };
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let skills = crate::skills::held(&starting, &p.play.skills);
    let perk = crate::skills::perk_with_effects(s, p, &skills, kind)
        .map_or(0, dereth_primitives::num::to_i32_f64);
    attribute(s, p, &skills, category) + perk
}

/// A player's attribute of a category: the first skill it holds that rates it, its rating times
/// the skill's measure of it, a whole number; none without such a skill.
pub(crate) fn attribute<S: Store>(
    s: &Server<S>,
    p: &crate::world::Player,
    skills: &[crate::skills::Held],
    category: u32,
) -> i32 {
    skills
        .iter()
        .find_map(|h| {
            let d = s.skill_table.skills.get(&h.skill)?;
            (d.category == category).then(|| {
                #[allow(clippy::cast_precision_loss)]
                let rating = crate::skill_use::effective_rating(s, p, skills, h.skill) as f32;
                dereth_primitives::num::to_i32(rating * d.attribute_mod)
            })
        })
        .unwrap_or(0)
}

/// A player's greatest of a vital before its effects: what its qualities hold and what its skills
/// add (focus's has a base of 100). Health's and vigor's are that times the player's vitae as a
/// share, a whole number and at least 1, so a player under vitae regains no higher (2017: under
/// vitae, no peak reached the unreduced greatest); focus's never carries vitae.
#[must_use]
pub fn own_greatest<S: Store>(s: &Server<S>, p: &crate::world::Player, max_quality: u32) -> i32 {
    if max_quality == quality::FOCUS_MAX {
        let own = crate::focus::BASE + quals::int(&p.qualities, max_quality).unwrap_or(0);
        return own + added_by_skills(s, p, max_quality);
    }
    let sum =
        quals::int(&p.qualities, max_quality).unwrap_or(100) + added_by_skills(s, p, max_quality);
    if !matches!(max_quality, quality::HEALTH_MAX | quality::VIGOR_MAX) {
        return sum;
    }
    let vitae = quals::float(&p.qualities, crate::death::vitae_q::VITAE).unwrap_or(100.0);
    #[allow(clippy::cast_precision_loss)]
    dereth_primitives::num::to_i32(sum as f32 * (vitae * 0.01)).max(1)
}

/// Bring a player's vitals within their greatest, as a perk given up lowers one: each above is
/// lowered and sent.
pub fn vitals_within_their_greatest<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
) {
    for (cur, max) in [
        (quality::HEALTH, quality::HEALTH_MAX),
        (quality::VIGOR, quality::VIGOR_MAX),
    ] {
        let Some(p) = s.players.get(&world) else {
            return;
        };
        let greatest = max_vital(s, p, max);
        let Some(p) = s.players.get_mut(&world) else {
            return;
        };
        if quals::int(&p.qualities, cur).is_some_and(|now| now > greatest) {
            quals::set_int(&mut p.qualities, cur, greatest);
            crate::progress::send_int(net, world, cur, greatest);
        }
    }
}

/// A player's greatest of a vital with its effects (the client counts them the same way). The
/// effects change the vital's own quality: health's and vigor's greatest is that changed quality
/// with what the skills add, times the vitae, so the vitae takes its share of an effect's raise
/// too and an effect's factor leaves the skills' part alone. Focus's is its own greatest with the
/// effects' change on top.
#[must_use]
pub fn max_vital<S: Store>(s: &Server<S>, p: &crate::world::Player, max_quality: u32) -> i32 {
    let (add, mult) = modifier(&s.effect_table, &p.play.effects, 0x4_0000 | max_quality);
    if add == 0.0 && (mult - 1.0).abs() < f32::EPSILON {
        return own_greatest(s, p, max_quality);
    }
    if !matches!(max_quality, quality::HEALTH_MAX | quality::VIGOR_MAX) {
        // Focus's greatest is a base of 100 and the character's own focus quality above it.
        #[allow(clippy::cast_precision_loss)]
        let base = own_greatest(s, p, max_quality) as f32;
        return dereth_primitives::num::to_i32((base + add) * mult);
    }
    #[allow(clippy::cast_precision_loss)]
    let own = quals::int(&p.qualities, max_quality).unwrap_or(100) as f32;
    let changed = dereth_primitives::num::to_i32((own + add) * mult);
    let vitae = quals::float(&p.qualities, crate::death::vitae_q::VITAE).unwrap_or(100.0);
    #[allow(clippy::cast_precision_loss)]
    let sum = (changed + added_by_skills(s, p, max_quality)) as f32;
    dereth_primitives::num::to_i32(sum * (vitae * 0.01)).max(1)
}

/// The damage a player's effects add to its hits.
#[must_use]
pub fn damage_added<S: Store>(s: &Server<S>, p: &crate::world::Player) -> i32 {
    let (add, _) = modifier(&s.effect_table, &p.play.effects, DAMAGE_ADD);
    dereth_primitives::num::to_i32(add)
}

/// What a player's effects add to its skills' costs (negative: what they take off).
#[must_use]
pub fn vigor_cost_added<S: Store>(s: &Server<S>, p: &crate::world::Player) -> f32 {
    modifier(&s.effect_table, &p.play.effects, VIGOR_COST_ADD).0
}

/// Put an effect on a player: what it does, as cast. Returns whether it did anything.
pub fn apply<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    state: u32,
    cast: Cast,
    clock: Clock,
) -> bool {
    apply_on(s, net, On::Player(world), state, cast, clock)
}

/// Put an effect on a player or a creature: what it does, as cast. Returns whether it did
/// anything (a creature that is gone or dead takes nothing; quests and recipes are players').
pub fn apply_on<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    state: u32,
    cast: Cast,
    clock: Clock,
) -> bool {
    if let On::Player(world) = on {
        // The world's rows give a points bonus its amount: the install's record has none.
        if crate::kingdom_skills::points_bonus(s, net, world, state) {
            if let Some(fx) = s.effect_table.get(state).map(|d| d.fx).filter(|f| *f != 0) {
                show_fx(s, net, world, fx);
            }
            return true;
        }
    }
    let Some(def) = s.effect_table.get(state).cloned() else {
        s.unhandled
            .note(format!("an effect {state:08X} the server does not know"));
        return false;
    };
    if !present(s, on) {
        return false;
    }
    reply_to(s, net, on, &def, cast, clock);
    if warded(s, on, &def) {
        return false;
    }
    if let (On::Player(world), None) = (on, cast.lasts) {
        let raises = raises_for_good(&def, cast.spellcraft);
        if !raises.is_empty() {
            raise_for_good(s, net, world, &raises);
            if def.fx != 0 {
                show_fx(s, net, world, def.fx);
            }
            return true;
        }
    }
    match (&def.kind, on) {
        (Kind::InstantVital { flags, change }, On::Player(world)) => {
            let amount =
                dereth_primitives::num::floor_to_i32(change.at(cast.spellcraft).unwrap_or(0.0));
            heal(s, net, world, &def, (*flags, amount), cast, clock);
            true
        }
        (Kind::InstantVital { flags, change }, On::Creature(id)) => {
            let amount =
                dereth_primitives::num::floor_to_i32(change.at(cast.spellcraft).unwrap_or(0.0));
            if def.fx != 0 {
                show_fx_on(s, net, on, def.fx);
            }
            if flags & vital::HEALTH != 0 {
                let amount = heal_scaled(s, on, vital::HEALTH, amount);
                creature_health(s, net, id, amount, cast.caster, clock);
            }
            if flags & vital::VIGOR != 0 {
                if let Some(t) = s.things.get_mut(id).filter(|t| t.alive()) {
                    t.vigor = (t.vigor + amount).clamp(0, t.max_vigor.max(0));
                }
            }
            true
        }
        (
            Kind::VitalTransfer {
                flags,
                target,
                caster,
            },
            _,
        ) => {
            transfer(s, net, on, &def, (*flags, target, caster), cast, clock);
            true
        }
        (Kind::Quest { quest, update }, On::Player(world)) => {
            let act = Move::of_update(*update);
            let e = crate::quests::QuestEffect { quest: *quest, act };
            crate::quests::moves(s, net, world, e, true, clock);
            true
        }
        // A teleport is no record: its target goes when its time is up (2017: 10.0 s after the
        // effect was put on, with no add of it told).
        (Kind::Teleport(to), On::Player(world)) => {
            let after = def.duration.at(cast.spellcraft).unwrap_or(0.0);
            s.after(
                clock,
                f64::from(after),
                crate::Timer::SentAway { world, to: *to },
            );
            true
        }
        (Kind::GrantRecipe(recipe), On::Player(world)) => {
            crate::craft::learn(s, net, world, *recipe, clock);
            if def.fx != 0 {
                show_fx(s, net, world, def.fx);
            }
            if let (Some(name), Some(line)) = (def.name, recipe_line(&s.effect_table, state, cast))
            {
                let giver = cast.giver.and_then(|(_, g)| g);
                progress::private(net, world, &applied(line, name, giver));
            }
            true
        }
        (Kind::RemoveRecipe(recipe), On::Player(world)) => {
            crate::craft::forget(s, net, world, *recipe);
            true
        }
        // A craft experience reward: its amount at the spellcraft it is put on at, whole.
        (Kind::CraftExperience(points), On::Player(world)) => {
            let points = points.at(cast.spellcraft).unwrap_or(0.0).max(0.0).floor();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            crate::craft::give_pool(s, net, world, points as u64);
            if def.fx != 0 {
                show_fx(s, net, world, def.fx);
            }
            true
        }
        // The appearance played is the one the effect's own data names.
        (Kind::VitaeTap(share), On::Player(world)) => {
            crate::death::tap_vitae(s, net, world, *share);
            if def.fx != 0 {
                show_fx(s, net, world, def.fx);
            }
            true
        }
        // The appearance plays on each player whose vitae it raises. A drawn amount is drawn once
        // for the putting on.
        (Kind::VitaeRestore(r), On::Player(world)) => {
            let mut to = vec![world];
            if r.fellows {
                to.extend(crate::fellowship::fellows_in_world(s, world));
            }
            let points = r.drawn(|n| s.rng.below(n));
            for w in to {
                if crate::death::restore_vitae(s, net, w, points) && def.fx != 0 {
                    show_fx(s, net, w, def.fx);
                }
            }
            true
        }
        // One effect drawn by weight comes on in its place, at the spellcraft it was cast at, on
        // its player and its fellows alike (within its reach of the player, out of portal space,
        // where it has one); its own appearance plays on its player.
        (Kind::Pick(pick), On::Player(world)) => {
            let Some(drawn) = pick.drawn(|n| {
                #[allow(clippy::cast_possible_truncation)]
                let r = s.rng.below(n as usize) as u32;
                r
            }) else {
                return false;
            };
            if def.fx != 0 {
                show_fx(s, net, world, def.fx);
            }
            let mut to = vec![world];
            if pick.fellows {
                let near = |f: &ConnId| {
                    pick.reach.is_none_or(|reach| {
                        let (Some(me), Some(them)) = (s.players.get(&world), s.players.get(f))
                        else {
                            return false;
                        };
                        them.trip.is_none()
                            && crate::presence::distance(&me.position, &them.position)
                                .is_some_and(|d| f64::from(d) <= f64::from(reach))
                    })
                };
                let fellows: Vec<ConnId> = crate::fellowship::fellows_in_world(s, world)
                    .into_iter()
                    .filter(near)
                    .collect();
                to.extend(fellows);
            }
            let mut did = false;
            for w in to {
                did |= apply_on(s, net, On::Player(w), drawn, cast, clock);
            }
            did
        }
        (Kind::Reset(kind), On::Player(world)) => {
            crate::skills::grant_reset(s, net, world, *kind);
            true
        }
        (Kind::Untrains, On::Player(world)) => crate::skills::untrained_at_once(s, net, world),
        // A skill trained is told as 2017's were: the repository and the skill, then the effect's
        // own line of its table naming the effect and who gave it (none if its table holds none,
        // or if it is cast quiet), then its appearance. A player who holds the skill already gains
        // nothing and is told nothing.
        (Kind::GrantSkill(skill), On::Player(world)) => {
            if !crate::skills::trained_for_good(s, net, world, *skill) {
                return false;
            }
            let line = s.effect_table.line(state).filter(|_| !cast.quiet);
            if let (Some(name), Some(line)) = (def.name, line) {
                let giver = cast.giver.and_then(|(_, g)| g);
                progress::private(net, world, &applied(line, name, giver));
            }
            if def.fx != 0 {
                show_fx(s, net, world, def.fx);
            }
            true
        }
        // The items an effect gives are made in its player's pack as the server's gift, told by
        // nothing but their arrival (2017: 7 of 7 such gifts, each a gift's move with no line of
        // its own).
        (Kind::GrantItem(g), On::Player(world)) => {
            if crate::inventory::give(s, net, world, g.template, g.count).is_none() {
                return false;
            }
            if def.fx != 0 {
                show_fx(s, net, world, def.fx);
            }
            true
        }
        // What a rule says an effect places stands at its player.
        (Kind::Places(p), On::Player(world)) => {
            crate::placing::place(s, net, world, p.clone(), clock).is_some()
        }
        // A dispel takes off every record its target holds of the effects it names, as each would
        // go at its end; nothing comes back of itself.
        (Kind::Impulse { speed, ways }, On::Player(world)) => {
            push(
                s,
                net,
                world,
                (*ways, speed.at(cast.spellcraft).unwrap_or(0.0)),
                cast.caster,
                clock,
            );
            true
        }
        // A creature's body is the clients' to move, and the server keeps no flight of its own.
        (Kind::Impulse { .. }, On::Creature(_)) => true,
        (Kind::Dispel(list), _) => {
            let gone: Vec<u32> = records_of(s, on)
                .iter()
                .filter(|e| list.contains(&e.state))
                .map(|e| e.eid)
                .collect();
            for eid in gone {
                remove_on(s, net, on, eid);
            }
            if def.fx != 0 {
                show_fx_on(s, net, on, def.fx);
            }
            true
        }
        // A taunt counts by its share at the spellcraft it is cast at (a skill's rating). A detaunt
        // the world gives a chance of it may instead make the creature drop all its threat on its
        // caster.
        (Kind::Taunt(share), On::Creature(id)) => {
            let share = share.at(cast.spellcraft).unwrap_or(0.0);
            let drops = s.effect_table.drops_threat.get(&def.state).copied();
            if drops.is_some_and(|c| share < 0.0 && s.rng.chance(c)) {
                crate::ai::drops_threat(s, net, id, cast.caster, clock.local.0);
            } else {
                crate::ai::taunted(s, id, cast.caster, share, clock.local.0);
            }
            true
        }
        (
            Kind::Quest { .. } | Kind::GrantRecipe(_) | Kind::RemoveRecipe(_) | Kind::Teleport(_),
            On::Creature(_),
        )
        | (Kind::Taunt(_), On::Player(_))
        | (
            Kind::VitaeTap(_)
            | Kind::VitaeRestore(_)
            | Kind::Pick(_)
            | Kind::Reset(_)
            | Kind::Untrains
            | Kind::GrantSkill(_)
            | Kind::GrantItem(_)
            | Kind::Places(_),
            On::Creature(_),
        )
        | (Kind::Aura(_), _) => false,
        // A pet is summoned as its skill's use ends ([`crate::pets`]), never as an effect; a
        // recall is its skill's trip, or its quest update's ([`crate::skill_use::effect_recall`]).
        (Kind::Pet { .. } | Kind::Recall(_) | Kind::Resurrect { .. }, _) => false,
        (Kind::Combo(c), _) => {
            combine(s, net, on, &def, c, cast, clock);
            true
        }
        (Kind::Text(text), On::Player(world)) => show_text(s, net, world, *text),
        (Kind::Text(_), On::Creature(_)) => false,
        (Kind::Instants(_), _) => {
            if def.fx != 0 {
                show_fx_on(s, net, on, def.fx);
            }
            let mut did = false;
            for each in chained(&s.effect_table, state) {
                did |= apply_on(s, net, on, each, cast, clock);
            }
            did
        }
        (
            Kind::Other
            | Kind::Immunity { .. }
            | Kind::Counter { .. }
            | Kind::Reply { .. }
            | Kind::Watcher(_)
            | Kind::Ward { .. },
            _,
        ) if !def.lasts() && cast.lasts.is_none() => false,
        _ => {
            add_on(s, net, on, &def, cast, Shape::TIMED, clock);
            true
        }
    }
}

/// The variable a text effect's text names its player with.
pub const TEXT_NAME: u32 = 0x9D06_6C50;

/// Show a player a text effect's text, its name as the variable: in its chat as the text's kind, or
/// in a box of its own. Whether it was shown.
fn show_text<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    text: crate::effect_defs::Text,
) -> bool {
    use crate::effect_defs::text_how;
    let Some(p) = s.players.get(&world) else {
        return false;
    };
    let name = crate::player::world_name(&p.name, p.sex);
    let words = progress::text_with(
        text.words,
        vec![progress::nested(
            TEXT_NAME,
            TextInfo {
                has_literal: 1,
                literal: Some(name.encode_utf16().collect()),
                ..TextInfo::default()
            },
        )],
    );
    let m = if text.how & text_how::POPUP != 0 {
        session::call(
            crate::popups::DISPLAY_MESSAGE,
            &[Arg::Int(0), crate::chat::text_arg(words)],
        )
        .expect("a string reference packs")
    } else if text.how & text_how::CHAT != 0 {
        crate::chat::show_text(text.kind, words)
    } else {
        return false;
    };
    progress::private(net, world, &m);
    true
}

/// The quality of a vital's own level a change names (type 4), and the greatest it is held in:
/// health's and vigor's.
const RAISED_LEVELS: [(u32, u32); 2] = [
    (0x4_0100, quality::HEALTH_MAX),
    (0x4_0101, quality::VIGOR_MAX),
];

/// What an effect with no duration adds to a vital's own level, by the greatest it is held in:
/// each change that adds to health's or vigor's level, a whole number. Such an effect raises the
/// greatest for good, as the vital's level is what each level-up builds on; its other changes (to
/// the greatest the level makes) follow from that and count for nothing more. None for any other
/// effect (2017: the one such effect, a quest's +50 vigor, came on the greatest itself in 3 of 3
/// completions, with no record, and stayed through every later level-up; no other greatest of
/// health or vigor changed outside a level-up).
#[must_use]
pub fn raises_for_good(def: &EffectDef, spellcraft: f32) -> Vec<(u32, i32)> {
    if !def.duration.is_empty() {
        return Vec::new();
    }
    def.numeric_changes(spellcraft)
        .into_iter()
        .filter(|(_, flags, _)| {
            flags & crate::effect_defs::numeric::ADD != 0
                && flags
                    & (crate::effect_defs::numeric::MULTIPLY
                        | crate::effect_defs::numeric::OVERRIDE)
                    == 0
        })
        .filter_map(|(stat, _, m)| {
            RAISED_LEVELS
                .iter()
                .find(|(level, _)| *level == stat)
                .map(|(_, greatest)| (*greatest, dereth_primitives::num::to_i32(m)))
        })
        .collect()
}

/// Add to a player's greatest vitals for good, each sent; its current vitals stay as they are.
fn raise_for_good<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    raises: &[(u32, i32)],
) {
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    for &(greatest, by) in raises {
        let now = quals::int(&p.qualities, greatest)
            .unwrap_or(100)
            .saturating_add(by);
        quals::set_int(&mut p.qualities, greatest, now);
        progress::send_int(net, world, greatest, now);
    }
    crate::world::keep_player(s, world);
}

/// A character's records of effects that raise a vital's level for good, as it comes back (kept
/// as records before they were added to the greatest): each added to its greatest and the record
/// dropped. Whether any was.
pub fn raised_for_good_on_entry(
    table: &EffectTable,
    play: &mut crate::state::PlayState,
    qualities: &mut Vec<u8>,
) -> bool {
    let mut any = false;
    play.effects.retain(|e| {
        let raises = table
            .get(e.state)
            .map(|d| raises_for_good(d, e.spellcraft))
            .unwrap_or_default();
        for &(greatest, by) in &raises {
            let now = quals::int(qualities, greatest)
                .unwrap_or(100)
                .saturating_add(by);
            quals::set_int(qualities, greatest, now);
        }
        any |= !raises.is_empty();
        raises.is_empty()
    });
    any
}

/// The effects a chain of them puts on, in its order: a chain held in it by its own (each chain
/// once, so a chain that holds itself ends).
#[must_use]
pub fn chained(table: &EffectTable, state: u32) -> Vec<u32> {
    fn walk(table: &EffectTable, state: u32, seen: &mut Vec<u32>, out: &mut Vec<u32>) {
        if seen.contains(&state) {
            return;
        }
        seen.push(state);
        let Some(Kind::Instants(list)) = table.get(state).map(|d| &d.kind) else {
            return;
        };
        for &each in list {
            if matches!(table.get(each).map(|d| &d.kind), Some(Kind::Instants(_))) {
                walk(table, each, seen, out);
            } else {
                out.push(each);
            }
        }
    }
    let mut out = Vec::new();
    walk(table, state, &mut Vec::new(), &mut out);
    out
}

/// Does a ward its target holds keep this effect off (one of its classes, or one of the effects it
/// names)? The top of each class of ward draws, by its chance at its spellcraft. A use's own effects come on in the order its data lists them, the ward
/// after what it would keep off, so it doesn't keep off its own.
fn warded<S: Store>(s: &mut Server<S>, on: On, def: &EffectDef) -> bool {
    let chances: Vec<f32> = applying(&s.effect_table, records_of(s, on))
        .into_iter()
        .filter_map(|r| match &s.effect_table.get(r.state)?.kind {
            Kind::Ward {
                classes,
                effects,
                chance,
            } if (classes.is_empty() && effects.is_empty())
                || classes.contains(&def.eq_class)
                || effects.contains(&def.state) =>
            {
                chance.at(r.spellcraft)
            }
            _ => None,
        })
        .collect();
    chances.into_iter().any(|c| s.rng.chance(c))
}

/// A harmful effect comes at its target from another: each reply the target holds may answer, by its
/// chance at its spellcraft, with its effect on who sent it, whether or not a ward keeps this one
/// off. An answer isn't answered. No recording holds a holder of one: their lists and chances are
/// the data's, and the rest our choice, the harmful alone being answered so that helping a holder
/// costs nothing.
fn reply_to<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    def: &EffectDef,
    cast: Cast,
    clock: Clock,
) {
    if cast.answers || def.internal_flags & crate::effect_defs::HARMFUL == 0 {
        return;
    }
    let holder = match on {
        On::Player(world) => s.players.get(&world).map_or(0, |p| p.character),
        On::Creature(id) => id,
    };
    if cast.caster == holder {
        return;
    }
    let replies: Vec<(u32, f32, EffectState)> = applying(&s.effect_table, records_of(s, on))
        .into_iter()
        .filter_map(|r| match &s.effect_table.get(r.state)?.kind {
            Kind::Reply {
                effect,
                chance,
                classes,
            } if classes.is_empty() || classes.contains(&def.eq_class) => {
                Some((*effect, chance.at(r.spellcraft)?, *r))
            }
            _ => None,
        })
        .collect();
    let source = conn_of(s, cast.caster).map_or(On::Creature(cast.caster), On::Player);
    for (effect, chance, record) in replies {
        if s.rng.chance(chance) {
            let answer = Cast {
                caster: holder,
                spellcraft: record.spellcraft,
                pk: matches!(on, On::Player(_)),
                answers: true,
                ..Cast::default()
            };
            apply_on(s, net, source, effect, answer, clock);
        }
    }
}

/// An attack has reached a player: each force it holds is paid for, or turns off ([`forces_pay`]);
/// then each counter it holds, and each reply that watches its vitals change, may answer, by its
/// chance at its spellcraft, with its effect on the attacker. An effect's harm over time is no
/// attack.
pub fn answer_attack<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    by: u64,
    clock: Clock,
) {
    forces_pay(s, net, world);
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let me = p.character;
    let counters: Vec<(u32, f32, f32, u64, bool)> = p
        .play
        .effects
        .iter()
        .filter_map(|r| {
            let d = s.effect_table.get(r.state)?;
            match &d.kind {
                Kind::Counter { effect, chance } => {
                    let at = chance.at(r.spellcraft)?;
                    Some((*effect, at, r.spellcraft, r.item, false))
                }
                Kind::Reply { effect, chance, .. }
                    if d.internal_flags & crate::effect_defs::WATCHES_VITALS != 0 =>
                {
                    let at = chance.at(r.spellcraft)?;
                    Some((*effect, at, r.spellcraft, r.item, true))
                }
                _ => None,
            }
        })
        .collect();
    for (effect, chance, spellcraft, item, answers) in counters {
        if !s.rng.chance(chance) {
            continue;
        }
        let on = conn_of(s, by).map_or(On::Creature(by), On::Player);
        let cast = Cast {
            caster: me,
            spellcraft,
            pk: true,
            item,
            answers,
            ..Cast::default()
        };
        apply_on(s, net, on, effect, cast, clock);
    }
}

/// The vitals a force may cost (its quality and its greatest's): vigor and focus. No force of the
/// data asks health.
const FORCE_VITALS: [(u32, u32); 2] = [
    (quality::VIGOR, quality::VIGOR_MAX),
    (quality::FOCUS, quality::FOCUS_MAX),
];

/// An attack has reached a player: each force it holds costs its price at its spellcraft, the vital
/// sent; one whose price the player can't pay in full turns off instead ([`force_off`]).
fn forces_pay<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let held: Vec<(EffectState, crate::effect_defs::Force)> = p
        .play
        .effects
        .iter()
        .filter_map(|r| Some((*r, s.effect_table.force(r.state)?.clone())))
        .collect();
    for (record, force) in held {
        let Some(&(cur, max_quality)) = FORCE_VITALS.iter().find(|(q, _)| *q == force.vital) else {
            continue;
        };
        let Some(p) = s.players.get(&world) else {
            return;
        };
        let max = max_vital(s, p, max_quality).max(1);
        let was = quals::int(&p.qualities, cur).unwrap_or(max);
        let cost = force.cost(record.spellcraft);
        if was < cost {
            force_off(s, net, world, record);
        } else if cost > 0 {
            if let Some(p) = s.players.get_mut(&world) {
                quals::set_int(&mut p.qualities, cur, was - cost);
            }
            progress::send_int(net, world, cur, was - cost);
        }
    }
}

/// A force's record turns off as its skill turned off by a use would, without the use: the skill's
/// toggle off, the record taken off and its appearance stopped, "You stop …" with the skill's name.
fn force_off<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, record: EffectState) {
    let skill = s
        .skill_table
        .skills
        .iter()
        .find(|(_, d)| record.skill != 0 && d.state == record.skill)
        .map(|(id, d)| (*id, d.name));
    if let Some((id, _)) = skill {
        progress::private(net, world, &toggle_call(false, id));
    }
    toggled_records_off(s, net, world, &[record]);
    if let Some((_, name)) = skill {
        progress::private(net, world, &toggled_off_text(name));
    }
}

/// A toggled skill whose record this is turns off, all its records with it, as a use would turn it
/// off, without the use: the toggle off, its records taken off (an aura's with its pulses') with
/// their appearances stopped, "You stop …" with the skill's name. The skill is the one the player
/// holds whose own effects name the record.
fn toggled_skill_off<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    record: EffectState,
) {
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let held = crate::skills::held(&starting, &p.play.skills);
    let skill = held.iter().find_map(|h| {
        let d = s.skill_table.skills.get(&h.skill)?;
        let u = d.usage.as_ref()?;
        (d.flags & crate::skills::flag::TOGGLE != 0
            && d.state == record.skill
            && u.user_effects.contains(&record.state))
        .then(|| (h.skill, d.name, d.state, u.user_effects.clone()))
    });
    let Some((id, name, state, effects)) = skill else {
        force_off(s, net, world, record);
        return;
    };
    progress::private(net, world, &toggle_call(false, id));
    let records = toggled_held(s, world, state, &effects);
    toggled_records_off(s, net, world, &records);
    progress::private(net, world, &toggled_off_text(name));
}

/// "You stop …", a toggled skill's name in it.
#[must_use]
pub fn toggled_off_text(name: (u32, u32)) -> ServerMessage {
    let text = progress::text_with(
        toggled_off::TEXT,
        vec![progress::nested(
            toggled_off::SKILL_VAR,
            progress::text(name),
        )],
    );
    crate::chat::show_text(2, text)
}

/// What an attack's harm comes to once its target's effects have watched it: what is left of it
/// (below nothing, it heals), and what goes back to the attacker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Harm {
    pub left: i32,
    pub back: i32,
}

impl Harm {
    /// Harm no effect has touched.
    #[must_use]
    pub const fn plain(left: i32) -> Self {
        Self { left, back: 0 }
    }
}

/// A side of a watcher, drawn: nothing unless its chance comes up, else its amount at the spellcraft
/// plus up to its spread.
fn drawn<S: Store>(s: &mut Server<S>, side: &crate::effect_defs::Share, spellcraft: f32) -> f32 {
    if !s.rng.chance(side.chance) {
        return 0.0;
    }
    side.amount.at(spellcraft).unwrap_or(0.0) + s.rng.between(0.0, side.spread)
}

/// What the watchers a target holds make of an attack's harm, drawn as the attack is told: the top
/// of each class, the higher classes first, each seeing what those before it left. Each takes
/// from the harm and sends back, by its own draws, what its amounts come to of the harm it saw,
/// rounded up (2017: 317 of 317 strikes on a wearer of a fifth, 360 sending back 72, so reckoned in
/// single precision; two classes add, a tenth and 0.19 sending back 0.3). Sending back a player's
/// attack is multiplied by what the watcher says for that. A creature is not healed by it. What
/// is left is not stopped at nothing: an amount larger than the harm heals (2017: a strike told as
/// 106 health gained).
pub fn answer_harm<S: Store>(s: &mut Server<S>, on: On, harm: i32, by_a_player: bool) -> Harm {
    let mut watchers: Vec<(u32, crate::effect_defs::Watcher, f32)> =
        applying(&s.effect_table, records_of(s, on))
            .into_iter()
            .filter_map(|r| {
                let d = s.effect_table.get(r.state)?;
                match &d.kind {
                    Kind::Watcher(w) => Some((d.eq_class, (**w).clone(), r.spellcraft)),
                    _ => None,
                }
            })
            .collect();
    watchers.sort_by_key(|w| std::cmp::Reverse(w.0));
    let (mut left, mut back) = (harm, 0);
    for (_, w, spellcraft) in watchers {
        let mut sent = drawn(s, &w.sends_back, spellcraft);
        if by_a_player {
            sent *= w.against_a_player;
        }
        let absorbed = drawn(s, &w.absorbs, spellcraft);
        if !w.watches || left <= 0 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let of = if w.shares { left as f32 } else { 1.0 };
        back += dereth_primitives::num::to_i32((of * sent).ceil());
        left -= dereth_primitives::num::to_i32((of * absorbed).ceil());
    }
    if matches!(on, On::Creature(_)) {
        left = left.max(0);
    }
    Harm { left, back }
}

/// What is left of harm an effect does a target once the watchers it holds that watch effects' harm
/// have taken from it: the top of each class, the higher classes first, each drawing as it does of an
/// attack and taking its amount of what those before it left, rounded up, never below nothing. None
/// sends any back. Only watchers that watch effects' harm draw.
pub fn effect_harm_left<S: Store>(s: &mut Server<S>, on: On, harm: i32) -> i32 {
    let mut watchers: Vec<(u32, crate::effect_defs::Watcher, f32)> =
        applying(&s.effect_table, records_of(s, on))
            .into_iter()
            .filter_map(|r| {
                let d = s.effect_table.get(r.state)?;
                match &d.kind {
                    Kind::Watcher(w) if w.effects => {
                        Some((d.eq_class, (**w).clone(), r.spellcraft))
                    }
                    _ => None,
                }
            })
            .collect();
    watchers.sort_by_key(|w| std::cmp::Reverse(w.0));
    let mut left = harm;
    for (_, w, spellcraft) in watchers {
        let absorbed = drawn(s, &w.absorbs, spellcraft);
        if left <= 0 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let of = if w.shares { left as f32 } else { 1.0 };
        left -= dereth_primitives::num::to_i32((of * absorbed).ceil());
    }
    left.max(0)
}

/// What a target's effects sent back reaches its attacker: a player loses that health, and may die
/// of it; a creature or a pet is hurt by the target (2017: where it took a fifth of a creature's
/// health or more, 17 kills, the attacks alone came to 0.89 of it, with what went back 1.14; a
/// player's health fell by it, 51 of 98 alone between two updates).
pub(crate) fn harm_back<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    attacker: u64,
    target: u64,
    back: i32,
    clock: Clock,
) {
    if back <= 0 {
        return;
    }
    if let Some(world) = conn_of(s, attacker) {
        if s.players
            .get(&world)
            .is_some_and(|p| p.trip.is_some() || crate::combat::is_dead(p))
        {
            return;
        }
        let (share, was) = crate::combat::lose_health(s, net, world, back);
        crate::combat::wounded(s, net, attacker, share, was);
        crate::combat::after_hurt(s, net, world, target, clock);
    } else if s
        .things
        .get(attacker)
        .is_some_and(crate::things::Thing::alive)
    {
        if conn_of(s, target).is_some() {
            crate::combat::hurt_creature(s, net, attacker, target, back, clock);
        } else {
            crate::pets::struck(s, net, attacker, (target, 0), back, clock);
        }
    }
}

/// Is the one an effect is put on there (a player in the world, a creature alive)?
fn present<S: Store>(s: &Server<S>, on: On) -> bool {
    match on {
        On::Player(world) => s.players.contains_key(&world),
        On::Creature(id) => s.things.get(id).is_some_and(|t| t.alive()),
    }
}

/// The world connection of the player with this character, if it is in the world.
fn conn_of<S: Store>(s: &Server<S>, character: u64) -> Option<ConnId> {
    s.players
        .iter()
        .find(|(_, p)| p.character == character)
        .map(|(c, _)| *c)
}

/// The records on a player or a creature.
#[must_use]
pub fn records_of<S: Store>(s: &Server<S>, on: On) -> &[EffectState] {
    match on {
        On::Player(world) => s
            .players
            .get(&world)
            .map_or(&[][..], |p| p.play.effects.as_slice()),
        On::Creature(id) => s
            .creature_effects
            .on
            .get(&id)
            .map_or(&[][..], Vec::as_slice),
    }
}

fn records_mut<S: Store>(s: &mut Server<S>, on: On) -> Option<&mut Vec<EffectState>> {
    match on {
        On::Player(world) => s.players.get_mut(&world).map(|p| &mut p.play.effects),
        On::Creature(id) => Some(s.creature_effects.on.entry(id).or_default()),
    }
}

/// Does one of these records show this appearance?
fn shows<S: Store>(s: &Server<S>, records: &[EffectState], fx: u32) -> bool {
    records
        .iter()
        .any(|e| s.effect_table.get(e.state).is_some_and(|d| d.fx == fx))
}

/// Play an effect's appearance on a player for all who see it.
fn show_fx<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, fx: u32) {
    show_fx_on(s, net, On::Player(world), fx);
}

/// Play an effect's appearance on a player or a creature for all who see it.
fn show_fx_on<S: Store>(s: &mut Server<S>, net: &mut ServerNet, on: On, fx: u32) {
    let Some((id, sender)) = stamp_on(s, on) else {
        return;
    };
    let m = ServerMessage::DoFx(ObjectEvent {
        sender,
        action: Fx { fx, scalar: 1.0 },
    });
    crate::combat::to_all_seeing(s, net, id, &m);
}

/// Stop an effect's appearance on a player or a creature for all who see it.
fn stop_fx_on<S: Store>(s: &mut Server<S>, net: &mut ServerNet, on: On, fx: u32) {
    let Some((id, sender)) = stamp_on(s, on) else {
        return;
    };
    let m = ServerMessage::StopFx(ObjectEvent {
        sender,
        action: Word(fx),
    });
    crate::combat::to_all_seeing(s, net, id, &m);
}

/// The object an event about a player or a creature names, with its next visual stamp.
fn stamp_on<S: Store>(
    s: &mut Server<S>,
    on: On,
) -> Option<(u64, auberean_protocol::types::ObjectStamp)> {
    match on {
        On::Player(world) => {
            let p = s.players.get_mut(&world)?;
            let id = p.character;
            Some((id, crate::combat::player_event(p, ()).sender))
        }
        On::Creature(id) => {
            s.things.get(id)?;
            Some((id, crate::inventory::visual(s, id)))
        }
    }
}

/// An instant change to a player's vitals: its appearance, then for health the healed one's story
/// of it and its health when it changed (and how wounded it shows); for vigor or focus, that vital
/// alone, when it changed.
fn heal<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    def: &EffectDef,
    (flags, amount): (u32, i32),
    cast: Cast,
    clock: Clock,
) {
    if def.fx != 0 {
        show_fx(s, net, world, def.fx);
    }
    for (bit, cur, max) in [
        (vital::HEALTH, quality::HEALTH, quality::HEALTH_MAX),
        (vital::VIGOR, quality::VIGOR, quality::VIGOR_MAX),
        (vital::FOCUS, quality::FOCUS, quality::FOCUS_MAX),
    ] {
        if flags & bit != 0 {
            // A heal that comes with an effect is what its target holds that scales heals makes it.
            let amount = heal_scaled(s, On::Player(world), bit, amount);
            change_vital(
                s,
                net,
                world,
                (cur, max),
                amount,
                (cast.caster, cast.pk),
                clock,
            );
        }
    }
}

/// A transfer: its target's vital changes by its number at the spellcraft, then its caster's (when
/// still in the world) by its share of what the target's really changed, a creature's health
/// alone.
fn transfer<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    def: &EffectDef,
    (flags, target, caster): (u32, &crate::effect_defs::Scale, &crate::effect_defs::Scale),
    cast: Cast,
    clock: Clock,
) {
    use crate::effect_defs::transfer as t;
    let pick = |health: u32, vigor: u32| {
        (if flags & health != 0 {
            vital::HEALTH
        } else {
            0
        }) | (if flags & vigor != 0 { vital::VIGOR } else { 0 })
    };
    let change = dereth_primitives::num::floor_to_i32(target.at(cast.spellcraft).unwrap_or(0.0));
    let moved = change_by(
        s,
        net,
        on,
        def,
        pick(t::TARGET_HEALTH, t::TARGET_VIGOR),
        change,
        cast,
        clock,
    );
    #[allow(clippy::cast_precision_loss)]
    let back = dereth_primitives::num::floor_to_i32(
        caster.at(cast.spellcraft).unwrap_or(0.0) * moved.unsigned_abs() as f32,
    );
    let by = s
        .players
        .iter()
        .find(|(_, p)| p.character == cast.caster)
        .map(|(c, _)| On::Player(*c))
        .or_else(|| {
            s.things
                .get(cast.caster)
                .filter(|t| t.alive() && t.creature.is_some())
                .map(|_| On::Creature(cast.caster))
        });
    if let (Some(by), true) = (by, back != 0) {
        let quiet = EffectDef {
            fx: 0,
            ..def.clone()
        };
        let bits = pick(t::CASTER_HEALTH, t::CASTER_VIGOR);
        change_by(s, net, by, &quiet, bits, back, cast, clock);
    }
}

/// A vital of a player or a creature (a creature's health alone) as it stands; none when gone.
fn vital_now<S: Store>(s: &Server<S>, on: On, bits: u32) -> i32 {
    match on {
        On::Player(world) => s.players.get(&world).map_or(0, |p| {
            let q = if bits & vital::HEALTH != 0 {
                quality::HEALTH
            } else {
                quality::VIGOR
            };
            crate::quals::int(&p.qualities, q).unwrap_or(0)
        }),
        On::Creature(id) => s
            .things
            .get(id)
            .filter(|t| bits & vital::HEALTH != 0 && t.alive())
            .map_or(0, |t| t.health),
    }
}

/// Change a vital of a player or a creature by an amount, as an instant change does: what it
/// really changed by.
#[allow(clippy::too_many_arguments)]
fn change_by<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    def: &EffectDef,
    bits: u32,
    amount: i32,
    cast: Cast,
    clock: Clock,
) -> i32 {
    if bits == 0 || amount == 0 {
        return 0;
    }
    let before = vital_now(s, on, bits);
    match on {
        On::Player(world) => heal(s, net, world, def, (bits, amount), cast, clock),
        On::Creature(id) => {
            if bits & vital::HEALTH != 0 {
                let amount = heal_scaled(s, on, vital::HEALTH, amount);
                creature_health(s, net, id, amount, cast.caster, clock);
            }
        }
    }
    vital_now(s, on, bits) - before
}

/// The story of a change to a creature's or a player's health, told by it: its caster's, one hook
/// (kind 1, the one changed, a hit, the change).
fn health_story(
    sender: auberean_protocol::types::ObjectStamp,
    caster: u64,
    amount: i32,
) -> ServerMessage {
    let mut hook = StoryHook {
        bits: HEAL_HOOK,
        target: sender.id,
        ..StoryHook::default()
    };
    hook.numbers[0] = Outcome::Hit.code().cast_signed();
    hook.numbers[3] = amount;
    ServerMessage::DoStory(ObjectEvent {
        sender,
        action: PhysicsStory {
            bits: PhysicsStory::ATTACKER,
            attacker: caster,
            hooks: vec![hook],
            ..PhysicsStory::default()
        },
    })
}

/// Change a creature's health by an amount: its story of it, then a hurt (which may kill it) or a
/// heal (not past its greatest health). Harm is what its watchers of effects' harm leave of it
/// ([`effect_harm_left`]); none left, nothing is told.
pub(crate) fn creature_health<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    amount: i32,
    caster: u64,
    clock: Clock,
) {
    let Some(alive) = s.things.get(id).map(crate::things::Thing::alive) else {
        return;
    };
    // What its watchers of effects' harm take is never told.
    let amount = if alive && amount < 0 {
        -effect_harm_left(s, On::Creature(id), -amount)
    } else {
        amount
    };
    if amount == 0 || (!alive && amount > 0) {
        return;
    }
    let sender = crate::inventory::visual(s, id);
    let told = health_story(sender, caster, amount);
    crate::combat::to_all_seeing(s, net, id, &told);
    // A dead creature's harm over time is still told; it changes nothing.
    if !alive {
        return;
    }
    if amount < 0 && caster == id && s.pets.is_pet(id) {
        crate::pets::hurts_itself(s, net, id, -amount, clock);
        return;
    }
    if amount < 0 {
        // A pet's effect hurts as its owner's, as its strike does.
        let by = s.pets.by_id.get(&caster).map_or(caster, |p| p.owner);
        crate::combat::hurt_creature_as(s, net, id, (by, caster), -amount, clock);
        return;
    }
    let Some(t) = s.things.get_mut(id) else {
        return;
    };
    #[allow(clippy::cast_precision_loss)]
    let was = t.health as f32 / t.max_health.max(1) as f32;
    t.health = (t.health + amount).min(t.max_health.max(t.health));
    #[allow(clippy::cast_precision_loss)]
    let share = t.health as f32 / t.max_health.max(1) as f32;
    crate::combat::wounded(s, net, id, share, was);
}

/// Is a change to a player's health harm another player did it (an effect a player cast, on
/// another; told as PK damage too, and it may kill)? 2017: every harmful change between two
/// players, 63 of 63 ticks, gave the health lost as PK damage; no creature's harm to a player did
/// (49,170 of 49,170).
fn harm_by_player(me: u64, amount: i32, (caster, pk): (u64, bool)) -> bool {
    pk && amount < 0 && caster != me
}

/// What a heal of a vital (health or vigor) that comes to its holder with an effect (not a change
/// over time it holds, nor regeneration) comes to after the records it holds that scale such
/// heals: each top record of its class in turn multiplies it by its factor at the record's
/// spellcraft, a whole number dropping what is past the point (as the library's own scaling does:
/// a heal of 100 under ×1.2 is 120, under ×0.5 then ×0.9, 45).
#[must_use]
pub fn heal_scaled<S: Store>(s: &Server<S>, on: On, which: u32, amount: i32) -> i32 {
    let mut out = amount;
    for e in applying(&s.effect_table, records_of(s, on)) {
        if let Some(Kind::HealScale { vital, factor }) =
            s.effect_table.get(e.state).map(|d| &d.kind)
        {
            if *vital == which && out > 0 {
                let by = factor.at(e.spellcraft).unwrap_or(1.0);
                // A heal is above nothing, so dropping the rest is rounding down.
                #[allow(clippy::cast_precision_loss)]
                let scaled = dereth_primitives::num::floor_to_i32(out as f32 * by);
                out = scaled;
            }
        }
    }
    out
}

/// Change a player's vital by an amount (a heal: positive), not past its greatest value; the
/// story of a health change tells the whole amount, and the vital is sent only when it changed. Harm to health is what its watchers of effects'
/// harm leave of it ([`effect_harm_left`]); none left, nothing is told. Harm another player did is
/// told as PK damage too. Harm that takes its last health kills it, the caster its killer, or none
/// for its own: 2017, 4 of 4 players a creature's effect took to no health had their death told; no
/// recording has a player's own harm do it.
fn change_vital<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    (cur, max_quality): (u32, u32),
    amount: i32,
    (caster, pk): (u64, bool),
    clock: Clock,
) {
    // What its watchers of effects' harm take is never told.
    let amount = if cur == quality::HEALTH && amount < 0 {
        let left = -effect_harm_left(s, On::Player(world), -amount);
        if left == 0 {
            return;
        }
        left
    } else if cur == quality::HEALTH && amount > 0 {
        // A heal of its health: more by its Fortitude.
        let by = s
            .players
            .get(&world)
            .map_or(1.0, |p| crate::combat_perks::heals(s, p));
        dereth_primitives::num::to_i32_f64((f64::from(amount) * by).round())
    } else {
        amount
    };
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let max = max_vital(s, p, max_quality).max(1);
    let was = quals::int(&p.qualities, cur).unwrap_or(max);
    // Harm and vigor taken by another player come to a third; a heal restores what other players
    // took at a third ([`crate::pvp`]).
    let from_player = harm_by_player(p.character, amount, (caster, pk));
    // A heal's story tells the whole heal, what it restores or not (2017: 11,496 of 11,496 heals
    // told by the healed carried their amount, 7,026 of them at full health).
    let whole = amount;
    let amount = if from_player && (cur == quality::HEALTH || cur == quality::VIGOR) {
        crate::pvp::third(amount)
    } else if amount > 0 {
        let Some(p) = s.players.get_mut(&world) else {
            return;
        };
        crate::pvp::healed(p, cur, (was, max), amount)
    } else {
        amount
    };
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let least = i32::from(cur == quality::HEALTH && p.admin.never_say_die);
    let now = (was + amount).clamp(least.min(was), max.max(was));
    let by_player = cur == quality::HEALTH && from_player;
    if cur == quality::HEALTH {
        let Some(p) = s.players.get_mut(&world) else {
            return;
        };
        let me = p.character;
        let sender = crate::combat::player_event(p, ()).sender;
        let mut told = health_story(sender, caster, if whole > 0 { whole } else { amount });
        if by_player {
            crate::combat::pk_harm(s, &mut told, me, clock.local.0);
        }
        crate::combat::to_all_seeing(s, net, me, &told);
    }
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    quals::set_int(&mut p.qualities, cur, now);
    if from_player {
        crate::pvp::harmed(p, cur, was - now);
    }
    // Only a change is sent: a heal at the greatest tells its story and nothing more (2017: 1,328
    // of 1,355 heals at full health sent no health).
    if now != was {
        progress::send_int(net, world, cur, now);
    }
    if cur == quality::HEALTH {
        let me = p.character;
        #[allow(clippy::cast_precision_loss)]
        let (share, before) = (now as f32 / max as f32, was as f32 / max as f32);
        crate::combat::wounded(s, net, me, share, before);
        if now == 0 && was > 0 {
            if caster == me {
                crate::death::player_dies(s, net, world, None, clock);
            } else {
                crate::combat::after_hurt(s, net, world, caster, clock);
            }
        }
    }
}

/// A player's health falls by so much, at most what it has, as its own harm (a hazard's): told with
/// itself as the one who harmed it, and with none left it dies, by misadventure.
pub fn own_harm<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    points: i32,
    clock: Clock,
) {
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let me = p.character;
    let max = max_vital(s, p, quality::HEALTH_MAX).max(1);
    let was = quals::int(&p.qualities, quality::HEALTH).unwrap_or(max);
    let points = points.min(was);
    if points <= 0 {
        return;
    }
    change_vital(
        s,
        net,
        world,
        (quality::HEALTH, quality::HEALTH_MAX),
        -points,
        (me, false),
        clock,
    );
}

/// Add a lasting effect as a record: its appearance first when no record shows it yet, then its
/// call (a player's), the speed when it changes it; its end at its cast time plus its timeout, and
/// its first change over time. Returns its id.
pub fn add_on<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    def: &EffectDef,
    cast: Cast,
    shape: Shape,
    clock: Clock,
) -> Option<u32> {
    if def.fx != 0 && !shows(s, records_of(s, on), def.fx) {
        show_fx_on(s, net, on, def.fx);
    }
    add_quietly(s, net, on, def, cast, shape, clock)
}

/// Is a record of this effect kept from its holder's client: an immunity's, or a countdown's its
/// data does not show?
const fn hidden(def: &EffectDef) -> bool {
    match def.kind {
        Kind::Immunity { .. } => true,
        Kind::Countdown { .. } => !def.client_visible(),
        _ => false,
    }
}

/// [`add_on`] but for the appearance, which the caller shows (or not) when it is due.
pub(crate) fn add_quietly<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    def: &EffectDef,
    cast: Cast,
    shape: Shape,
    clock: Clock,
) -> Option<u32> {
    let now = match on {
        On::Player(_) => net.game_time(clock.local),
        On::Creature(_) => clock.local.0,
    };
    // A duration with a random spread runs a part of it longer, drawn anew for each record.
    let spread = s
        .effect_table
        .duration_spreads
        .get(&def.state)
        .copied()
        .unwrap_or(0.0);
    let timeout = match (
        shape.timeout.or(cast.lasts),
        def.duration.at(cast.spellcraft),
    ) {
        (Some(t), _) => t,
        (None, Some(d)) if spread > 0.0 => d + spread * s.rng.unit(),
        (None, Some(d)) => d,
        (None, None) => f32::MAX,
    };
    let flags = record_flags(def, shape.flags, timeout);
    let speed_before = speeds_on(s, on);
    let over_time = matches!(def.kind, Kind::VitalOverTime { .. });
    let eid = match on {
        On::Player(world) => next_eid(s.players.get_mut(&world)?),
        On::Creature(_) => {
            let c = &mut s.creature_effects.counter;
            *c = c.wrapping_add(1).max(1);
            *c
        }
    };
    let e = EffectState {
        eid,
        state: def.state,
        cast: now,
        timeout,
        caster: cast.caster,
        spellcraft: cast.spellcraft,
        pk: cast.pk,
        acting: shape.acting,
        skill: cast.skill,
        item: cast.item,
        flags,
        // Filed by its definition's flags (2017: 54,046 of 54,046 records); a change over time
        // always beats.
        categories: shape.categories.unwrap_or(
            def.categories()
                | if over_time {
                    category::OVER_TIME
                } else {
                    category::ORDINARY
                },
        ),
    };
    records_mut(s, on)?.push(e);
    // The speed it brings goes just before its call (2017: 5,622 of 5,623 adds of the effects that
    // change it).
    send_speed(s, net, on, speed_before, &e);
    if let On::Player(world) = on {
        if !hidden(def) {
            progress::private(net, world, &add_call(&e));
        }
    }
    schedule_on(s, on, &e, now, clock);
    if over_time {
        let first = f64::from(s.rng.between(0.0, 1.0));
        let (wait, timer) = match on {
            On::Player(world) => (
                first * TICK_FIRST,
                Timer::EffectTick {
                    world,
                    eid,
                    since: clock.local.0,
                },
            ),
            On::Creature(creature) => (
                first * CREATURE_TICK_FIRST,
                Timer::CreatureEffectTick {
                    creature,
                    eid,
                    since: clock.local.0,
                },
            ),
        };
        // A creature's change over time runs to its end, where its last tick is (a first tick due
        // after the end is held for the end to read).
        let wait = match on {
            On::Creature(_) if f64::from(timeout) <= wait => f64::from(timeout) + 1.0,
            _ => wait,
        };
        s.after(clock, wait, timer);
    }
    make_room(s, net, on, &e);
    if let On::Player(world) = on {
        crate::world::keep_player(s, world);
    }
    Some(eid)
}

/// A record's flags as its effect's definition shapes them: one with no end is held until taken
/// off rather than timed (2017: 1,567 of 1,567 records told with no end), and one of an effect that
/// ends at logout goes then (2017: 3,171 of 3,171 records of such effects told so; none of the
/// 2,528 records a session start carried was).
#[must_use]
pub fn record_flags(def: &EffectDef, flags: u32, timeout: f32) -> u32 {
    let mut f = flags;
    if timeout >= f32::MAX && f & record_flag::NORMAL != 0 {
        f = f & !record_flag::NORMAL | record_flag::INFINITE;
    }
    if def.ends_at_logout {
        f |= record_flag::LOGOUT;
    }
    f
}

/// Does a record go when its holder leaves the world: told so, or of an effect that ends at logout
/// (a save's from before its records were told so)?
#[must_use]
pub fn goes_at_logout(table: &EffectTable, e: &EffectState) -> bool {
    e.flags & record_flag::LOGOUT != 0 || table.get(e.state).is_some_and(|d| d.ends_at_logout)
}

/// Is a record of those which a target's bounds count? An item's and a toggled skill's last while
/// what holds them does.
const fn counted(e: &EffectState) -> bool {
    e.flags & (record_flag::EQUIPPED | record_flag::TOGGLED) == 0
}

/// The record a target holds too many of now, if it does: the oldest of this one's effect from its
/// caster, else the oldest of whoever holds the most from others. Records are held oldest first.
fn one_too_many(records: &[EffectState], holder: Option<u64>, new: &EffectState) -> Option<u32> {
    let mut same = records
        .iter()
        .filter(|e| counted(e) && e.state == new.state && e.caster == new.caster);
    if same.clone().count() > MOST_OF_ONE_EFFECT {
        return same.next().map(|e| e.eid);
    }
    let holder = holder?;
    let others = || records.iter().filter(|e| counted(e) && e.caster != holder);
    if others().count() <= MOST_FROM_OTHERS {
        return None;
    }
    let mut held: HashMap<u64, usize> = HashMap::new();
    for e in others() {
        *held.entry(e.caster).or_default() += 1;
    }
    let most = held.values().copied().max()?;
    others()
        .find(|e| held.get(&e.caster) == Some(&most))
        .map(|e| e.eid)
}

/// A target takes a new record: one too many of what it holds goes, its end no longer due.
fn make_room<S: Store>(s: &mut Server<S>, net: &mut ServerNet, on: On, new: &EffectState) {
    if !counted(new) {
        return;
    }
    let holder = match on {
        On::Player(world) => s.players.get(&world).map(|p| p.character),
        On::Creature(_) => None,
    };
    let Some(eid) = one_too_many(records_of(s, on), holder, new) else {
        return;
    };
    remove_on(s, net, on, eid);
    s.timers.retain(|(_, t)| match (t, on) {
        (
            Timer::EffectEnds { world, eid: e } | Timer::EffectTick { world, eid: e, .. },
            On::Player(w),
        ) => *world != w || *e != eid,
        (
            Timer::CreatureEffectEnds { creature, eid: e }
            | Timer::CreatureEffectTick {
                creature, eid: e, ..
            },
            On::Creature(c),
        ) => *creature != c || *e != eid,
        _ => true,
    });
}

/// A character's records as it comes back: no more of them than a target holds, for a save from
/// before there was a limit. Oldest first, as they are held.
pub fn bound_kept(play: &mut crate::state::PlayState, holder: u64) {
    let mut held = Vec::new();
    for e in std::mem::take(&mut play.effects) {
        held.push(e);
        if counted(&e) {
            if let Some(eid) = one_too_many(&held, Some(holder), &e) {
                held.retain(|r| r.eid != eid);
            }
        }
    }
    play.effects = held;
}

/// Schedule a record's end, from the time now (a player's game time, a creature's world time).
fn schedule_on<S: Store>(s: &mut Server<S>, on: On, e: &EffectState, now: f64, clock: Clock) {
    if e.timeout >= f32::MAX || e.flags & record_flag::INFINITE != 0 {
        return;
    }
    let left = (e.cast + f64::from(e.timeout) - now).max(0.0);
    let t = match on {
        On::Player(world) => Timer::EffectEnds { world, eid: e.eid },
        On::Creature(creature) => Timer::CreatureEffectEnds {
            creature,
            eid: e.eid,
        },
    };
    s.after(clock, left, t);
}

/// Schedule a player's record's end, from the game time now.
fn schedule<S: Store>(s: &mut Server<S>, world: ConnId, e: &EffectState, now: f64, clock: Clock) {
    schedule_on(s, On::Player(world), e, now, clock);
}

/// The speed and acceleration scales a player or a creature moves at: a player's effects', both at
/// the operator's movement rate (so it comes to its speed in the time it would at 1); a creature's
/// speed its kind's own times its effects' (2017: a slow's end told 1.1 to a kind of 1.1, 1,186
/// times, and 1.05 to one of 1.05, 378 times; a slow of 0.653 came as 0.718 on a kind of 1.1 and
/// 0.685 on one of 1.05).
fn speeds_on<S: Store>(s: &Server<S>, on: On) -> (f32, f32) {
    let (v, a) = scales(&s.effect_table, records_of(s, on));
    match on {
        On::Player(_) => at_rate(s.cfg.rates.movement, (v, a)),
        On::Creature(id) => (v * kind_speed(s, id), a),
    }
}

/// A creature's kind's own speed scale (1 where its template sets none). A pet's speed is its own,
/// told as it follows its owner, so this leaves it at 1. A kind's acceleration scale is not read:
/// only pets' templates set one.
fn kind_speed<S: Store>(s: &Server<S>, id: u64) -> f32 {
    s.things
        .get(id)
        .filter(|t| t.summoner.is_none())
        .and_then(|t| t.creature.as_ref())
        .map_or(1.0, |c| c.stats.velocity_scale)
}

/// Speed and acceleration scales at the movement rate.
fn at_rate(rate: f64, (v, a): (f32, f32)) -> (f32, f32) {
    (crate::rates::speed(rate, v), crate::rates::speed(rate, a))
}

/// The speed and acceleration scales records give.
fn scales(table: &crate::effect_defs::EffectTable, records: &[EffectState]) -> (f32, f32) {
    let v = modifier(table, records, speed::VELOCITY);
    let a = modifier(table, records, speed::ACCELERATION);
    ((1.0 + v.0) * v.1, (1.0 + a.0) * a.1)
}

/// The speed and acceleration scales a player's effects give it (1 and 1 with none), at the
/// operator's movement rate.
#[must_use]
pub fn player_speed<S: Store>(s: &Server<S>, world: ConnId) -> (f32, f32) {
    speeds_on(s, On::Player(world))
}

/// A player's speed and acceleration scales as it is made, for itself and for others, when the
/// operator's movement rate is not 1: its effects' at the rate. At 1 a player is made as the game
/// makes it, with neither.
#[must_use]
pub fn rated_speed<S: Store>(s: &Server<S>, p: &crate::world::Player) -> Option<(f32, f32)> {
    rated(s, &p.play.effects)
}

/// [`rated_speed`] for a player entering at the game time `now`, of the records still there.
#[must_use]
pub fn rated_speed_entering<S: Store>(
    s: &Server<S>,
    p: &crate::world::Player,
    now: f64,
) -> Option<(f32, f32)> {
    let lasting: Vec<EffectState> = p
        .play
        .effects
        .iter()
        .filter(|e| lasts(&s.effect_table, e, now))
        .copied()
        .collect();
    rated(s, &lasting)
}

fn rated<S: Store>(s: &Server<S>, records: &[EffectState]) -> Option<(f32, f32)> {
    let rate = s.cfg.rates.movement;
    (!crate::rates::is_one(rate)).then(|| at_rate(rate, scales(&s.effect_table, records)))
}

/// The speed and acceleration scales a creature moves at: its kind's speed times its effects', and
/// its effects' acceleration (its kind's and 1 with none).
#[must_use]
pub fn creature_speed<S: Store>(s: &Server<S>, id: u64) -> (f32, f32) {
    speeds_on(s, On::Creature(id))
}

/// What a creature's effects make of one of its qualities (`type << 16 | quality`): the sum added
/// to it and the product multiplying it.
#[must_use]
pub fn creature_modifier<S: Store>(s: &Server<S>, id: u64, stat: u32) -> (f32, f32) {
    modifier(&s.effect_table, records_of(s, On::Creature(id)), stat)
}

/// Does a record change speed or acceleration?
fn touches_speed(table: &crate::effect_defs::EffectTable, e: &EffectState) -> bool {
    table.get(e.state).is_some_and(|d| {
        d.changes(e.spellcraft)
            .into_iter()
            .any(|(stat, _, _)| stat == speed::VELOCITY || stat == speed::ACCELERATION)
    })
}

/// Tell the speed and acceleration scales of a player or a creature, for all who see it, each
/// that its effects changed (2017: a creature held still is sent its speed alone). A player is
/// told both whenever a record that changes either is put on or taken off, changed or not (2017:
/// 11,673 of 11,783 of a player's own scales came with a record's coming or going, and most
/// repeated the scale before, a buff cast again).
fn send_speed<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    before: (f32, f32),
    record: &EffectState,
) {
    let (v, a) = speeds_on(s, on);
    let always = matches!(on, On::Player(_)) && touches_speed(&s.effect_table, record);
    if always || (v - before.0).abs() >= 1e-6 {
        if let Some((id, sender)) = stamp_on(s, on) {
            let m = ServerMessage::VelocityScale(ObjectEvent {
                sender,
                action: WireScale(v),
            });
            crate::combat::to_all_seeing(s, net, id, &m);
        }
    }
    if always || (a - before.1).abs() >= 1e-6 {
        if let Some((id, sender)) = stamp_on(s, on) {
            let m = ServerMessage::AccelerationScale(ObjectEvent {
                sender,
                action: WireScale(a),
            });
            crate::combat::to_all_seeing(s, net, id, &m);
        }
    }
    // A record that changes the jump tells the jump scale at its coming and its going (2017: 11 of
    // 11, 1.6 at a wild magic's add and 1.0 at its end).
    let jumps = s.effect_table.get(record.state).is_some_and(|d| {
        d.changes(record.spellcraft)
            .into_iter()
            .any(|(stat, _, _)| stat == speed::JUMP)
    });
    if jumps {
        let j = modifier(&s.effect_table, records_of(s, on), speed::JUMP);
        if let Some((id, sender)) = stamp_on(s, on) {
            let m = ServerMessage::JumpScale(ObjectEvent {
                sender,
                action: WireScale((1.0 + j.0) * j.1),
            });
            crate::combat::to_all_seeing(s, net, id, &m);
        }
    }
}

/// Take a record off a player: its client told, its speed sent when that changes, its appearance
/// stopped when no other record shows it.
pub fn remove<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, eid: u32) -> bool {
    remove_on(s, net, On::Player(world), eid)
}

/// Take a record off a player or a creature: a player's client told, the speed sent when that
/// changes, its appearance stopped when no other record shows it.
pub fn remove_on<S: Store>(s: &mut Server<S>, net: &mut ServerNet, on: On, eid: u32) -> bool {
    match take_off(s, net, on, eid) {
        Some(stopped) => {
            if let Some(fx) = stopped {
                stop_fx_on(s, net, on, fx);
            }
            true
        }
        None => false,
    }
}

/// Take a record off and tell what that changes, but for its appearance: the appearance no other
/// record shows now, which the caller stops when it is due. `None`: no such record.
pub(crate) fn take_off<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    eid: u32,
) -> Option<Option<u32>> {
    let speed_before = speeds_on(s, on);
    let records = records_mut(s, on)?;
    let i = records.iter().position(|e| e.eid == eid)?;
    let e = records.remove(i);
    // The speed it leaves goes just before its call, as at its add (2017: 5,022 of 5,055 removals).
    send_speed(s, net, on, speed_before, &e);
    let def = s.effect_table.get(e.state);
    if let (On::Player(world), false) = (on, def.is_some_and(hidden)) {
        progress::private(net, world, &remove_call(eid));
    }
    let fx = s.effect_table.get(e.state).map_or(0, |d| d.fx);
    Some((fx != 0 && !shows(s, records_of(s, on), fx)).then_some(fx))
}

/// A player's record's time is up: it is taken off, if it is still on.
pub fn ends<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    eid: u32,
    clock: Clock,
) {
    let on = On::Player(world);
    let ended = records_of(s, on).iter().find(|e| e.eid == eid).copied();
    if remove(s, net, world, eid) {
        if let Some(e) = ended {
            immunity_ended(s, net, on, &e, clock);
            countdown_ended(s, net, on, &e, clock);
        }
        crate::world::keep_player(s, world);
    }
}

/// A countdown has run out: its result goes on its holder, cast as the countdown was; a result that
/// holds a change over time with a place of its own, only on a living holder within its reach.
fn countdown_ended<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    ended: &EffectState,
    clock: Clock,
) {
    let Some(Kind::Countdown {
        result: Some(result),
    }) = s.effect_table.get(ended.state).map(|d| d.kind.clone())
    else {
        return;
    };
    let mut held = chained(&s.effect_table, result);
    held.push(result);
    let areas: Vec<crate::effect_defs::Area> = held
        .iter()
        .filter_map(|e| s.effect_table.areas.get(e).copied())
        .collect();
    if !areas.is_empty() {
        let reached = match on {
            On::Player(world) => s.players.get(&world).is_some_and(|p| {
                !(crate::combat::is_dead(p) || p.dying.is_some())
                    && areas.iter().any(|a| a.holds(&p.position))
            }),
            On::Creature(id) => s
                .things
                .get(id)
                .and_then(|t| t.at)
                .is_some_and(|at| areas.iter().any(|a| a.holds(&at))),
        };
        if !reached {
            return;
        }
    }
    let cast = Cast {
        caster: ended.caster,
        spellcraft: ended.spellcraft,
        pk: ended.pk,
        skill: ended.skill,
        item: ended.item,
        giver: None,
        answers: false,
        quiet: false,
        lasts: None,
    };
    apply_on(s, net, on, result, cast, clock);
}

/// An immunity under way has run out: unless the same has come on again since, what it leaves goes
/// on its holder, replacing one it holds already, past anything that would keep it off.
fn immunity_ended<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    ended: &EffectState,
    clock: Clock,
) {
    let Some(Kind::Immunity { then }) = s.effect_table.get(ended.state).map(|d| d.kind.clone())
    else {
        return;
    };
    if records_of(s, on).iter().any(|e| e.state == ended.state) {
        return;
    }
    let Some(def) = s.effect_table.get(then).cloned() else {
        return;
    };
    let held: Vec<u32> = records_of(s, on)
        .iter()
        .filter(|e| e.state == then)
        .map(|e| e.eid)
        .collect();
    for eid in held {
        remove_on(s, net, on, eid);
    }
    let cast = Cast {
        caster: ended.caster,
        spellcraft: ended.spellcraft,
        pk: ended.pk,
        skill: ended.skill,
        item: ended.item,
        giver: None,
        answers: true,
        quiet: false,
        lasts: None,
    };
    add_on(s, net, on, &def, cast, Shape::TIMED, clock);
}

/// A creature's record's time is up: a change over time's last tick (for the seconds since the
/// one before), then the record taken off. A creature gone from the world takes its records along.
pub fn creature_ends<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    creature: u64,
    eid: u32,
    clock: Clock,
) {
    if s.things.get(creature).is_none() {
        s.creature_effects.on.remove(&creature);
        return;
    }
    let on = On::Creature(creature);
    let Some(e) = records_of(s, on).iter().find(|e| e.eid == eid).copied() else {
        return;
    };
    if let Some(since) = last_tick(s, creature, eid) {
        creature_change(s, net, creature, &e, clock.local.0 - since, clock);
    }
    remove_on(s, net, on, eid);
    immunity_ended(s, net, on, &e, clock);
    countdown_ended(s, net, on, &e, clock);
    let empty = records_of(s, on).is_empty();
    if empty {
        s.creature_effects.on.remove(&creature);
    }
}

/// When a creature's change over time last ticked (its add, before the first).
fn last_tick<S: Store>(s: &Server<S>, creature: u64, eid: u32) -> Option<f64> {
    s.timers.iter().find_map(|(_, t)| match t {
        Timer::CreatureEffectTick {
            creature: c,
            eid: e,
            since,
        } if *c == creature && *e == eid => Some(*since),
        _ => None,
    })
}

/// A creature's change over time over so many seconds: its rate times them, told by the creature
/// (nothing for a dead one).
fn creature_change<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    creature: u64,
    e: &EffectState,
    seconds: f64,
    clock: Clock,
) {
    let Some(Kind::VitalOverTime { flags, per_second }) =
        s.effect_table.get(e.state).map(|d| d.kind.clone())
    else {
        return;
    };
    if flags & vital::HEALTH == 0 {
        return;
    }
    let rate = per_second.at(e.spellcraft).unwrap_or(0.0);
    let amount = dereth_primitives::num::to_i32_f64((f64::from(rate) * seconds).floor());
    creature_health(s, net, creature, amount, e.caster, clock);
}

/// A creature's change over time ticks: its rate times the seconds since its last; the next a few
/// seconds on, while it runs.
pub fn creature_tick<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    creature: u64,
    eid: u32,
    since: f64,
    clock: Clock,
) {
    let Some(e) = records_of(s, On::Creature(creature))
        .iter()
        .find(|e| e.eid == eid)
        .copied()
    else {
        return;
    };
    creature_change(s, net, creature, &e, clock.local.0 - since, clock);
    let wait = f64::from(s.rng.between(0.0, 1.0));
    let next = CREATURE_TICK_LEAST + wait * (CREATURE_TICK_MOST - CREATURE_TICK_LEAST);
    let left = e.cast + f64::from(e.timeout) - clock.local.0;
    // The last tick is the record's end's.
    let timer = Timer::CreatureEffectTick {
        creature,
        eid,
        since: clock.local.0,
    };
    if left > next {
        s.after(clock, next, timer);
    } else {
        // Held for the end to read when the last one was.
        s.after(clock, left + 1.0, timer);
    }
}

/// A player's change over time's tick: its rate times the seconds since its last, to its vitals;
/// the next tick a few seconds on.
pub fn tick<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    eid: u32,
    since: f64,
    clock: Clock,
) {
    let Some(e) = s
        .players
        .get(&world)
        .and_then(|p| p.play.effects.iter().find(|e| e.eid == eid))
        .copied()
    else {
        return;
    };
    let Some(Kind::VitalOverTime { flags, per_second }) =
        s.effect_table.get(e.state).map(|d| d.kind.clone())
    else {
        return;
    };
    // One with a place of its own ends once its player is outside it, changing nothing.
    if let Some(area) = s.effect_table.areas.get(&e.state).copied() {
        let inside = s
            .players
            .get(&world)
            .is_some_and(|p| area.holds(&p.position));
        if !inside {
            if remove(s, net, world, eid) {
                crate::world::keep_player(s, world);
            }
            return;
        }
    }
    let dead = s
        .players
        .get(&world)
        .is_some_and(|p| crate::combat::is_dead(p) || p.dying.is_some());
    let rate = per_second.at(e.spellcraft).unwrap_or(0.0);
    let amount =
        dereth_primitives::num::to_i32_f64((f64::from(rate) * (clock.local.0 - since)).floor());
    if !dead {
        if amount != 0 {
            for (bit, cur, max) in [
                (vital::HEALTH, quality::HEALTH, quality::HEALTH_MAX),
                (vital::VIGOR, quality::VIGOR, quality::VIGOR_MAX),
                (vital::FOCUS_OVER_TIME, quality::FOCUS, quality::FOCUS_MAX),
            ] {
                if flags & bit != 0 {
                    change_vital(s, net, world, (cur, max), amount, (e.caster, e.pk), clock);
                }
            }
        }
        if flags & vital::FOCUS_OVER_TIME != 0 && rate < 0.0 && e.flags == TOGGLED {
            let spent = s
                .players
                .get(&world)
                .is_some_and(|p| quals::int(&p.qualities, quality::FOCUS).unwrap_or(0) <= 0);
            if spent {
                toggled_skill_off(s, net, world, e);
                return;
            }
        }
    } else if flags & vital::HEALTH != 0 {
        // A dead player's harm over time from another player is still told, and changes nothing
        // (2017: Gromlin's, 8 hooks in 5 ticks between his death and his return).
        if let Some(p) = s.players.get_mut(&world) {
            let me = p.character;
            if harm_by_player(me, amount, (e.caster, e.pk)) {
                let sender = crate::combat::player_event(p, ()).sender;
                let mut told = health_story(sender, e.caster, amount);
                crate::combat::pk_harm(s, &mut told, me, clock.local.0);
                crate::combat::to_all_seeing(s, net, me, &told);
            }
        }
    }
    let wait = s.rng.between(0.0, 1.0);
    s.after(
        clock,
        TICK_LEAST + f64::from(wait) * (TICK_MOST - TICK_LEAST),
        Timer::EffectTick {
            world,
            eid,
            since: clock.local.0,
        },
    );
}

/// A combination put on a player or a creature: the effects it looks for found or not, and what
/// it adds either way (see [`crate::effect_defs::Combo`]).
fn combine<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    on: On,
    def: &EffectDef,
    c: &Combo,
    cast: Cast,
    clock: Clock,
) {
    let found: Vec<u32> = records_of(s, on)
        .iter()
        .filter(|e| {
            s.effect_table.get(e.state).is_some_and(|d| {
                c.types.contains(&d.enum_value)
                    || (d.eq_class != 0 && c.classes.contains(&d.eq_class))
            })
        })
        .map(|e| e.eid)
        .collect();
    let caster = conn_of(s, cast.caster);
    let (add, give_back, adjust) = if found.is_empty() {
        // Its caster's client is told it found nothing: an empty private effect (2017: four with
        // each landed Lightning Bolt, one for each of its combinations, 1,413 of 1,418).
        if let Some(world) = caster {
            progress::private(net, world, &ServerMessage::PrivateFx(PrivateFx(Vec::new())));
        }
        (
            c.if_not_present,
            c.give_back_if_not_present,
            c.adjust_if_not_present,
        )
    } else {
        if let Some(world) = caster {
            progress::private(
                net,
                world,
                &ServerMessage::PrivateFx(PrivateFx(vec![COMBO_FX])),
            );
        }
        let gone: &[u32] = if def.external_flags & combo_flag::REMOVE_ALL != 0 {
            &found
        } else if def.external_flags & combo_flag::REMOVE_OLDEST != 0 {
            &found[..1]
        } else {
            &[]
        };
        for eid in gone {
            remove_on(s, net, on, *eid);
        }
        (c.if_present, c.give_back_if_present, c.adjust_if_present)
    };
    #[allow(clippy::cast_precision_loss)]
    let adjusted = Cast {
        spellcraft: cast.spellcraft + adjust as f32,
        ..cast
    };
    if let Some(state) = add {
        apply_on(s, net, on, state, adjusted, clock);
    }
    if let (Some(state), Some(world)) = (give_back, caster) {
        apply_on(s, net, On::Player(world), state, adjusted, clock);
    }
}

/// The records that ran out by the game time `now`, or went with the player's last session.
pub fn prune(play: &mut crate::state::PlayState, table: &EffectTable, now: f64) {
    play.effects.retain(|e| lasts(table, e, now));
}

/// Whether a record is still there for a player entering at the game time `now`: it did not go
/// with the last session, nor run out (a countdown that ran out stays, to run out as it enters).
fn lasts(table: &EffectTable, e: &EffectState, now: f64) -> bool {
    let countdown = matches!(
        table.get(e.state).map(|d| &d.kind),
        Some(Kind::Countdown { .. })
    );
    !goes_at_logout(table, e)
        && (countdown || e.timeout >= f32::MAX || e.cast + f64::from(e.timeout) > now)
}

/// A player enters: its records are scheduled to run out (and to change vitals over time) on
/// the game's clock.
pub fn enter<S: Store>(s: &mut Server<S>, net: &ServerNet, world: ConnId, clock: Clock) {
    let now = net.game_time(clock.local);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    prune(&mut p.play, &s.effect_table, now);
    let records = p.play.effects.clone();
    for e in &records {
        schedule(s, world, e, now, clock);
        if matches!(
            s.effect_table.get(e.state).map(|d| &d.kind),
            Some(Kind::VitalOverTime { .. })
        ) {
            s.after(
                clock,
                TICK_LEAST,
                Timer::EffectTick {
                    world,
                    eid: e.eid,
                    since: clock.local.0,
                },
            );
        }
    }
}

/// A resurrection takes off the records whose effects a death ends, as it is asked for (2017: of the
/// records still running at 227 requests, 1,664 of 1,664 such were gone before the protection's add,
/// 192 of 192 worn ones and 432 of 432 others stayed), each appearance stopped right after the
/// removal of the last record showing it (2017, by send order: 205 of 206 requests so). A ride
/// ends as rides end.
pub fn resurrected<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let gone: Vec<u32> = s.players.get(&world).map_or_else(Vec::new, |p| {
        p.play
            .effects
            .iter()
            // An item's effect stays while the item is worn.
            .filter(|e| e.flags & record_flag::EQUIPPED == 0)
            .filter(|e| {
                s.effect_table
                    .get(e.state)
                    .is_some_and(EffectDef::removed_on_death)
            })
            .map(|e| e.eid)
            .collect()
    });
    for eid in gone {
        // A ride ends as rides end.
        if !crate::mounts::record_ends(s, net, world, eid) {
            remove_on(s, net, On::Player(world), eid);
        }
    }
}

/// A player is taken somewhere: the records of effects that end at a teleport go, as it goes into
/// portal space (2017: the two trips a player holding such a record took ended them in the tick it
/// was told of its teleport, both records at the second).
pub fn teleported<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let gone: Vec<u32> = s.players.get(&world).map_or_else(Vec::new, |p| {
        p.play
            .effects
            .iter()
            .filter(|e| {
                s.effect_table
                    .get(e.state)
                    .is_some_and(|d| d.ends_at_teleport)
            })
            .map(|e| e.eid)
            .collect()
    });
    for eid in gone {
        remove(s, net, world, eid);
    }
}

/// The effect registry a session start carries: the records, the id counter, each class's top
/// effect, the records by category, the qualities and appearances the top effects apply.
#[must_use]
pub fn registry<S: Store>(s: &Server<S>, p: &crate::world::Player) -> session::Registry {
    let records: Vec<EffectState> = p
        .play
        .effects
        .iter()
        .filter(|e| !s.effect_table.get(e.state).is_some_and(hidden))
        .copied()
        .collect();
    let top = tops(&s.effect_table, &records);
    let mut categories: Vec<(u32, u32)> = records.iter().map(|e| (e.categories, e.eid)).collect();
    categories.sort_unstable();
    let mut qualities: Vec<(u32, u32)> = Vec::new();
    let mut fx: Vec<(u32, u32)> = Vec::new();
    for e in applying(&s.effect_table, &records) {
        let Some(d) = s.effect_table.get(e.state) else {
            continue;
        };
        for (stat, _, _) in d.changes(e.spellcraft) {
            match qualities.iter_mut().find(|(k, _)| *k == stat) {
                Some(q) => q.1 += 1,
                None => qualities.push((stat, 1)),
            }
        }
        if d.fx != 0 {
            match fx.iter_mut().find(|(k, _)| *k == d.fx) {
                Some(q) => q.1 += 1,
                None => fx.push((d.fx, 1)),
            }
        }
    }
    session::Registry {
        counter: p.play.effect_counter.max(1),
        records,
        top,
        categories,
        qualities,
        fx,
    }
}

/// A player's protection: the effect's id, when it runs out (on the server's clock), the text its
/// end shows, and its glow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Protected {
    pub eid: u32,
    pub until: f64,
    pub ended: (u32, u32),
    pub fx: u32,
}

/// Protect a player as it is resurrected: the effect added on its client, and its end when its
/// state's time is up.
pub fn protect<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, clock: Clock) {
    let Some(kind) = lifestone_protection(&s.effect_table) else {
        tracing::warn!("no lifestone protection: its state is not among the effects");
        return;
    };
    protect_with(s, net, world, kind, (0, 0), clock);
}

/// Protect a player: the effect added on its client (cast by a caster, from a skill's saved state:
/// none for a resurrection's), and its end when its time is up. A protection it had already is
/// replaced.
pub fn protect_with<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    kind: Protection,
    (caster, skill): (u64, u32),
    clock: Clock,
) {
    let cast = net.game_time(clock.local);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let eid = next_eid(p);
    p.protected = Some(Protected {
        eid,
        until: clock.local.0 + kind.seconds,
        ended: kind.ended,
        fx: kind.fx,
    });
    #[allow(clippy::cast_possible_truncation)]
    let e = EffectState {
        eid,
        state: kind.state,
        cast,
        timeout: kind.seconds as f32,
        caster,
        spellcraft: 0.0,
        pk: false,
        acting: 0,
        skill,
        item: 0,
        flags: kind.flags,
        categories: protection::CATEGORIES,
    };
    net.send(
        world,
        auberean_protocol::queue::EVENT,
        BlobKind::PRIVATE,
        add_call(&e).encode(),
    );
    // A player whom kingdoms may fight anywhere may not be fought while protected: its ethereality
    // follows.
    crate::kingdoms::settle_ethereality(s, net, world);
    s.after(clock, kind.seconds, Timer::ProtectionEnds { world, eid });
}

/// Is a player under lifestone protection?
#[must_use]
pub fn protected(p: &crate::world::Player) -> bool {
    p.protected.is_some()
}

/// A player's protection ends (if it has one): the text, the effect taken away; its glow stopped
/// for everyone who sees it once `then` has been sent (the caller's messages between the effect and
/// the glow go in that closure).
pub fn unprotect<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    then: impl FnOnce(&mut Server<S>, &mut ServerNet),
) -> bool {
    let Some(p) = s.players.get_mut(&world) else {
        return false;
    };
    let Some(prot) = p.protected.take() else {
        return false;
    };
    let ended = TextInfo {
        string_id: prot.ended.0,
        table: prot.ended.1,
        ..TextInfo::default()
    };
    let private = |net: &mut ServerNet, m: &ServerMessage| {
        net.send(
            world,
            auberean_protocol::queue::EVENT,
            BlobKind::PRIVATE,
            m.encode(),
        );
    };
    private(net, &crate::chat::show_text(protection::ENDED_KIND, ended));
    private(net, &remove_call(prot.eid));
    then(s, net);
    // Its ethereality follows, before its glow stops (2017: in the same instant, 26 of 26 players
    // whom kingdoms may fight anywhere).
    crate::kingdoms::settle_ethereality(s, net, world);
    let Some(p) = s.players.get_mut(&world) else {
        return true;
    };
    p.visual = p.visual.wrapping_add(1);
    let stop = ServerMessage::StopFx(ObjectEvent {
        sender: auberean_protocol::types::ObjectStamp {
            id: p.character,
            instance_stamp: p.instance,
            other_stamp: p.visual,
        },
        action: Word(prot.fx),
    });
    let id = p.character;
    crate::combat::to_all_seeing(s, net, id, &stop);
    true
}

/// A protection's time is up: it ends, if it is still that one.
pub fn runs_out<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, eid: u32) {
    let current = s
        .players
        .get(&world)
        .and_then(|p| p.protected)
        .is_some_and(|p| p.eid == eid);
    if current {
        unprotect(s, net, world, |_, _| {});
    }
}

/// The native type of a list of words (a pulse's missed records' ids).
const WORD_LIST: u16 = 10;

/// The call turning a toggled skill on or off on its user's client.
#[must_use]
pub fn toggle_call(on: bool, skill: u32) -> ServerMessage {
    session::call(
        function::TOGGLE,
        &[Arg::Int(u32::from(on)), Arg::Int(skill)],
    )
    .expect("packs")
}

/// The call telling a player that pulses missed these records of its.
#[must_use]
pub fn pulse_missed_call(eids: &[u32]) -> ServerMessage {
    let mut b = Builder::new();
    b.native(
        WORD_LIST,
        crate::graph::list(
            auberean_script::library::Elem::Word,
            eids.iter()
                .map(|e| auberean_script::native_object::Item::Word(*e))
                .collect(),
        ),
    );
    session::call(function::PULSE_MISSED, &[Arg::Object(b.graph())]).expect("packs")
}

/// The record of an aura of this definition a player holds, if it is on.
#[must_use]
pub fn aura_held<S: Store>(s: &Server<S>, world: ConnId, aura: u32) -> Option<EffectState> {
    s.players
        .get(&world)?
        .play
        .effects
        .iter()
        .find(|e| e.state == aura && e.flags == AURA_FLAGS)
        .copied()
}

/// The records a player holds of a toggled skill that is on: of its effects, cast by it (an aura's
/// own record, or each record of a skill that turns on no aura).
#[must_use]
pub fn toggled_held<S: Store>(
    s: &Server<S>,
    world: ConnId,
    skill_state: u32,
    effects: &[u32],
) -> Vec<EffectState> {
    s.players.get(&world).map_or_else(Vec::new, |p| {
        p.play
            .effects
            .iter()
            .filter(|e| e.flags == TOGGLED && e.skill == skill_state && effects.contains(&e.state))
            .copied()
            .collect()
    })
}

/// A toggled skill that turns on no aura turns on one of its effects: a record held until the skill
/// is turned off, cast by the skill (2017: 31 of 31 told with the skill, not as a fight's effect),
/// its appearance just before it as any record's. Returns its id. An effect that is no record (one
/// that happens at once) does nothing.
pub fn toggled_on<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    state: u32,
    cast: Cast,
    clock: Clock,
) -> Option<u32> {
    let def = s.effect_table.get(state).cloned()?;
    let record = !matches!(
        def.kind,
        Kind::InstantVital { .. }
            | Kind::VitalTransfer { .. }
            | Kind::Quest { .. }
            | Kind::Teleport(_)
            | Kind::GrantRecipe(_)
            | Kind::RemoveRecipe(_)
            | Kind::Taunt(_)
            | Kind::VitaeTap(_)
            | Kind::VitaeRestore(_)
            | Kind::Pick(_)
            | Kind::Reset(_)
            | Kind::Untrains
            | Kind::GrantSkill(_)
            | Kind::GrantItem(_)
            | Kind::Places(_)
            | Kind::Aura(_)
            | Kind::Pet { .. }
            | Kind::Recall(_)
            | Kind::Resurrect { .. }
            | Kind::Combo(_)
            | Kind::Instants(_)
            | Kind::Text(_)
    );
    if !record || warded(s, On::Player(world), &def) {
        return None;
    }
    if s.effect_table.force(state).is_some() {
        let others: Vec<EffectState> = s.players.get(&world).map_or_else(Vec::new, |p| {
            p.play
                .effects
                .iter()
                .filter(|r| {
                    s.effect_table.force(r.state).is_some()
                        && s.effect_table.get(r.state).map(|d| d.eq_class) == Some(def.eq_class)
                })
                .copied()
                .collect()
        });
        for other in others {
            force_off(s, net, world, other);
        }
    }
    let shape = Shape {
        flags: TOGGLED,
        categories: None,
        timeout: Some(f32::MAX),
        acting: 0,
    };
    add_on(s, net, On::Player(world), &def, cast, shape, clock)
}

/// A toggled skill's records taken off: an aura with its pulses' records, any other record alone;
/// each appearance stopped right after the removal of the last record that showed it (2017: all 731
/// stops in the ticks of 231 toggles turned off, by a use or by portal space, sent so).
pub fn toggled_records_off<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    held: &[EffectState],
) {
    for e in held {
        if is_aura(s, e.state) {
            aura_off(s, net, world, e.eid);
        } else {
            remove_on(s, net, On::Player(world), e.eid);
        }
    }
    crate::world::keep_player(s, world);
}

/// An aura's definition, when this saved state is one.
fn aura_def<S: Store>(s: &Server<S>, state: u32) -> Option<Aura> {
    match s.effect_table.get(state).map(|d| &d.kind) {
        Some(Kind::Aura(a)) => Some(a.clone()),
        _ => None,
    }
}

/// Is this saved state an aura's?
#[must_use]
pub fn is_aura<S: Store>(s: &Server<S>, state: u32) -> bool {
    aura_def(s, state).is_some()
}

/// Turn an aura on: its first pulse's records on its user, each after its appearance, then its own
/// record (2017's order: the aura's id is the lower, its record sent second; the pulse's appearance
/// before its record, 317 of 319).
pub fn aura_on<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    aura: u32,
    skill_state: u32,
    spellcraft: f32,
    clock: Clock,
) {
    let Some(a) = aura_def(s, aura) else {
        return;
    };
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let me = p.character;
    let eid = next_eid(p);
    if !pulses_on_held(&a) {
        pulse_records(s, net, world, (me, PULSE_FLAGS), &a, spellcraft, clock);
    }
    let e = EffectState {
        eid,
        state: aura,
        cast: net.game_time(clock.local),
        timeout: f32::MAX,
        caster: me,
        spellcraft,
        pk: false,
        acting: 0,
        skill: skill_state,
        item: 0,
        flags: AURA_FLAGS,
        categories: AURA_CATEGORIES,
    };
    if let Some(p) = s.players.get_mut(&world) {
        p.play.effects.push(e);
    }
    progress::private(net, world, &add_call(&e));
    let first = f64::from(s.rng.between(0.0, 1.0)) * PULSE_MOST;
    s.after(clock, first, Timer::AuraPulse { world, eid });
    crate::world::keep_player(s, world);
}

/// A pulse's records on its user (the players it reaches): each pulsed effect, timed, pulsed, after
/// its appearance when no record shows it yet (2017: of later pulses' records with an appearance in
/// their tick, the nearest was sent before them for 2,000 of 2,245, and right before for 1,654).
fn pulse_records<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    (me, flags): (u64, u32),
    a: &Aura,
    spellcraft: f32,
    clock: Clock,
) {
    for state in &a.pulsed {
        let Some(d) = s.effect_table.get(*state).cloned() else {
            continue;
        };
        let cast = Cast {
            caster: me,
            spellcraft,
            pk: true,
            ..Cast::default()
        };
        let shape = Shape {
            flags,
            categories: None,
            timeout: None,
            acting: me,
        };
        if warded(s, On::Player(world), &d) {
            continue;
        }
        add_on(s, net, On::Player(world), &d, cast, shape, clock);
    }
}

/// Whether an aura's pulses go on what its user holds, not on anyone: no record of one is ever on a
/// player (2017: 0 records of their pulses beside 11 of such auras), and the item's examination
/// lists them.
fn pulses_on_held(a: &Aura) -> bool {
    a.targets & (aura_target::WEAPON | aura_target::SHIELD | aura_target::ITEM) != 0
}

/// The pulsed effects auras hold on a thing in a player's hands, each with its aura's spellcraft:
/// a weapon's or a shield's by what the aura names, anything held by an aura for items, from the
/// player's own auras and those of its fellows within the aura's range (2017: Human skills' auras
/// named on 6 weapons of other races' players, in 8 captures). Of one effect from several auras,
/// the strongest.
#[must_use]
pub fn on_held<S: Store>(s: &Server<S>, player: u64, item: u64, shield: bool) -> Vec<(u32, f32)> {
    let Some(p) = s.players.values().find(|p| p.character == player) else {
        return Vec::new();
    };
    if !crate::skill_use::wielded(s, player)
        .iter()
        .any(|(i, _)| *i == item)
    {
        return Vec::new();
    }
    let kind = if shield {
        aura_target::SHIELD
    } else {
        aura_target::WEAPON
    };
    let mut held: Vec<(u32, f32)> = Vec::new();
    let fellows: Vec<&crate::world::Player> = s
        .fellowships
        .of(player)
        .into_iter()
        .flat_map(|i| s.fellowships.list[i].fellows.iter())
        .filter(|f| f.id != player && p.scene_drawn && p.trip.is_none())
        .filter_map(|f| s.players.values().find(|o| o.character == f.id))
        .collect();
    for from in std::iter::once(p).chain(fellows) {
        let auras = from
            .play
            .effects
            .iter()
            .filter(|e| e.flags == AURA_FLAGS)
            .filter_map(|e| Some((aura_def(s, e.state)?, e.spellcraft)))
            .filter(|(a, _)| a.targets & (kind | aura_target::ITEM) != 0)
            .filter(|(a, _)| {
                from.character == player
                    || crate::presence::distance(&p.position, &from.position)
                        .is_some_and(|d| d <= a.range)
            });
        for (a, spellcraft) in auras {
            for state in a.pulsed {
                match held.iter_mut().find(|(st, _)| *st == state) {
                    Some(h) => h.1 = h.1.max(spellcraft),
                    None => held.push((state, spellcraft)),
                }
            }
        }
    }
    held
}

/// The effects held on a thing in the world: those skills put on it, wherever it is, and those auras
/// hold on it when a player has it in hand.
#[must_use]
pub fn on_thing<S: Store>(s: &Server<S>, t: &crate::things::Thing) -> Vec<(u32, f32)> {
    let mut held: Vec<(u32, f32)> = running_on_item(s, t)
        .into_iter()
        .map(|e| (e.state, e.spellcraft))
        .collect();
    held.extend(auras_on_thing(s, t));
    held
}

/// The effects auras hold on a thing in the world: nothing unless a player has it in hand.
#[must_use]
pub fn auras_on_thing<S: Store>(s: &Server<S>, t: &crate::things::Thing) -> Vec<(u32, f32)> {
    let Some((holder, _)) = t.wielded else {
        return Vec::new();
    };
    let shield = crate::skill_use::implement_of(&s.catalog, t.template)
        == Some(crate::skill_use::implement::SHIELD);
    on_held(s, holder, t.id, shield)
}

/// The class of an effect that attunes what it is on to whoever holds it.
const ATTUNEMENT_CLASS: u32 = 114;

/// The effects skills put on an item that are still running: the top one of each class, by its
/// priority, then its spellcraft, then the later to end.
#[must_use]
pub fn running_on_item<S: Store>(
    s: &Server<S>,
    t: &crate::things::Thing,
) -> Vec<crate::things::TimedEffect> {
    let mut top: Vec<(u32, f32, crate::things::TimedEffect)> = Vec::new();
    for e in t.timed.iter().filter(|e| e.until > s.game_now) {
        let Some(d) = s.effect_table.get(e.state) else {
            continue;
        };
        let priority = d.priority.at(e.spellcraft).unwrap_or(0.0);
        let rank = |p: f32, x: &crate::things::TimedEffect| (p, x.spellcraft, x.until);
        match top.iter_mut().find(|(class, _, _)| *class == d.eq_class) {
            Some(held) => {
                if rank(priority, e) > rank(held.1, &held.2) {
                    (held.1, held.2) = (priority, *e);
                }
            }
            None => top.push((d.eq_class, priority, *e)),
        }
    }
    top.into_iter().map(|(_, _, e)| e).collect()
}

/// Does an effect that attunes an item run on this one?
#[must_use]
pub fn attuned_by_effect<S: Store>(s: &Server<S>, t: &crate::things::Thing) -> bool {
    t.timed.iter().any(|e| {
        e.until > s.game_now
            && s.effect_table
                .get(e.state)
                .is_some_and(|d| d.eq_class == ATTUNEMENT_CLASS)
    })
}

/// A message about an item to all who know it: its holder, if a player holds it, and every other
/// client that knows it (one that sees it lying, or in a corpse), each taking its stamps in turn.
fn tell_of_item<S: Store>(s: &mut Server<S>, net: &mut ServerNet, item: u64, m: &ServerMessage) {
    let Some(t) = s.things.get(item) else {
        return;
    };
    let holder = t.wielded.map(|(holder, _)| holder).or(t.container);
    match holder.and_then(|h| crate::social::world_of(s, h)) {
        Some(world) => crate::inventory::to_holder(s, net, world, item, m),
        None => crate::inventory::to_knowers(s, net, item, m),
    }
}

/// A skill puts an effect on an item, for its time on the game clock whoever holds it after. An item
/// carries one of each effect: a new one takes the place of an older one no stronger, and a weaker
/// one changes nothing. Its look plays as the first effect showing it goes on (2017: 25 of 32 first
/// stories on an item played it, 2 of 23 with one running), and stops as the last ends.
pub fn put_on_item<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    item: u64,
    state: u32,
    spellcraft: f32,
    clock: Clock,
) {
    let Some(def) = s.effect_table.get(state).cloned() else {
        s.unhandled
            .note(format!("an effect {state:08X} the server does not know"));
        return;
    };
    let Some(seconds) = def.duration.at(spellcraft) else {
        return;
    };
    let now = net.game_time(clock.local);
    let until = now + f64::from(seconds);
    let Some(t) = s.things.get_mut(item) else {
        return;
    };
    t.timed.retain(|e| e.until > now);
    if t.timed
        .iter()
        .any(|e| e.state == state && e.spellcraft > spellcraft)
    {
        return;
    }
    let showing = def.fx != 0
        && s.things.get(item).is_some_and(|t| {
            t.timed
                .iter()
                .any(|e| s.effect_table.get(e.state).is_some_and(|d| d.fx == def.fx))
        });
    let Some(t) = s.things.get_mut(item) else {
        return;
    };
    t.timed.retain(|e| e.state != state);
    t.timed.push(crate::things::TimedEffect {
        state,
        spellcraft,
        until,
    });
    if def.fx != 0 && !showing {
        let m = ServerMessage::DoFx(ObjectEvent {
            sender: crate::inventory::visual(s, item),
            action: Fx {
                fx: def.fx,
                scalar: 1.0,
            },
        });
        tell_of_item(s, net, item, &m);
        s.after(
            clock,
            f64::from(seconds),
            crate::Timer::ItemEffectEnds { item, fx: def.fx },
        );
    }
}

/// The time of the look an item's effects show is up: it stops, unless an effect showing it runs on.
pub fn item_effect_ends<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    item: u64,
    fx: u32,
    clock: Clock,
) {
    let now = net.game_time(clock.local);
    let Some(t) = s.things.get_mut(item) else {
        return;
    };
    t.timed.retain(|e| e.until > now);
    let last = s.things.get(item).and_then(|t| {
        t.timed
            .iter()
            .filter(|e| s.effect_table.get(e.state).is_some_and(|d| d.fx == fx))
            .map(|e| e.until)
            .max_by(f64::total_cmp)
    });
    if let Some(last) = last {
        s.after(clock, last - now, crate::Timer::ItemEffectEnds { item, fx });
        return;
    }
    let m = ServerMessage::StopFx(ObjectEvent {
        sender: crate::inventory::visual(s, item),
        action: Word(fx),
    });
    tell_of_item(s, net, item, &m);
}

/// What these effects on an item multiply a stat of it by.
#[must_use]
pub fn held_multiplier<S: Store>(s: &Server<S>, held: &[(u32, f32)], stat: u32) -> f32 {
    held.iter()
        .filter_map(|(state, spellcraft)| Some((s.effect_table.get(*state)?, *spellcraft)))
        .flat_map(|(d, spellcraft)| d.changes(spellcraft))
        .filter(|(st, multiply, _)| *st == stat && *multiply)
        .map(|(_, _, by)| by)
        .product()
}

/// A weapon's greatest damage under these effects, rounded down: each multiplier, then what is added
/// (2017: the shown span of 23 of 23 weapons plain and under one of them, the least following from
/// the greatest by the weapon's variance; hits rolled that span, 44 wide where its plain span is 35).
#[must_use]
pub fn held_damage<S: Store>(s: &Server<S>, held: &[(u32, f32)], most: i32) -> i32 {
    let added: f32 = held
        .iter()
        .filter_map(|(state, spellcraft)| Some((s.effect_table.get(*state)?, *spellcraft)))
        .flat_map(|(d, spellcraft)| d.changes(spellcraft))
        .filter(|(st, multiply, _)| *st == crate::made::stat::DAMAGE && !*multiply)
        .map(|(_, _, by)| by)
        .sum();
    #[allow(clippy::cast_precision_loss)]
    let whole = most as f32 * held_multiplier(s, held, crate::made::stat::DAMAGE) + added;
    dereth_primitives::num::to_i32(whole.floor())
}

/// What these effects on an item add to its shield rating, rounded down.
#[must_use]
pub fn held_rating<S: Store>(s: &Server<S>, held: &[(u32, f32)]) -> i32 {
    let added: f32 = held
        .iter()
        .filter_map(|(state, spellcraft)| Some((s.effect_table.get(*state)?, *spellcraft)))
        .flat_map(|(d, spellcraft)| d.changes(spellcraft))
        .filter(|(st, multiply, _)| *st == crate::made::stat::ARMOR && !*multiply)
        .map(|(_, _, by)| by)
        .sum();
    dereth_primitives::num::floor_to_i32(added)
}

/// The players an aura's pulse reaches, when it reaches players: its user, and each of its fellows
/// in the world, out of portal space and within the aura's range of it (2017: the 949 records a
/// later pulse missed that could be read were all a fellow's of the aura's user).
fn pulse_reaches<S: Store>(s: &Server<S>, world: ConnId, a: &Aura) -> Vec<ConnId> {
    if a.targets & (aura_target::PLAYER | aura_target::OTHER_PLAYER) == 0 {
        return Vec::new();
    }
    let Some(me) = s.players.get(&world) else {
        return Vec::new();
    };
    let fellows: Vec<u64> = s
        .fellowships
        .of(me.character)
        .map(|i| s.fellowships.list[i].fellows.iter().map(|f| f.id).collect())
        .unwrap_or_default();
    let mut out = vec![world];
    let mut others: Vec<ConnId> = s
        .players
        .iter()
        .filter(|(c, p)| {
            **c != world
                && fellows.contains(&p.character)
                && p.scene_drawn
                && p.trip.is_none()
                && crate::presence::distance(&me.position, &p.position)
                    .is_some_and(|d| d <= a.range)
        })
        .map(|(c, _)| *c)
        .collect();
    others.sort_unstable();
    out.extend(others);
    out
}

/// An aura pulses (if it is still on): its pulsed effects on the players it reaches, shown; every
/// other player holding a record of an earlier pulse of its is told the pulse missed it; the next
/// pulse two minutes or so on.
pub fn pulse<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    eid: u32,
    clock: Clock,
) {
    if !pulse_once(s, net, world, eid, clock) {
        return;
    }
    let wait = f64::from(s.rng.between(0.0, 1.0));
    s.after(
        clock,
        PULSE_LEAST + wait * (PULSE_MOST - PULSE_LEAST),
        Timer::AuraPulse { world, eid },
    );
}

/// Three seconds after a player is back from a resurrection, each aura it held through it pulses
/// beside its own round.
pub fn auras_pulse_again<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    clock: Clock,
) {
    let held: Vec<u32> = s.players.get(&world).map_or_else(Vec::new, |p| {
        p.play
            .effects
            .iter()
            .filter(|e| e.flags == AURA_FLAGS)
            .map(|e| e.eid)
            .collect()
    });
    for eid in held {
        pulse_once(s, net, world, eid, clock);
    }
}

/// One pulse of an aura, without its next: false if it is no longer on.
fn pulse_once<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    eid: u32,
    clock: Clock,
) -> bool {
    let Some(aura) = s
        .players
        .get(&world)
        .and_then(|p| p.play.effects.iter().find(|e| e.eid == eid))
        .copied()
    else {
        return false;
    };
    let Some(a) = aura_def(s, aura.state) else {
        return false;
    };
    let reached = pulse_reaches(s, world, &a);
    let caster = (aura.caster, PULSE_FLAGS);
    pulse_out(s, net, caster, &a, aura.spellcraft, &reached, clock);
    true
}

/// A pulse goes out: its pulsed effects on the players it reaches, shown; every other player holding
/// a record of an earlier pulse of this caster's is told the pulse missed it.
fn pulse_out<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    (caster, flags): (u64, u32),
    a: &Aura,
    spellcraft: f32,
    reached: &[ConnId],
    clock: Clock,
) {
    for to in reached {
        pulse_records(s, net, *to, (caster, flags), a, spellcraft, clock);
    }
    let missed: Vec<(ConnId, Vec<u32>)> = s
        .players
        .iter()
        .filter(|(c, _)| !reached.contains(c))
        .map(|(c, p)| {
            let eids = p
                .play
                .effects
                .iter()
                .filter(|e| e.caster == caster && a.pulsed.contains(&e.state) && e.flags == flags)
                .map(|e| e.eid)
                .collect::<Vec<_>>();
            (*c, eids)
        })
        .filter(|(_, eids)| !eids.is_empty())
        .collect();
    for (to, eids) in missed {
        progress::private(net, to, &pulse_missed_call(&eids));
    }
}

/// The effects of an aura a thing in the world holds, with those that would harm whoever it reaches
/// left out: what it reaches is its owner and its owner's friends.
fn kindly<S: Store>(s: &Server<S>, state: u32) -> Option<Aura> {
    let mut a = aura_def(s, state)?;
    a.pulsed.retain(|st| {
        s.effect_table
            .get(*st)
            .is_some_and(|d| d.internal_flags & crate::effect_defs::HARMFUL == 0)
    });
    Some(a)
}

/// The players an aura a pet holds reaches: when it reaches players, its owner and its owner's
/// fellows, each in the world, alive, out of portal space and within the aura's range of the pet.
fn pet_pulse_reaches<S: Store>(
    s: &Server<S>,
    owner: u64,
    at: &StoredPosition,
    a: &Aura,
) -> Vec<ConnId> {
    if a.targets & (aura_target::PLAYER | aura_target::OTHER_PLAYER | aura_target::MASTER) == 0 {
        return Vec::new();
    }
    let fellows: Vec<u64> = s
        .fellowships
        .of(owner)
        .map(|i| s.fellowships.list[i].fellows.iter().map(|f| f.id).collect())
        .unwrap_or_default();
    let mut out: Vec<ConnId> = s
        .players
        .iter()
        .filter(|(_, p)| p.character == owner || fellows.contains(&p.character))
        .filter(|(_, p)| {
            p.trip.is_none()
                && p.dying.is_none()
                && !crate::combat::is_dead(p)
                && crate::presence::distance(at, &p.position).is_some_and(|d| d <= a.range)
        })
        .map(|(c, _)| *c)
        .collect();
    out.sort_unstable();
    out
}

/// An aura a pet holds pulses, at the pet's level: what it reaches holds its pulsed effects as from
/// the pet, and one holding an earlier pulse's record it now misses is told.
pub fn pet_pulses<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    (pet, owner, at): (u64, u64, StoredPosition),
    aura: u32,
    spellcraft: f32,
    clock: Clock,
) {
    let Some(a) = kindly(s, aura) else {
        return;
    };
    let reached = pet_pulse_reaches(s, owner, &at, &a);
    pulse_out(
        s,
        net,
        (pet, PET_PULSE_FLAGS),
        &a,
        spellcraft,
        &reached,
        clock,
    );
}

/// A pet that held an aura is gone: the records of its pulses come off whoever holds them, at once
/// (2017: within 0.3 s of its death, 20 of 23 deaths seen; 2 had run out by then), each appearance
/// stopped right after the removal of the last record showing it (2017, by send order: 383 of 383
/// stops).
pub fn pet_pulses_end<S: Store>(s: &mut Server<S>, net: &mut ServerNet, pet: u64) {
    let held: Vec<(ConnId, Vec<u32>)> = s
        .players
        .iter()
        .map(|(c, p)| {
            let eids = p
                .play
                .effects
                .iter()
                .filter(|e| e.caster == pet && e.flags == PET_PULSE_FLAGS)
                .map(|e| e.eid)
                .collect::<Vec<_>>();
            (*c, eids)
        })
        .filter(|(_, eids)| !eids.is_empty())
        .collect();
    for (to, eids) in held {
        for eid in eids {
            remove_on(s, net, On::Player(to), eid);
        }
    }
}

/// A fellow's auras, and those of its pets, reach another player of its fellowship at once, as
/// their pulses would: each aura that reaches players and holds it within its range puts its pulsed
/// effects on it (2017: as a player joined, its fellows' pulses on it in the same moment, 48 of 64
/// joins; a joiner's on the fellows already in it, 57 of 121).
pub fn fellows_auras_reach<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    from: u64,
    to: ConnId,
    clock: Clock,
) {
    let Some(target) = s.players.get(&to) else {
        return;
    };
    let (at, drawn, away, dead) = (
        target.position,
        target.scene_drawn,
        target.trip.is_some(),
        target.dying.is_some() || crate::combat::is_dead(target),
    );
    let Some(p) = s.players.values().find(|p| p.character == from) else {
        return;
    };
    let held: Vec<(u64, Aura, f32)> = p
        .play
        .effects
        .iter()
        .filter(|e| e.flags == AURA_FLAGS)
        .filter_map(|e| Some((e.caster, aura_def(s, e.state)?, e.spellcraft)))
        .filter(|(_, a, _)| {
            a.targets & (aura_target::PLAYER | aura_target::OTHER_PLAYER) != 0
                && drawn
                && !away
                && crate::presence::distance(&p.position, &at).is_some_and(|d| d <= a.range)
        })
        .collect();
    for (caster, a, spellcraft) in held {
        pulse_records(s, net, to, (caster, PULSE_FLAGS), &a, spellcraft, clock);
    }
    let pets: Vec<(u64, StoredPosition, f32, Vec<u32>)> = s
        .pets
        .by_id
        .iter()
        .filter(|(_, pet)| pet.owner == from)
        .filter_map(|(id, _)| {
            let t = s.things.get(*id).filter(|t| t.alive())?;
            #[allow(clippy::cast_precision_loss)]
            let level = t.creature.as_ref().map_or(1.0, |c| c.stats.level as f32);
            Some((*id, t.at?, level, crate::pets::held_auras(s, t)))
        })
        .collect();
    for (pet, pet_at, level, auras) in pets {
        for state in auras {
            let Some(a) = kindly(s, state) else {
                continue;
            };
            let reaches = a.targets
                & (aura_target::PLAYER | aura_target::OTHER_PLAYER | aura_target::MASTER)
                != 0
                && !away
                && !dead
                && crate::presence::distance(&pet_at, &at).is_some_and(|d| d <= a.range);
            if reaches {
                pulse_records(s, net, to, (pet, PET_PULSE_FLAGS), &a, level, clock);
            }
        }
    }
}

/// A player is no longer of another's fellowship: the records of that one's auras' pulses, and of
/// its pets', come off it at once (2017: as a fellow left, its pulses off the others in the same
/// moment, 78 of 128; as a player left or its fellowship ended, the fellows' pulses off it, 49 of
/// 68).
pub fn fellows_pulses_end<S: Store>(s: &mut Server<S>, net: &mut ServerNet, from: u64, on: ConnId) {
    let pets: Vec<u64> = s
        .pets
        .by_id
        .iter()
        .filter(|(_, pet)| pet.owner == from)
        .map(|(id, _)| *id)
        .collect();
    let eids: Vec<u32> = s.players.get(&on).map_or_else(Vec::new, |p| {
        p.play
            .effects
            .iter()
            .filter(|e| {
                (e.flags == PULSE_FLAGS && e.caster == from)
                    || (e.flags == PET_PULSE_FLAGS && pets.contains(&e.caster))
            })
            .map(|e| e.eid)
            .collect()
    });
    for eid in eids {
        remove_on(s, net, On::Player(on), eid);
    }
}

/// How long until an aura a pet holds next pulses, in seconds: its second pulse comes soon after its
/// first as it appears (2017: 5.6 to 11.4 s, 27 of 33), the rest a couple of minutes apart (121 to
/// 130 s: 62 of 76, the others one missed).
#[must_use]
pub fn next_pet_pulse<S: Store>(s: &mut Server<S>, second: bool) -> f64 {
    let (least, most) = if second { (5.6, 11.4) } else { (121.0, 130.0) };
    least + f64::from(s.rng.between(0.0, 1.0)) * (most - least)
}

/// Turn an aura off: the records of its pulses its user holds, oldest first, then its own, each
/// appearance stopped as the last record showing it goes (2017: the pulses' records, the stop,
/// then the aura's, 53 of 53).
pub fn aura_off<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, eid: u32) {
    let Some(aura) = s
        .players
        .get(&world)
        .and_then(|p| p.play.effects.iter().find(|e| e.eid == eid))
        .copied()
    else {
        return;
    };
    let pulsed = aura_def(s, aura.state)
        .map(|a| a.pulsed)
        .unwrap_or_default();
    let mut gone: Vec<u32> = s.players.get(&world).map_or_else(Vec::new, |p| {
        p.play
            .effects
            .iter()
            .filter(|e| {
                e.caster == aura.caster && pulsed.contains(&e.state) && e.flags == PULSE_FLAGS
            })
            .map(|e| e.eid)
            .collect()
    });
    gone.push(eid);
    for e in gone {
        remove_on(s, net, On::Player(world), e);
    }
    crate::world::keep_player(s, world);
}

/// A player goes into portal space, other than to come back from its death: every toggled skill it
/// has on turns off, one after another: its toggle, its records (an aura's with its pulses'), each
/// appearance stopped as the record that showed it goes (2017: Lumbering Might's and Brimming
/// Heart's 7 of 7 ends with no request came as their players went into portal space, each as an
/// aura's).
pub fn toggles_off_all<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let held: Vec<EffectState> = s.players.get(&world).map_or_else(Vec::new, |p| {
        p.play
            .effects
            .iter()
            .filter(|e| e.flags == TOGGLED)
            .copied()
            .collect()
    });
    let mut skills: Vec<u32> = Vec::new();
    for e in &held {
        if !skills.contains(&e.skill) {
            skills.push(e.skill);
        }
    }
    for skill_state in skills {
        let of_it: Vec<EffectState> = held
            .iter()
            .filter(|e| e.skill == skill_state)
            .copied()
            .collect();
        if let Some(skill) = s
            .skill_table
            .skills
            .values()
            .find(|d| d.state == skill_state)
            .map(|d| d.id)
        {
            progress::private(net, world, &toggle_call(false, skill));
        }
        toggled_records_off(s, net, world, &of_it);
    }
}

/// Stop these appearances on a player for all who see it.
pub fn stop_fx<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, fx: &[u32]) {
    for f in fx {
        stop_fx_on(s, net, On::Player(world), *f);
    }
}

/// Show these appearances on a player for all who see it.
pub fn show_fxs<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, fx: &[u32]) {
    for f in fx {
        show_fx_on(s, net, On::Player(world), *f);
    }
}

/// An item's effects come onto the player wearing or wielding it, before the equipping answer:
/// each that its client is shown (2017: an instrument's own appearance effects, never shown,
/// sent nothing in 21 of 21 wields) a record of its own, cast by the item at its spellcraft and
/// from it, held until the item comes off (flags [`WORN`]), after its appearance when no other
/// record shows it (2017: 20 of 20); then, for an effect a death does not end, the line of its own
/// table naming the item, or "The `<effect>` applies to you." where its table holds none (2017: 176
/// of 200 such records; 276 of 277 of the others had none). An effect that moves a quest moves it
/// then, as it does itself, and holds no record. Returns the ids.
pub fn put_on_worn<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    item: u64,
    effects: &[(u32, f32)],
    clock: Clock,
) -> Vec<u32> {
    let name = s.things.get(item).and_then(|t| t.facts.name);
    let mut ids = Vec::new();
    for (state, spellcraft) in effects {
        let cast = Cast {
            caster: item,
            spellcraft: *spellcraft,
            item,
            ..Cast::default()
        };
        if s.effect_table
            .get(*state)
            .is_some_and(|d| matches!(d.kind, Kind::Quest { .. }))
        {
            apply_on(s, net, On::Player(world), *state, cast, clock);
            continue;
        }
        let Some(def) = s
            .effect_table
            .get(*state)
            .filter(|d| d.client_visible())
            .cloned()
        else {
            continue;
        };
        let shape = Shape {
            flags: WORN,
            categories: None,
            timeout: Some(f32::MAX),
            acting: 0,
        };
        let Some(eid) = add_on(s, net, On::Player(world), &def, cast, shape, clock) else {
            continue;
        };
        ids.push(eid);
        if let (false, Some(effect)) = (def.removed_on_death(), def.name) {
            let line = s.effect_table.line(*state).unwrap_or(learned::APPLIES);
            progress::private(net, world, &applied(line, effect, name));
        }
    }
    ids
}

/// An item's effects come off the player as the item comes off, before the answer: each record
/// it put on taken away (2017: 256 of 257 removals of such records were a take-off's, right
/// before its answer), each appearance stopped right after the removal of the last record showing
/// it, before the answer too (2017, by send order: 24 of 25 unequips with a stop).
pub fn take_off_worn<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, item: u64) {
    let ids: Vec<u32> = s.players.get(&world).map_or_else(Vec::new, |p| {
        p.play
            .effects
            .iter()
            .filter(|e| e.flags & record_flag::EQUIPPED != 0 && e.item == item)
            .map(|e| e.eid)
            .collect()
    });
    if ids.is_empty() {
        return;
    }
    for eid in ids {
        remove_on(s, net, On::Player(world), eid);
    }
    crate::world::keep_player(s, world);
}
