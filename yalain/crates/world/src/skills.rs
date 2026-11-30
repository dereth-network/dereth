//! Skills: the skill repository the client keeps (credits, the skills held), and training and
//! raising skills by the client's own rules.
//!
//! **The rules** are the script library's shared skill code, run here on each skill's saved
//! definition (its cost in credits, the level it may be trained from, its parents and
//! prerequisites, the races it is for, its cap and its advancement table):
//!
//! - **Training** a skill is refused, first failure first, when it is trained already, may not be
//!   trained by a player, the player's level is below its minimum, it is not for the player's race,
//!   it is a hero skill, a parent is untrained, a prerequisite is untrained or below its level, the
//!   player has trained a skill it names as barring it (a class's root names its race's other
//!   roots), or the credits are short of its cost. Trained, the player pays its cost in credits;
//!   each trained parent counts one more trained child and each prerequisite one more dependent; the
//!   skill holds no experience, and is marked trained (and the player's to untrain when the skill
//!   may be).
//! - **A skill's rating** is its granted level, plus a tenth of its trained parents' ratings (each
//!   at most 50), plus the level its experience reaches in its advancement table (the highest level
//!   whose experience it has: none still reaches level 1), at most its cap (for an active skill of
//!   a player who is no hero, at most 50 as well: 2017, 1,268 records above 50, all of heroes, 0 of
//!   16,397 others').
//! - **Raising** a skill costs the experience from what it holds to its table's next level (none at
//!   the table's top). It is refused when the skill cannot be raised, is untrained or being
//!   untrained, is at its cap, or the player's available experience is short of the cost; raised,
//!   the experience moves from the player to the skill.
//! - **Untraining** a skill is refused while another is being untrained, when it is not trained,
//!   may not be untrained or is not the player's to untrain, or a trained child or dependent stands
//!   on it; nothing is trained on a skill being untrained. An effect a world's rule names may
//!   finish an untraining under way at once, as earning its experience again would (a person who
//!   sells the finishing: a step or a give that waits on an untraining under way).
//! - **A complete reset** of a player's skills, or of its hero skills, is held apart for each kind
//!   (granted by an effect a world names, or by an admin) and used by asking to sell them all back:
//!   every skill of the kind the player bought is untrained, its credits back, and the experience
//!   in all of the kind's skills comes back at once; for an hour after, the player may do it again
//!   without another.
//!
//! **The answers** are 2017's (79 trainings and 1,602 raises checked against the costs):
//! training, the parents' and prerequisites' updated information, the repository with the credits
//! left, the skill's information and "You train %1."; raising, the skill's information (its rating
//! before the raise cached, with the time), the available experience and "Your rating in %1 is now
//! %2."; a refusal, its text alone.

use std::collections::HashMap;

use auberean_protocol::ServerMessage;
use auberean_script::args::Arg;
use auberean_script::graph::{Graph, PackedObject};
use auberean_script::library::{Elem, Library};
use auberean_script::native_object::{Item, NativeObject, TextInfo};
use auberean_script::value::FunctionId;
use yalain_net::{ConnId, ServerNet};
use yalain_store::Store;

use crate::calls::Value;
use crate::effect_defs::Reset;
use crate::graph::{hash, Builder, Slot};
use crate::progress::{self, nested, text_with, word};
use crate::session::{self, native, package, TABLE_SIZE};
use crate::start::Nav;
use crate::state::SkillState;
use crate::{quals, Clock, Server};

/// The client functions skills answer with.
pub mod function {
    /// The client's requests: train a skill, raise one.
    pub const TRAIN: u32 = 0x8214_0002;
    pub const RAISE: u32 = 0x8214_000C;
    /// One skill's information.
    pub const UPDATE_INFO: u32 = 0x8214_000D;
    /// The repository itself (its credits), without its skills.
    pub const UPDATE_REPOSITORY: u32 = 0x8214_0011;
    /// A skill forgotten.
    pub const REMOVE_INFO: u32 = 0x8214_0014;
    /// The client's requests to untrain a skill, and to cancel an untraining under way.
    pub const UNTRAIN: u32 = 0x8214_0007;
    pub const UNTRAIN_CANCEL: u32 = 0x8214_0001;
    /// `SellBackAllSkills`, `SellBackAllHeroSkills` and `SellBackAllCraftSkills`: the client's
    /// `/skills reset`, `/heroskills reset` and `/craftskills reset`.
    pub const SELL_BACK_ALL: u32 = 0x8212_0040;
    pub const SELL_BACK_ALL_HERO: u32 = 0x8212_002E;
    pub const SELL_BACK_ALL_CRAFT: u32 = 0x8212_0058;
}

/// What a player who hasn't been granted a reset is told when it asks to sell back all its skills,
/// all its hero skills, or all its craft skills at once: that it may not, and to untrain each instead.
pub mod no_reset {
    pub const SKILLS: (u32, u32) = (0x1624_3A16, super::TEXTS);
    pub const HERO_SKILLS: (u32, u32) = (0x5BA0_B0FC, super::TEXTS);
    pub const CRAFT_SKILLS: (u32, u32) = (0x73EF_12D8, 0x2500_000C);
}

/// A player's complete resets of its skills and of its hero skills, each kind apart: the resets it
/// has been granted and not used (an integer quality), and when it last used one (a time). Using
/// one starts an hour of game time in which it may reset that kind again as often as it likes;
/// after the hour it needs another.
pub mod reset {
    pub const SKILLS_HELD: u32 = 9800;
    pub const HERO_SKILLS_HELD: u32 = 9807;
    pub const SKILLS_LAST: u32 = 306;
    pub const HERO_SKILLS_LAST: u32 = 308;
    /// How long after a reset is used the player may reset again without another, in seconds.
    pub const AGAIN_FOR: f64 = 3_600.0;
    /// What a player granted a reset is told: that it may reset, and by which command.
    pub const SKILLS_GRANTED: (u32, u32) = (0x10CB_9CA5, super::TEXTS);
    pub const HERO_SKILLS_GRANTED: (u32, u32) = (0x6CDD_6D10, super::TEXTS);
    /// What it is told as it resets: every skill untrained, its experience and credits back, and
    /// that it may reset again within the hour.
    pub const SKILLS_DONE: (u32, u32) = (0x32EE_F696, super::TEXTS);
    pub const HERO_SKILLS_DONE: (u32, u32) = (0x0899_C056, super::TEXTS);
    /// Shown as the untraining texts are.
    pub const SHOWN_AS: u32 = super::untraining::SHOWN_AS;
}

/// The untraining texts (in [`TEXTS`]): untrained, with the credits and experience regained;
/// untraining under way, with the experience still to earn; untraining cancelled.
pub mod untraining {
    pub const UNTRAINED: u32 = 0x480E_61DA;
    pub const UNDER_WAY: u32 = 0x48D3_7AD8;
    pub const CANCELLED: u32 = 0x7654_1B62;
    pub const VAR_CREDITS: u32 = 0xB263_AC49;
    pub const VAR_XP: u32 = 0xB140_0000;
    /// The kind of text each is shown as.
    pub const SHOWN_AS: u32 = 8;
    pub const CANCELLED_SHOWN_AS: u32 = 1;
    /// The quality keeping when the player last untrained a skill.
    pub const LAST_UNTRAIN: u32 = 304;
    /// The quality keeping when the player last untrained a perk, and how long until it may again,
    /// in seconds.
    pub const LAST_PERK_UNTRAIN: u32 = 310;
    pub const PERK_WAIT: f64 = 604_800.0;
    /// The kind of the perk that gives a bag's places.
    pub const BAGS_PERK: u32 = super::perk_kind::BAGS;
}

/// A skill being untrained: the skill, the experience the player must earn to finish it (the
/// skill's own), and the player's total experience when it began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Untraining {
    pub skill: u32,
    pub xp: u64,
    pub total_at_start: u64,
}

/// Why a training or a raise is refused (the library's codes).
pub mod refusal {
    pub const TRAINED: u32 = 30_000;
    pub const LEVEL: u32 = 30_001;
    pub const RACE: u32 = 30_002;
    pub const PARENT: u32 = 30_003;
    pub const PREREQUISITE: u32 = 30_004;
    pub const BARRED: u32 = 30_005;
    pub const CREDITS: u32 = 30_006;
    pub const UNTRAINED: u32 = 30_009;
    pub const BEING_UNTRAINED: u32 = 30_010;
    pub const CAP: u32 = 30_011;
    pub const EXPERIENCE: u32 = 30_012;
    pub const CANNOT_RAISE: u32 = 30_037;
    pub const NOT_BY_PLAYER: u32 = 30_040;
    pub const HERO: u32 = 30_047;
    /// What untraining refuses, first failure first (the library's codes): the skill's definition,
    /// or its holder's record of it, doesn't let the player; another skill is being untrained; a
    /// trained child or dependent stands on it. And a skill trained on one being untrained.
    pub const NOT_UNTRAINABLE: u32 = 30_007;
    pub const NOT_PLAYERS_TO_UNTRAIN: u32 = 30_008;
    pub const ALREADY_UNTRAINING: u32 = 30_031;
    pub const HAS_CHILDREN: u32 = 30_033;
    pub const PARENT_BEING_UNTRAINED: u32 = 30_036;
    pub const HAS_DEPENDENTS: u32 = 30_049;
    /// And these, by when it asks: a skill still on its timer; a perk within a week of the last one
    /// untrained; the bags' perk with its last bag full.
    pub const ON_ITS_TIMER: u32 = 30_030;
    pub const PERK_TOO_SOON: u32 = 30_035;
    pub const LAST_BAG_FULL: u32 = 30_050;
}

/// The texts of skills, in their table.
pub const TEXTS: u32 = 0x2500_04AA;
pub mod text {
    pub const TRAINED_IT: u32 = 0x5B66_1385;
    pub const RAISED_IT: u32 = 0x903D_FFF9;
}
/// The variables of those texts: the skill's name, its new rating.
pub const VAR_SKILL: u32 = 0x272E_4CC9;
pub const VAR_RATING: u32 = 0x1916_B459;

/// A refusal's text: 2017's for the three it showed (already trained, short of experience, at the
/// cap), the rest the table's lines that say the same (never seen in 2017).
#[must_use]
pub const fn refusal_text(code: u32) -> u32 {
    match code {
        refusal::TRAINED => 0x83AA_CFBE,
        refusal::EXPERIENCE => 0xF08B_04F9,
        refusal::CAP => 0x67D4_B0E9,
        refusal::LEVEL => 0xD344_4C77,
        refusal::RACE => 0x38A0_983D,
        refusal::PARENT => 0x75B4_0A93,
        refusal::PREREQUISITE => 0xD766_7171,
        refusal::BARRED => 0xA667_5BCE,
        refusal::CREDITS => 0xC036_658E,
        refusal::UNTRAINED => 0xD14A_05D7,
        refusal::NOT_BY_PLAYER => 0x337D_77B9,
        _ => 0xD8E1_92AB,
    }
}

/// Skill flags.
pub mod flag {
    pub const MAY_UNTRAIN: u32 = 0x1;
    pub const CANNOT_RAISE: u32 = 0x4;
    pub const NOT_BY_PLAYER: u32 = 0x8;
    pub const HERO: u32 = 0x10;
    /// A toggled skill: its use turns its effects on until its next use turns them off.
    pub const TOGGLE: u32 = 0x20;
    /// At no vigor a player rates nothing in it.
    pub const NOTHING_AT_NO_VIGOR: u32 = 0x40;
}

/// A skill information's mask.
pub mod mask {
    pub const TRAINED: u32 = 0x1;
    pub const PLAYERS_TO_UNTRAIN: u32 = 0x2;
    pub const CANNOT_RAISE: u32 = 0x10;
}

/// One of a used skill's hooks: what lands on the target when the skill's animation reaches it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hook {
    /// A hook with its own damage numbers (the static kind), else one that plays effects only.
    pub damages: bool,
    pub flags: u32,
    /// Its damage: added, and the share of the weapon's (the static kind's).
    pub add: f32,
    pub mult: f32,
    /// Its chance to fire, and the radius it reaches around the target (0 for the target alone).
    pub chance: f32,
    pub radius: f32,
    pub anim_hook: u32,
    /// The missile it throws (its template; 0 for none) and its speed.
    pub missile: u32,
    pub missile_speed: f32,
    /// The target's behaviors and effects on a hit, a miss and a critical.
    pub target_behavior: [u32; 3],
    pub target_fx: [u32; 3],
    /// The attacker's effects on a hit, a miss and a critical.
    pub attacker_fx: [u32; 3],
    /// The damage it adds by the user's rating in the skill (the linear kind's: its points, each a
    /// rating and the damage added there); empty for a hook that adds none by rating.
    pub add_by_rating: Vec<(f32, f32)>,
}

impl Hook {
    /// The damage this hook adds at a rating in its skill: along the lines between its points, held
    /// at the ends, rounded down; the static kind's own add for a hook without points.
    #[must_use]
    pub fn added_at(&self, rating: f32) -> f32 {
        let pts = &self.add_by_rating;
        let (Some(first), Some(last)) = (pts.first(), pts.last()) else {
            return self.add;
        };
        if rating <= first.0 {
            return first.1.floor();
        }
        if rating >= last.0 {
            return last.1.floor();
        }
        let i = pts
            .iter()
            .position(|p| rating < p.0)
            .unwrap_or(pts.len() - 1);
        let ((r0, v0), (r1, v1)) = (pts[i.saturating_sub(1)], pts[i]);
        let t = (rating - r0) / (r1 - r0).max(f32::EPSILON);
        (v0 + t * (v1 - v0)).floor()
    }

    /// What this hook adds to its user's hit at a rating: by its points; nothing for a hook without
    /// (2017: the plain hits of 16 skills with points above the same player's unrated basic hits
    /// on the same target within 6 s: 168 for 158 at a rating of 30, n 149; 143 for 140 at 35, n
    /// 117; 160 for 160 at 40, n 45).
    #[must_use]
    pub fn rated_add(&self, rating: f32) -> i32 {
        if self.add_by_rating.is_empty() {
            0
        } else {
            dereth_primitives::num::to_i32(self.added_at(rating))
        }
    }
}

/// How a skill that is used works: its reach, its waits, its vigor, the implements it is used
/// with, what it plays and what it does to its target.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage {
    /// The distances it is used between, in meters (-1: none).
    pub min_range: f32,
    pub max_range: f32,
    /// How long after a use it may be used again, and how long its own timer runs (a recall's),
    /// in seconds; the least time a use takes, and how long it powers up first.
    pub recovery: f32,
    pub reset: f32,
    pub min_use: f32,
    pub powerup: f32,
    pub powerup_behavior: u32,
    /// Its vigor: added to the cost, the share of the greatest vigor, the least the user needs.
    pub vigor_add: f32,
    pub vigor_mult: f32,
    pub min_vigor: f32,
    /// Its focus: what a use adds to its user's focus at rating 1 and at the skill's cap
    /// (negative: a cost), the line between them by rating.
    pub focus_add: (f32, f32),
    /// The implements it is used with, in the right hand and the left (bits of implement kinds;
    /// negative: any).
    pub implements_right: i32,
    pub implements_left: i32,
    /// The kinds of target it takes.
    pub valid_targets: u32,
    /// The classes of pet it may be aimed at, when it is aimed at pets alone.
    pub valid_pet_class: u32,
    /// The kinds of object it may be aimed at, when it names them.
    pub valid_object_kinds: Vec<u32>,
    /// What the user plays on another: a hit, a miss, a critical; and on itself: a hit, a miss.
    pub behavior_other: [u32; 3],
    pub behavior_self: [u32; 2],
    /// The effects it puts on its target and on its user (their saved states), and the effects
    /// its user must carry to use it (a combination's earlier skill leaves one).
    pub target_effects: Vec<u32>,
    pub user_effects: Vec<u32>,
    pub required_effects: Vec<u32>,
    /// The effects whose carrier may not use it.
    pub barring_effects: Vec<u32>,
    /// The skills its user must have trained to use it, each at the rating named.
    pub use_prereqs: Vec<(u32, u32)>,
    pub hooks: Vec<Hook>,
    pub ui_flags: u32,
    /// How much faster its definition says it goes, for the few that say.
    pub combat_speed: Option<f32>,
    /// Its use bars it for a while after (an effect the use leaves on its user blocks the skill):
    /// a creature's special waits 40 s before it is used again.
    pub barred_after: bool,
}

/// A skill's definition.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkillDef {
    pub id: u32,
    /// Its definition's saved state.
    pub state: u32,
    pub name: (u32, u32),
    /// Its icon (a picture); a summoning skill's pets show it.
    pub icon: u32,
    pub cost: u32,
    pub hero_cost: u32,
    pub min_level: u32,
    pub cap: u32,
    pub table: u32,
    pub flags: u32,
    /// Its parents and prerequisites, each with the rating it needs.
    pub parents: Vec<(u32, u32)>,
    pub prereqs: Vec<(u32, u32)>,
    /// The skills whose holder may not train it: a class's root names its race's other roots, a
    /// Paragon the other Paragons, a perk its opposite.
    pub barring: Vec<u32>,
    /// The races it is for (0: all).
    pub species: u32,
    /// An active skill (one used), capped at 50 for players who are no heroes.
    pub active: bool,
    /// One of the basic attacks a run swings (it has weights to be drawn by).
    pub auto_attack: bool,
    /// How it is used, for a skill that is.
    pub usage: Option<Usage>,
    /// The kind of attack it is (melee, missile, magic), by its name's family; none for a skill
    /// that is no attack of a kind.
    pub kind: Option<crate::rules::Kind>,
    /// A skill a creature uses on itself or its friends (a heal, a buff), by its name.
    pub helps: bool,
    /// The attribute it rates (0: none; [`ARCANE_LORE_CATEGORY`] Arcane Lore), and its measure of
    /// it: the attribute is its rating times that.
    pub category: u32,
    pub attribute_mod: f32,
    /// What it gives, for a skill that is a perk.
    pub perk: Option<Perk>,
    /// The threshold its class sets for its landed attacks to be critical ([`critical_threshold`]);
    /// none when no class of it sets one.
    pub critical_threshold: Option<f32>,
    /// How much more its class says a critical does than its plain hit ([`critical_modifier`]); none
    /// when no class of it sets it.
    pub critical_modifier: Option<f32>,
    /// The chance its class sets that a landed blow of it takes its user's damage pool
    /// ([`DAMAGE_CATEGORY`]), and its measure of that pool ([`damage_pool_chance`],
    /// [`damage_pool_modifier`]); none for a skill that is not used.
    pub damage_pool_chance: Option<f32>,
    pub damage_pool_modifier: Option<f32>,
    /// What its user's accuracy and its target's evasion are made of when it attacks
    /// ([`rating_parts`]); empty for a skill whose class names none.
    pub accuracy: Vec<RatingPart>,
    pub evasion: Vec<RatingPart>,
    /// How much more, in percent, its harm counts when a creature thinks again about whom it fights:
    /// the taunt bonus its class sets ([`taunt_bonus`]) and the share of its damage creatures notice
    /// ([`notices_damage`]); none when no class of it sets them.
    pub taunt_bonus: Option<f32>,
    pub notices_damage: Option<f32>,
    /// A use whose effect fails (a summoning that can't set its pet down) leaves it unused, with no
    /// recovery to wait: its definition says so, as summonings', walls' and decoys' do; every
    /// other skill's starts the recovery all the same.
    pub unused_on_failure: bool,
}

/// One part of an attack's accuracy or its target's evasion: what is rated, and how many points
/// each point of it is worth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RatingPart {
    pub of: Rated,
    pub weight: f32,
}

/// What a part of a rating counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rated {
    /// The holder's level part ([`crate::ratings`]).
    Level,
    /// The holder's rating in a skill.
    Skill(u32),
}

/// What a perk gives: its kind, its value, and its priority among the perks of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Perk {
    pub kind: u32,
    pub value: f64,
    pub priority: i32,
}

/// The kinds of perk this server gives effect to.
pub mod perk_kind {
    /// Items bring this many times their worth into the money bag.
    pub const TRANSMUTATION: u32 = 19;
    /// Each use of a summoned node gives this many more units.
    pub const MINED_UNITS: u32 = 27;
    /// Vigor regained by night, and by day.
    pub const NOCTURNAL: u32 = 1;
    pub const DIURNAL: u32 = 2;
    /// Experience a kill pays, times this.
    pub const FAST_LEARNER: u32 = 20;
    /// The share of what swimming costs that is not lost.
    pub const SWIMMING: u32 = 17;
    /// What a vital's greatest gains: vigor, health, focus.
    pub const INTELLIGENCE: u32 = 39;
    pub const VITALITY: u32 = 40;
    pub const HEROISM: u32 = 41;
    /// Places more in the last bag.
    pub const BAGS: u32 = 18;
    /// The chance a death takes no vitae.
    pub const DEATH_HARDINESS: u32 = 16;
    /// Points on the chance a use of a node is a rich find.
    pub const PROSPECTOR: u32 = 29;
    /// Units more each use of a node of one material gives: by the mining craft skill (its saved
    /// state), Iron Miner, Crystal Miner, Silver Miner, Lumberjack, Stone Miner.
    pub const MATERIAL_UNITS: [(u32, u32); 5] = [
        (0x6F00_069C, 43),
        (0x6F00_069B, 44),
        (0x6F00_069D, 45),
        (0x6F00_069F, 46),
        (0x6F00_069E, 47),
    ];
}

/// The type of the qualities effects change to change a perk: an effect names a kind of perk as
/// `PERK_QUALITY << 16 | kind`.
pub const PERK_QUALITY: u32 = 0x84;

/// The quality effects change to change a kind of perk.
#[must_use]
pub const fn perk_quality(kind: u32) -> u32 {
    PERK_QUALITY << 16 | kind
}

/// What a player has of a kind of perk: what its skills give ([`perk_value`]) as its effects change
/// it ([`crate::effects::chained_perk`]). An effect that raises a perk adds to the rank held, and
/// gives it, from nothing, to a player that holds no rank; none when it holds none and no effect
/// changes it.
#[must_use]
pub fn player_perk<S: Store>(s: &Server<S>, p: &crate::world::Player, kind: u32) -> Option<f64> {
    let starting = s.start.skills.get(&p.race).map_or(&[][..], Vec::as_slice);
    let skills = held(starting, &p.play.skills);
    perk_with_effects(s, p, &skills, kind)
}

/// [`player_perk`] for a player whose skills held are already gathered.
#[must_use]
pub fn perk_with_effects<S: Store>(
    s: &Server<S>,
    p: &crate::world::Player,
    skills: &[Held],
    kind: u32,
) -> Option<f64> {
    crate::effects::chained_perk(
        &s.effect_table,
        &p.play.effects,
        perk_quality(kind),
        perk_value(&s.skill_table, skills, kind),
    )
}

/// The places the bags' perk a character holds adds to its last bag: of its ranks held, the
/// highest's. Its skills alone: the pack's places follow its skills as they change, never an
/// effect's start or end.
#[must_use]
pub fn bag_places(table: &SkillTable, skills: &[Held]) -> u32 {
    perk_value(table, skills, perk_kind::BAGS).map_or(0, |v| {
        // A rank's value is a whole number of places.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let places = v.max(0.0).min(f64::from(u32::MAX)) as u32;
        places
    })
}

/// What a character holding these skills has of a kind of perk: of those it holds, the one with the
/// highest priority, the first found on a tie.
#[must_use]
pub fn perk_value(table: &SkillTable, skills: &[Held], kind: u32) -> Option<f64> {
    let mut best: Option<Perk> = None;
    for perk in skills
        .iter()
        .filter_map(|h| table.skills.get(&h.skill)?.perk)
        .filter(|p| p.kind == kind)
    {
        if best.is_none_or(|b| perk.priority > b.priority) {
            best = Some(perk);
        }
    }
    best.map(|p| p.value)
}

/// The attribute category of the skills that rate a player's Arcane Lore.
pub const ARCANE_LORE_CATEGORY: u32 = 5;

/// Every skill's definition, and the advancement tables (the experience each level needs).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkillTable {
    pub skills: HashMap<u32, SkillDef>,
    pub tables: HashMap<u32, Vec<u64>>,
    /// Each skill by the library's package of its definition.
    pub by_package: HashMap<u32, u32>,
}

impl SkillTable {
    /// Every skill's definition (each skill's saved state, found by its name in the skills'
    /// enumeration: the package of that name, its state `0x70000000` + the package), each skill by
    /// that package, and the advancement tables they name. A skill whose state does not read is
    /// left out.
    #[must_use]
    pub fn read(
        lib: &Library,
        names: &[(u32, String)],
        graph: &dyn Fn(u32) -> Option<Graph>,
    ) -> Self {
        let mut t = Self::default();
        for (skill, name) in names {
            let Some(pkg) = lib.package_id(name) else {
                continue;
            };
            let Some(g) = graph(0x7000_0000 | pkg) else {
                continue;
            };
            if let Ok(mut d) = SkillDef::from_state(*skill, lib, &g) {
                d.kind = crate::rules::kind_of_name(name);
                d.helps = crate::rules::helps_by_name(name);
                d.critical_threshold = critical_threshold(lib, pkg);
                d.critical_modifier = critical_modifier(lib, pkg);
                d.damage_pool_chance = damage_pool_chance(lib, pkg);
                d.damage_pool_modifier = damage_pool_modifier(lib, pkg);
                d.taunt_bonus = taunt_bonus(lib, pkg);
                d.notices_damage = notices_damage(lib, pkg);
                t.skills.insert(*skill, d);
                t.by_package.insert(pkg, *skill);
            }
        }
        let parts: Vec<(u32, Vec<RatingPart>, Vec<RatingPart>)> = t
            .by_package
            .iter()
            .map(|(pkg, skill)| {
                let (accuracy, evasion) = rating_parts(lib, *pkg, &t.by_package);
                (*skill, accuracy, evasion)
            })
            .collect();
        for (skill, accuracy, evasion) in parts {
            if let Some(d) = t.skills.get_mut(&skill) {
                d.accuracy = accuracy;
                d.evasion = evasion;
            }
        }
        let tables: std::collections::BTreeSet<u32> = t.skills.values().map(|d| d.table).collect();
        for id in tables {
            if let Some(rows) = graph(id).and_then(|g| table_from_state(lib, &g).ok()) {
                t.tables.insert(id, rows);
            }
        }
        t
    }
}

/// The functions of a used skill's class that set how much more its harm counts when a creature
/// draws whom it fights.
const SET_TAUNT_BONUS: &str = "SetTauntBonus";
const SET_NOTICES_DAMAGE: &str = "SetMonsterNoticesDamageMod";

/// The taunt bonus a skill's class sets ([`set_by_class`]): Courage in Arms 5, the Lashers' 2, an
/// Avenger's strikes -0.5.
#[must_use]
pub fn taunt_bonus(lib: &Library, package: u32) -> Option<f32> {
    set_by_class(lib, package, SET_TAUNT_BONUS)
}

/// The share of its damage, in percent over the whole, a skill's class says creatures notice
/// ([`set_by_class`]): the Pain skills' 0.5.
#[must_use]
pub fn notices_damage(lib: &Library, package: u32) -> Option<f32> {
    set_by_class(lib, package, SET_NOTICES_DAMAGE)
}

/// The function of a used skill's class that sets the threshold for its attacks' criticals.
const SET_CRITICAL_THRESHOLD: &str = "SetCriticalThreshold";
/// The function of a used skill's class that sets how much more its attacks' criticals do.
const SET_CRITICAL_MODIFIER: &str = "SetCriticalModifier";

/// The threshold a skill's class sets for its landed attacks to be critical ([`set_by_class`]).
#[must_use]
pub fn critical_threshold(lib: &Library, package: u32) -> Option<f32> {
    set_by_class(lib, package, SET_CRITICAL_THRESHOLD)
}

/// How much more a skill's class says its critical does than its plain hit ([`set_by_class`]):
/// 1.2 for most specials, 2 for the critical kind's (threshold 1.8) and players' basic attacks.
#[must_use]
pub fn critical_modifier(lib: &Library, package: u32) -> Option<f32> {
    set_by_class(lib, package, SET_CRITICAL_MODIFIER)
}

/// The function of a used skill's class that sets the chance a landed blow takes the damage pool.
const SET_DAMAGE_POOL_CHANCE: &str = "SetDamageAttributeChance";
/// The function of a used skill's class that sets its measure of the damage pool.
const SET_DAMAGE_POOL_MODIFIER: &str = "SetDamageAttributeModifier";

/// The attribute category of the skills that rate a player's damage pool: what a landed blow of a
/// used skill may add, at that skill's chance, times its measure.
pub const DAMAGE_CATEGORY: u32 = 3;

/// The chance a skill's class sets that a landed blow of it takes the damage pool
/// ([`set_by_class`]): every used skill's base sets 0; the basic attacks 0.1, the specials 0.4, 0.6
/// or 0.8.
#[must_use]
pub fn damage_pool_chance(lib: &Library, package: u32) -> Option<f32> {
    set_by_class(lib, package, SET_DAMAGE_POOL_CHANCE)
}

/// A skill's class's measure of the damage pool ([`set_by_class`]): every used skill's base sets 1.
#[must_use]
pub fn damage_pool_modifier(lib: &Library, package: u32) -> Option<f32> {
    set_by_class(lib, package, SET_DAMAGE_POOL_MODIFIER)
}

/// What a skill's class sets by one of the used skills' setters (`setter`, a function of the
/// package skills that are used derive from): the float literal its constructor (its own, else the
/// nearest of its bases') passes to it, the last call with one counting; none when none of them
/// sets it with a literal. Its definition does not hold it.
#[must_use]
pub fn set_by_class(lib: &Library, package: u32, setter: &str) -> Option<f32> {
    let setter = lib
        .package_id(ACTIVE_SKILL)
        .and_then(|p| lib.package(p))?
        .functions
        .iter()
        .find(|f| f.name == setter)?
        .id
        .0;
    let mut at = lib.export_of(package);
    let mut guard = 0;
    while let Some(i) = at {
        let p = lib.packages.get(i)?;
        let found = p
            .functions
            .iter()
            .filter(|f| f.name == "constructor")
            .find_map(|f| float_passed(lib, f.offset?, f.size, setter));
        if found.is_some() {
            return found;
        }
        at = p.parent;
        guard += 1;
        if guard > lib.packages.len() {
            return None;
        }
    }
    None
}

/// The float literal pushed before the last call of `setter` in the code at a byte offset and size
/// (the receiver pushed for the call leaves it alone; anything else pushed clears it).
fn float_passed(lib: &Library, offset: u32, size: u32, setter: u32) -> Option<f32> {
    use auberean_script::opcode::{length, low_byte, op, tag_of};
    use auberean_script::value::{tag, FunctionId};
    let start = (offset / 4) as usize;
    let end = (start + (size / 4) as usize).min(lib.code.len());
    let mut float: Option<f32> = None;
    let mut found = None;
    let mut at = start;
    while at < end {
        let word = lib.code[at];
        match low_byte(word) {
            op::PUSH if tag_of(word) == tag::FLOAT => {
                float = lib.code.get(at + 1).map(|v| f32::from_bits(*v));
            }
            op::LOAD_THIS => {}
            op::CALL | op::THIS_CALL | op::LOAD_CALL | op::FIELD_LOAD_CALL => {
                let id = lib.code.get(at + 1).copied().unwrap_or(0);
                if id & !FunctionId::DIRECT == setter & !FunctionId::DIRECT {
                    found = float.or(found);
                }
                float = None;
            }
            _ => float = None,
        }
        at += length(&lib.code, at).unwrap_or(1);
    }
    found
}

/// The functions of a used skill's class that add a part to its user's accuracy and to its
/// target's evasion, and the package whose part is the level part.
const ADD_ACCURACY: &str = "AddALCalculator";
const ADD_EVASION: &str = "AddRLCalculator";
const LEVEL_PART: &str = "AbilityCalculatorLevel";

/// What a skill's attacks rate: the parts its class's constructors (its own and its bases') add to
/// its user's accuracy and to its target's evasion, each the instance passed (a skill, or the level
/// part) with the literal weight passed beside it. A part of anything else is left out.
#[must_use]
pub fn rating_parts(
    lib: &Library,
    package: u32,
    skills: &HashMap<u32, u32>,
) -> (Vec<RatingPart>, Vec<RatingPart>) {
    let id_of = |name: &str| {
        lib.package_id(ACTIVE_SKILL)
            .and_then(|p| lib.package(p))
            .and_then(|p| p.functions.iter().find(|f| f.name == name))
            .map(|f| f.id.0 & !FunctionId::DIRECT)
    };
    let (Some(al), Some(rl)) = (id_of(ADD_ACCURACY), id_of(ADD_EVASION)) else {
        return (Vec::new(), Vec::new());
    };
    let level = lib.package_id(LEVEL_PART);
    let mut out = (Vec::new(), Vec::new());
    let mut at = lib.export_of(package);
    let mut guard = 0;
    while let Some(i) = at {
        let Some(p) = lib.packages.get(i) else { break };
        for f in p.functions.iter().filter(|f| f.name == "constructor") {
            let Some(offset) = f.offset else { continue };
            for (adder, of, weight) in parts_added(lib, offset, f.size, (al, rl)) {
                let of = if Some(of) == level {
                    Rated::Level
                } else if let Some(skill) = skills.get(&of) {
                    Rated::Skill(*skill)
                } else {
                    continue;
                };
                let part = RatingPart { of, weight };
                if adder == al {
                    out.0.push(part);
                } else {
                    out.1.push(part);
                }
            }
        }
        at = p.parent;
        guard += 1;
        if guard > lib.packages.len() {
            break;
        }
    }
    out
}

/// The calls of either adder in the code at a byte offset and size: the adder, the package of the
/// instance passed (the last call before it), and the float literal passed (the last pushed).
fn parts_added(lib: &Library, offset: u32, size: u32, adders: (u32, u32)) -> Vec<(u32, u32, f32)> {
    use auberean_script::opcode::{length, low_byte, op, tag_of};
    use auberean_script::value::tag;
    let start = (offset / 4) as usize;
    let end = (start + (size / 4) as usize).min(lib.code.len());
    let (mut float, mut instance) = (None, None);
    let mut out = Vec::new();
    let mut at = start;
    while at < end {
        let word = lib.code[at];
        match low_byte(word) {
            op::PUSH if tag_of(word) == tag::FLOAT => {
                float = lib.code.get(at + 1).map(|v| f32::from_bits(*v));
            }
            op::CALL | op::THIS_CALL | op::LOAD_CALL | op::FIELD_LOAD_CALL => {
                let id = lib.code.get(at + 1).copied().unwrap_or(0) & !FunctionId::DIRECT;
                if id == adders.0 || id == adders.1 {
                    if let (Some(w), Some(p)) = (float, instance) {
                        out.push((id, p, w));
                    }
                    (float, instance) = (None, None);
                } else {
                    instance = Some(FunctionId(id).package());
                }
            }
            _ => {}
        }
        at += length(&lib.code, at).unwrap_or(1);
    }
    out
}

/// The skills' names (an enumeration: a skill's value and its definition's package name).
pub const SKILL_NAMES: u32 = 0x2300_000F;
/// A reference to nothing.
const NULL: u32 = u32::MAX;

/// The definition's field naming its advancement table.
const ADVANCEMENT_FIELD: &str = concat!("mdidAdv", "Table");

/// The package perks derive from.
const PERK_SKILL: &str = "PerkSkill";

/// The package skills that are used derive from.
pub const ACTIVE_SKILL: &str = "ActiveSkill";

impl SkillDef {
    /// Read a skill's definition from its saved state's graph.
    ///
    /// # Errors
    /// A field the definition should hold is missing.
    pub fn from_state(id: u32, lib: &Library, g: &Graph) -> Result<Self, String> {
        let nav = Nav::new(lib, g);
        let root = nav.object(g.root().ok_or("an empty graph")?)?;
        let pairs = |name: &str| -> Result<Vec<(u32, u32)>, String> {
            let r = nav.field(root, name)?;
            if r == 0 || r == NULL {
                return Ok(Vec::new());
            }
            nav.entries(r)?
                .into_iter()
                .map(|(k, v)| Ok((Nav::word(k)?, Nav::word(v)?)))
                .collect()
        };
        let name = match nav
            .field(root, "mName")
            .ok()
            .filter(|r| *r != 0 && *r != NULL)
        {
            Some(r) => match nav.native(r)? {
                NativeObject::TextInfo(t) => (t.string_id, t.table),
                _ => (0, 0),
            },
            None => (0, 0),
        };
        let active = lib
            .package_id(ACTIVE_SKILL)
            .is_some_and(|a| lib.derives_from(root.package_id(), a));
        Ok(Self {
            id,
            state: root.state,
            name,
            icon: nav.field(root, "mIcon").unwrap_or(0),
            cost: nav.field(root, "mCost")?,
            hero_cost: nav.field(root, "mHeroCost").unwrap_or(0),
            min_level: nav.field(root, "mMinCharLevel")?,
            cap: nav.field(root, "mAdvCap")?,
            table: nav.field(root, ADVANCEMENT_FIELD)?,
            flags: nav.field(root, "m_skillFlags")?,
            parents: pairs("mParents")?,
            prereqs: pairs("mPrereqs")?,
            barring: pairs("mBarringSkills")?
                .into_iter()
                .map(|(s, _)| s)
                .collect(),
            species: nav.field(root, "mAllowedSpecies").unwrap_or(0),
            active,
            auto_attack: active
                && nav
                    .field(root, "m_WeightHash")
                    .ok()
                    .filter(|r| *r != 0 && *r != NULL)
                    .and_then(|r| nav.entries(r).ok())
                    .is_some_and(|e| !e.is_empty()),
            usage: if active {
                Usage::from_object(&nav, root).ok()
            } else {
                None
            },
            kind: None,
            helps: false,
            category: nav.field(root, "m_category").unwrap_or(0),
            // A double, in two slots.
            #[allow(clippy::cast_possible_truncation)]
            attribute_mod: nav.double(root, "m_attributeMod").map_or(1.0, |v| v as f32),
            perk: lib
                .package_id(PERK_SKILL)
                .is_some_and(|a| lib.derives_from(root.package_id(), a))
                .then(|| {
                    Some(Perk {
                        kind: nav.field(root, "m_perkType").ok()?,
                        value: nav.double(root, "m_value").ok()?,
                        priority: nav.field(root, "m_priority").ok()?.cast_signed(),
                    })
                })
                .flatten(),
            critical_threshold: None,
            critical_modifier: None,
            damage_pool_chance: None,
            damage_pool_modifier: None,
            accuracy: Vec::new(),
            evasion: Vec::new(),
            taunt_bonus: None,
            notices_damage: None,
            unused_on_failure: nav
                .field(root, "mShouldStartTimerOnEffectFailure")
                .is_ok_and(|v: u32| v == 0),
        })
    }
}

/// The skills a definition names to be trained before it is used, with their ratings.
fn use_prereqs(nav: &Nav<'_>, o: &PackedObject) -> Vec<(u32, u32)> {
    nav.field(o, "m_UsePrereqSkills")
        .ok()
        .filter(|r| *r != 0 && *r != NULL)
        .and_then(|r| nav.entries(r).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| Some((Nav::word(k).ok()?, Nav::word(v).ok()?)))
        .collect()
}

impl Usage {
    /// Read how a skill is used from its definition's object.
    ///
    /// # Errors
    /// A field every used skill holds is missing.
    pub fn from_object(nav: &Nav<'_>, o: &PackedObject) -> Result<Self, String> {
        let num = |name: &str| nav.number(o, name);
        let word = |name: &str| nav.field(o, name);
        let hooks = nav
            .list(o, "m_Hooks")?
            .into_iter()
            .map(|h| Hook::from_object(nav, h))
            .collect::<Result<_, _>>()?;
        let target_effects = nav.states(o, "m_TargetEffects")?;
        let user_effects = nav.states(o, "m_UserEffects").unwrap_or_default();
        let required_effects = nav.states(o, "m_ReqEffects").unwrap_or_default();
        Ok(Self {
            min_range: num("m_MinRange")?,
            max_range: num("m_MaxRange")?,
            recovery: num("m_RecoveryTime")?,
            reset: num("m_ResetTime")?,
            min_use: num("m_MinUseTime")?,
            powerup: num("m_PowerupTime")?,
            powerup_behavior: word("m_powerUpBehavior")?,
            vigor_add: num("m_VigorModAdd")?,
            vigor_mult: num("m_VigorModMult")?,
            min_vigor: num("m_MinVigor")?,
            focus_add: (
                num("m_startFocusModAdd").unwrap_or(0.0),
                num("m_endFocusModAdd").unwrap_or(0.0),
            ),
            implements_right: word("m_AllowedImplementsRight")?.cast_signed(),
            implements_left: word("m_AllowedImplementsLeft")?.cast_signed(),
            valid_targets: word("m_validTargets")?,
            valid_pet_class: word("m_validPetOnly").unwrap_or(0),
            valid_object_kinds: nav
                .field(o, "m_validWeenieTypes")
                .ok()
                .and_then(|r| nav.native(r).ok())
                .map_or_else(Vec::new, |n| match n {
                    NativeObject::HashSet(h) => h
                        .buckets
                        .iter()
                        .flatten()
                        .filter_map(|i| match i {
                            Item::Word(w) => Some(*w),
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                }),
            behavior_other: [
                word("m_BehaviorOtherHit")?,
                word("m_BehaviorOtherMiss")?,
                word("m_BehaviorOtherCrit")?,
            ],
            behavior_self: [word("m_BehaviorSelfHit")?, word("m_BehaviorSelfMiss")?],
            target_effects,
            user_effects,
            required_effects,
            barring_effects: nav.states(o, "m_BarringEffects").unwrap_or_default(),
            use_prereqs: use_prereqs(nav, o),
            hooks,
            ui_flags: word("m_uiFlags")?,
            combat_speed: num("m_fCombatSpeedModifier").ok().filter(|m| *m != 1.0),
            barred_after: !nav
                .states(o, "m_BarringEffects")
                .unwrap_or_default()
                .is_empty(),
        })
    }
}

impl Hook {
    /// Read one of a skill's hooks.
    ///
    /// # Errors
    /// A field every hook holds is missing.
    pub fn from_object(nav: &Nav<'_>, o: &PackedObject) -> Result<Self, String> {
        let num = |name: &str| nav.number(o, name);
        let word = |name: &str| nav.field(o, name);
        let damages = nav.number(o, "m_AddMod").is_ok();
        Ok(Self {
            damages,
            flags: word("m_flags")?,
            add: num("m_AddMod").unwrap_or(0.0),
            mult: num("m_MultMod").unwrap_or(0.0),
            chance: num("m_chanceToFire")?,
            radius: num("mAttackAreaRadius")?,
            anim_hook: word("m_animHookIndex")?,
            missile: word("m_missileEntityDID")?,
            missile_speed: num("m_missileInitialSpeed")?,
            target_behavior: [
                word("mTargetBehaviorHit")?,
                word("mTargetBehaviorMiss")?,
                word("mTargetBehaviorCrit")?,
            ],
            target_fx: [
                word("mTargetFXHit")?,
                word("mTargetFXMiss")?,
                word("mTargetFXCrit")?,
            ],
            attacker_fx: [
                word("mAttackerFXHit")?,
                word("mAttackerFXMiss")?,
                word("mAttackerFXCrit")?,
            ],
            add_by_rating: nav
                .list(o, "m_addDmgData")
                .unwrap_or_default()
                .into_iter()
                .filter_map(|d| {
                    Some((
                        nav.number(d, "m_level").ok()?,
                        nav.number(d, "m_value").ok()?,
                    ))
                })
                .collect(),
        })
    }
}

/// Read an advancement table's graph: the experience of each level, from 0.
///
/// # Errors
/// The table's list is missing.
pub fn table_from_state(lib: &Library, g: &Graph) -> Result<Vec<u64>, String> {
    let nav = Nav::new(lib, g);
    let root = nav.object(g.root().ok_or("an empty graph")?)?;
    nav.items(nav.field(root, "mMap")?)?
        .into_iter()
        .map(|i| match i {
            Item::Long(v) => Ok(v),
            Item::Word(v) => Ok(u64::from(v)),
            other => Err(format!("{other:?} in an advancement table")),
        })
        .collect()
}

/// The level an amount of experience reaches in an advancement table: the highest whose
/// experience it has (0 when even the first is more).
#[must_use]
pub fn table_level(table: &[u64], xp: u64) -> u32 {
    let n = table.iter().take_while(|v| **v <= xp).count();
    u32::try_from(n.saturating_sub(1)).unwrap_or(0)
}

/// The experience a raise costs from what a skill holds: to its table's next level, none at the
/// top.
#[must_use]
pub fn raise_cost(table: &[u64], xp: u64) -> u64 {
    let l = table_level(table, xp) as usize;
    table.get(l + 1).map_or(0, |next| next.saturating_sub(xp))
}

/// A skill a player holds: its definition's id, its granted level, its experience, its mask, its
/// cost when learned, its trained children and dependents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub skill: u32,
    pub granted: u32,
    pub xp: u64,
    pub mask: u32,
    pub cost: u32,
    pub children: u32,
    pub dependents: u32,
}

impl From<SkillState> for Held {
    fn from(s: SkillState) -> Self {
        Self {
            skill: s.skill,
            granted: s.granted,
            xp: s.spent,
            mask: s.mask,
            cost: s.cost,
            children: s.children,
            dependents: s.dependents,
        }
    }
}

impl From<Held> for SkillState {
    fn from(h: Held) -> Self {
        Self {
            skill: h.skill,
            granted: h.granted,
            mask: h.mask,
            cost: h.cost,
            children: h.children,
            dependents: h.dependents,
            spent: h.xp,
        }
    }
}

/// A player's skills: its race's starting skills (trained, at their granted levels), each as its
/// play has changed it, and the skills it has trained since.
#[must_use]
pub fn held(starting: &[(u32, u32)], kept: &[SkillState]) -> Vec<Held> {
    let mut out: Vec<Held> = starting
        .iter()
        .map(|(skill, granted)| Held {
            skill: *skill,
            granted: *granted,
            xp: 0,
            mask: mask::TRAINED,
            cost: 0,
            children: 0,
            dependents: 0,
        })
        .collect();
    for k in kept {
        match out.iter_mut().find(|h| h.skill == k.skill) {
            Some(h) => *h = Held::from(*k),
            None => out.push(Held::from(*k)),
        }
    }
    out
}

impl SkillDef {
    /// The most a player's rating in this skill may be: its cap, and for an active skill of a player
    /// who is no hero, at most 50.
    #[must_use]
    pub fn cap_for(&self, hero: bool) -> u32 {
        if self.active && !hero {
            self.cap.min(50)
        } else {
            self.cap
        }
    }
}

impl SkillTable {
    /// The skills a player at no vigor still rates in: those that do not say otherwise. What it
    /// rates nothing in adds nothing to the skills it is a parent of.
    #[must_use]
    pub fn at_no_vigor(&self, mut skills: Vec<Held>) -> Vec<Held> {
        skills.retain(|h| {
            self.skills
                .get(&h.skill)
                .is_none_or(|d| d.flags & flag::NOTHING_AT_NO_VIGOR == 0)
        });
        skills
    }

    /// A held skill's rating (see the module's rules), for a hero or a player who is none.
    #[must_use]
    pub fn rating(&self, skills: &[Held], skill: u32, hero: bool) -> u32 {
        self.rating_at(skills, skill, hero, 0, &|_, raw| raw)
    }

    /// A held skill's rating with what its holder's effects make of each skill's own (`changed`,
    /// given a skill and its rating, [`crate::effects::skill_rating`]): its parents' count as
    /// changed, and the skill's cap still holds (2017: one character's skill at one experience,
    /// rated 46 under an item's 6.82 and 40 without, 21 and 15 uses).
    #[must_use]
    pub fn rating_with(
        &self,
        skills: &[Held],
        skill: u32,
        hero: bool,
        changed: &dyn Fn(u32, u32) -> u32,
    ) -> u32 {
        self.rating_at(skills, skill, hero, 0, changed)
    }

    fn rating_at(
        &self,
        skills: &[Held],
        skill: u32,
        hero: bool,
        depth: u32,
        changed: &dyn Fn(u32, u32) -> u32,
    ) -> u32 {
        let Some(h) = skills.iter().find(|h| h.skill == skill) else {
            return 0;
        };
        let Some(d) = self.skills.get(&skill) else {
            return changed(skill, h.granted);
        };
        let trained = |p: u32| {
            skills
                .iter()
                .any(|h| h.skill == p && h.mask & mask::TRAINED != 0)
        };
        let parents: u32 = if depth < 8 {
            d.parents
                .iter()
                .filter(|(p, _)| trained(*p))
                .map(|(p, _)| self.rating_at(skills, *p, hero, depth + 1, changed).min(50))
                .sum()
        } else {
            0
        };
        let level = self
            .tables
            .get(&d.table)
            .map_or(0, |t| table_level(t, h.xp));
        let bonus = parents / 10;
        let cap = d.cap_for(hero);
        changed(skill, (h.granted + bonus + level).min(cap)).min(cap)
    }

    /// Why a player may not train a skill, if it may not: a hero skill only by a hero, paid in
    /// hero skill credits (`credits.hero`, none for a player who is no hero); any other in skill
    /// credits.
    #[must_use]
    pub fn train_refusal(
        &self,
        skills: &[Held],
        skill: u32,
        level: i32,
        race: u32,
        credits: Credits,
    ) -> Option<u32> {
        let trained = |s: u32| {
            skills
                .iter()
                .any(|h| h.skill == s && h.mask & mask::TRAINED != 0)
        };
        if trained(skill) {
            return Some(refusal::TRAINED);
        }
        let Some(d) = self.skills.get(&skill) else {
            return Some(refusal::NOT_BY_PLAYER);
        };
        if d.flags & flag::NOT_BY_PLAYER != 0 {
            return Some(refusal::NOT_BY_PLAYER);
        }
        if d.min_level > 1 && i64::from(level) < i64::from(d.min_level) {
            return Some(refusal::LEVEL);
        }
        if d.species != 0 && d.species & race != race {
            return Some(refusal::RACE);
        }
        let hero_skill = d.flags & flag::HERO != 0;
        if hero_skill && credits.hero.is_none() {
            return Some(refusal::HERO);
        }
        if d.parents.iter().any(|(p, _)| !trained(*p)) {
            return Some(refusal::PARENT);
        }
        if d.prereqs
            .iter()
            .any(|(p, at)| !trained(*p) || self.rating(skills, *p, credits.hero.is_some()) < *at)
        {
            return Some(refusal::PREREQUISITE);
        }
        if d.barring.iter().any(|b| trained(*b)) {
            return Some(refusal::BARRED);
        }
        let short = if hero_skill {
            credits.hero.unwrap_or(0) < d.hero_cost
        } else {
            credits.skill < d.cost
        };
        if short {
            return Some(refusal::CREDITS);
        }
        None
    }

    /// Why a player may not untrain a skill, if it may not, by the library's rule, first failure
    /// first. A skill its holder's others stand on stays until they go: otherwise its credits come
    /// back and what it opened stays.
    #[must_use]
    pub fn untrain_refusal(&self, skills: &[Held], skill: u32, under_way: bool) -> Option<u32> {
        if under_way {
            return Some(refusal::ALREADY_UNTRAINING);
        }
        let Some(h) = skills
            .iter()
            .find(|h| h.skill == skill && h.mask & mask::TRAINED != 0)
        else {
            return Some(refusal::UNTRAINED);
        };
        if self
            .skills
            .get(&skill)
            .is_none_or(|d| d.flags & flag::MAY_UNTRAIN == 0)
        {
            return Some(refusal::NOT_UNTRAINABLE);
        }
        if h.granted != 0 || h.mask & mask::PLAYERS_TO_UNTRAIN == 0 {
            return Some(refusal::NOT_PLAYERS_TO_UNTRAIN);
        }
        if h.children != 0 {
            return Some(refusal::HAS_CHILDREN);
        }
        if h.dependents != 0 {
            return Some(refusal::HAS_DEPENDENTS);
        }
        None
    }

    /// The cost of raising a skill, or why a player may not.
    ///
    /// # Errors
    /// The refusal's code.
    pub fn raise(
        &self,
        skills: &[Held],
        skill: u32,
        available: u64,
        hero: bool,
    ) -> Result<u64, u32> {
        let d = self.skills.get(&skill);
        if d.is_some_and(|d| d.flags & flag::CANNOT_RAISE != 0) {
            return Err(refusal::CANNOT_RAISE);
        }
        let Some(h) = skills
            .iter()
            .find(|h| h.skill == skill && h.mask & mask::TRAINED != 0)
        else {
            return Err(refusal::UNTRAINED);
        };
        if h.mask & mask::CANNOT_RAISE != 0 {
            return Err(refusal::CANNOT_RAISE);
        }
        let Some(d) = d else {
            return Err(refusal::CANNOT_RAISE);
        };
        if self.rating(skills, skill, hero) >= d.cap_for(hero) {
            return Err(refusal::CAP);
        }
        let cost = self.tables.get(&d.table).map_or(0, |t| raise_cost(t, h.xp));
        if cost == 0 {
            return Err(refusal::CAP);
        }
        if available < cost {
            return Err(refusal::EXPERIENCE);
        }
        Ok(cost)
    }
}

/// A repository's perk and category tables: each kind of perk to the skill that gives it, each
/// attribute's category to the skill that rates it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepositoryTables {
    pub perks: Vec<(u32, u32)>,
    pub categories: Vec<(u32, u32)>,
}

impl RepositoryTables {
    /// The tables of a character holding these skills, as the client builds them from them: of a
    /// kind's perks the one with the highest priority, the first found on a tie (2017: 429 of 429
    /// session starts' perk tables); of a category's skills the first (no 2017 character held two).
    #[must_use]
    pub fn of(table: &SkillTable, skills: &[Held]) -> Self {
        let mut perks: Vec<(u32, u32, i32)> = Vec::new();
        let mut categories: Vec<(u32, u32)> = Vec::new();
        for h in skills {
            let Some(d) = table.skills.get(&h.skill) else {
                continue;
            };
            if let Some(perk) = d.perk {
                match perks.iter_mut().find(|p| p.0 == perk.kind) {
                    Some(p) if perk.priority > p.2 => {
                        (p.1, p.2) = (h.skill, perk.priority);
                    }
                    Some(_) => {}
                    None => perks.push((perk.kind, h.skill, perk.priority)),
                }
            } else if d.category != 0 && !categories.iter().any(|c| c.0 == d.category) {
                categories.push((d.category, h.skill));
            }
        }
        Self {
            perks: perks.into_iter().map(|(k, s, _)| (k, s)).collect(),
            categories,
        }
    }
}

/// A word-to-word table of a repository.
pub fn word_table(entries: &[(u32, u32)]) -> NativeObject {
    let items: Vec<(Item, Item)> = entries
        .iter()
        .map(|(k, v)| (Item::Word(*k), Item::Word(*v)))
        .collect();
    hash(Elem::Word, Elem::Word, TABLE_SIZE, &items)
}

/// What a kill pays a player whose perk raises it: floored; none held, the same.
#[must_use]
pub fn with_fast_learner<S: Store>(s: &Server<S>, world: ConnId, xp: u64) -> u64 {
    let Some(p) = s.players.get(&world) else {
        return xp;
    };
    match player_perk(s, p, perk_kind::FAST_LEARNER) {
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        Some(v) => (xp as f64 * v).floor() as u64,
        None => xp,
    }
}

/// A player's repository update: its credits and tables, and the untraining under way (the client
/// takes each repository whole, so one that named none would show the untraining over); its skills
/// left out (the client keeps the ones it has).
#[must_use]
pub fn repository_of<S: Store>(s: &Server<S>, p: &crate::world::Player) -> ServerMessage {
    repository_of_untraining(s, p, p.untraining.map(|u| (u.skill, u.xp)))
}

/// The hero skill credits a player has had: those it holds and those its trained hero skills
/// cost.
#[must_use]
pub fn hero_credits_had<S: Store>(s: &Server<S>, p: &crate::world::Player) -> u32 {
    let spent: u32 = p
        .play
        .skills
        .iter()
        .filter(|h| h.mask & mask::TRAINED != 0)
        .filter(|h| {
            s.skill_table
                .skills
                .get(&h.skill)
                .is_some_and(|d| d.flags & flag::HERO != 0)
        })
        .map(|h| h.cost)
        .sum();
    p.play.hero_credits.saturating_add(spent)
}

/// A player's repository update with the skill being untrained and the experience to earn.
#[must_use]
pub fn repository_of_untraining<S: Store>(
    s: &Server<S>,
    p: &crate::world::Player,
    untraining: Option<(u32, u64)>,
) -> ServerMessage {
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let tables = RepositoryTables::of(&s.skill_table, &held(&starting, &p.play.skills));
    repository_untraining(p.play.credits, p.play.hero_credits, &tables, untraining)
}

/// The repository with its credits and hero skill credits, its tables and the skill being untrained
/// with the experience to earn.
#[must_use]
pub fn repository_untraining(
    credits: u32,
    hero_credits: u32,
    tables: &RepositoryTables,
    untraining: Option<(u32, u64)>,
) -> ServerMessage {
    let (skill, xp) = untraining.unwrap_or((0, 0));
    let mut b = Builder::new();
    let repo = b.reserve(package::SKILL_REPOSITORY.0);
    let perks = b.native(native::WORD_WORD_HASH, word_table(&tables.perks));
    let categories = b.native(native::WORD_WORD_HASH, word_table(&tables.categories));
    b.fill(
        repo,
        &[
            Slot::Int(credits),
            Slot::Long(xp),
            Slot::Int(hero_credits),
            Slot::Ref(Some(perks)),
            Slot::Int(skill),
            Slot::Ref(Some(categories)),
            Slot::Ref(None),
        ],
    );
    session::call(function::UPDATE_REPOSITORY, &[Arg::Object(b.graph())])
        .expect("a repository packs")
}

/// A skill's information as the client keeps it (its cached rating and when it was cached, as a
/// raise answers; none otherwise).
#[must_use]
pub fn info_slots(h: &Held, cached: Option<(u32, f64)>) -> Vec<Slot> {
    let (level, at) = cached.unwrap_or((0, 0.0));
    vec![
        Slot::Time(-1.0),
        Slot::Int(level),
        Slot::Double(at),
        Slot::Long(h.xp),
        Slot::Int(h.mask),
        Slot::Time(-1.0),
        Slot::Int(h.children),
        Slot::Int(h.dependents),
        Slot::Int(h.cost),
        Slot::Int(h.granted),
        Slot::Int(h.skill),
    ]
}

/// One skill's information after a use: when it was last used (game time), its rating cached
/// with when the use began.
#[must_use]
pub fn used_update(h: &Held, rating: u32, began: f64, used: f64) -> ServerMessage {
    let mut slots = info_slots(h, Some((rating, began)));
    slots[0] = Slot::Time(used);
    let mut b = Builder::new();
    b.object(package::SKILL.0, &slots);
    session::call(function::UPDATE_INFO, &[Arg::Object(b.graph())]).expect("a skill packs")
}

/// One skill's information.
#[must_use]
pub fn info_update(h: &Held, cached: Option<(u32, f64)>) -> ServerMessage {
    let mut b = Builder::new();
    b.object(package::SKILL.0, &info_slots(h, cached));
    session::call(function::UPDATE_INFO, &[Arg::Object(b.graph())]).expect("a skill packs")
}

fn skill_name(t: &SkillTable, skill: u32) -> TextInfo {
    progress::text(t.skills.get(&skill).map_or((0, 0), |d| d.name))
}

fn refuse(net: &mut ServerNet, world: ConnId, t: &SkillTable, skill: u32, code: u32) {
    let msg = text_with(
        (refusal_text(code), TEXTS),
        vec![nested(VAR_SKILL, skill_name(t, skill))],
    );
    progress::private(net, world, &crate::chat::show_text(1, msg));
}

/// The skill a request names.
fn skill_of(v: &[Value]) -> Option<u32> {
    v.iter().find_map(|x| match x {
        Value::Int(i) => Some(*i),
        _ => None,
    })
}

/// Keep a player's skills where they differ from its race's start.
fn keep(p: &mut crate::world::Player, starting: &[(u32, u32)], skills: &[Held]) {
    p.play.skills = kept(starting, skills);
}

/// The skills a character keeps: those it holds beyond its race's starting skills, or changed
/// since.
#[must_use]
pub fn kept(starting: &[(u32, u32)], skills: &[Held]) -> Vec<SkillState> {
    skills
        .iter()
        .filter(|h| {
            starting
                .iter()
                .find(|(s, _)| *s == h.skill)
                .is_none_or(|(_, g)| {
                    *g != h.granted
                        || h.xp != 0
                        || h.mask != mask::TRAINED
                        || h.children != 0
                        || h.dependents != 0
                })
        })
        .map(|h| SkillState::from(*h))
        .collect()
}

/// A skill trained: the new skill, the parents and prerequisites it changed, and what it cost in
/// skill credits and in hero skill credits.
pub type Trained = (Held, Vec<Held>, (u32, u32));

/// What a player may spend on training: its skill credits, and a hero's hero skill credits (none
/// for a player who is no hero). As a cost: what a training spends of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Credits {
    pub skill: u32,
    pub hero: Option<u32>,
}

impl Credits {
    /// A player's: its skill credits, and its hero skill credits when it is a hero.
    #[must_use]
    pub fn of(p: &crate::world::Player) -> Self {
        Self {
            skill: p.play.credits,
            hero: crate::focus::is_hero(&p.qualities).then_some(p.play.hero_credits),
        }
    }
}

/// Train a skill into the skills a player holds, by the rules a player's training follows: its
/// trained parents count one more child, its prerequisites one more dependent, and the new skill
/// is pushed, its cost when learned its cost in the credits it is paid in (a hero skill's in hero
/// skill credits; 2017: 7 of 7 hero skills trained). Returns the new skill, the parents and
/// prerequisites it changed, and what it costs of each kind of credit; or the refusal's code,
/// nothing changed.
///
/// # Errors
/// Why the player may not train it ([`refusal`]).
pub fn trained(
    table: &SkillTable,
    skills: &mut Vec<Held>,
    skill: u32,
    level: i32,
    race: u32,
    credits: Credits,
) -> Result<Trained, u32> {
    if let Some(code) = table.train_refusal(skills, skill, level, race, credits) {
        return Err(code);
    }
    let Some(d) = table.skills.get(&skill) else {
        return Err(refusal::NOT_BY_PLAYER);
    };
    let hero_skill = d.flags & flag::HERO != 0;
    let mut changed = Vec::new();
    for (parent, _) in &d.parents {
        if let Some(h) = skills.iter_mut().find(|h| h.skill == *parent) {
            h.children += 1;
            changed.push(*h);
        }
    }
    for (pre, _) in &d.prereqs {
        if let Some(h) = skills.iter_mut().find(|h| h.skill == *pre) {
            h.dependents += 1;
            changed.push(*h);
        }
    }
    let new = Held {
        skill,
        granted: 0,
        xp: 0,
        mask: mask::TRAINED
            | if d.flags & flag::MAY_UNTRAIN == 0 {
                0
            } else {
                mask::PLAYERS_TO_UNTRAIN
            },
        cost: if hero_skill { d.hero_cost } else { d.cost },
        children: 0,
        dependents: 0,
    };
    skills.push(new);
    Ok((
        new,
        changed,
        if hero_skill {
            (0, d.hero_cost)
        } else {
            (d.cost, 0)
        },
    ))
}

/// Grant a skill as an effect that trains it does: nothing when it is held already; else it is
/// pushed trained, costing nothing and the player's to keep, its trained parents counting one more
/// child and its prerequisites one more dependent. Returns the new skill and the skills it changed.
pub fn bestowed(
    table: &SkillTable,
    skills: &mut Vec<Held>,
    skill: u32,
) -> Option<(Held, Vec<Held>)> {
    if skills.iter().any(|h| h.skill == skill) {
        return None;
    }
    let d = table.skills.get(&skill)?;
    let mut changed = Vec::new();
    for (parent, _) in &d.parents {
        if let Some(h) = skills.iter_mut().find(|h| h.skill == *parent) {
            h.children += 1;
            changed.push(*h);
        }
    }
    for (pre, _) in &d.prereqs {
        if let Some(h) = skills.iter_mut().find(|h| h.skill == *pre) {
            h.dependents += 1;
            changed.push(*h);
        }
    }
    let new = Held {
        skill,
        granted: 0,
        xp: 0,
        mask: mask::TRAINED,
        cost: 0,
        children: 0,
        dependents: 0,
    };
    skills.push(new);
    Some((new, changed))
}

/// Train a player a skill for good, as an effect's grant does (2017: five grants of a city's
/// recall): trained at level 1 by the grant, which can't be raised and costs nothing, its trained
/// parents counting one more child and its prerequisites one more dependent; the player told its
/// repository, the skills it changed and the skill. False, and nothing told, for a skill the player
/// holds already or the install does not have.
pub fn trained_for_good<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    skill: u32,
) -> bool {
    let Some(p) = s.players.get(&world) else {
        return false;
    };
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let mut held = held(&starting, &p.play.skills);
    let Some((mut new, changed)) = bestowed(&s.skill_table, &mut held, skill) else {
        return false;
    };
    new.granted = 1;
    new.mask = mask::TRAINED | mask::CANNOT_RAISE;
    if let Some(h) = held.iter_mut().find(|h| h.skill == skill) {
        *h = new;
    }
    let Some(p) = s.players.get_mut(&world) else {
        return false;
    };
    p.play.skills = kept(&starting, &held);
    let Some(p) = s.players.get(&world) else {
        return false;
    };
    progress::private(net, world, &repository_of(s, p));
    for h in changed.iter().chain(std::iter::once(&new)) {
        progress::private(net, world, &info_update(h, None));
    }
    crate::inventory::bags_follow_skills(s, net, world);
    crate::world::keep_player(s, world);
    true
}

/// A player asks to train a skill.
pub fn train<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, v: &[Value]) {
    let Some(skill) = skill_of(v) else {
        s.unhandled.note("a training that does not read");
        return;
    };
    let Some(p) = s.players.get(&world) else {
        return;
    };
    // Nothing is trained on a skill on its way out.
    let on_its_way_out = p.untraining.is_some_and(|u| {
        s.skill_table.skills.get(&skill).is_some_and(|d| {
            d.parents
                .iter()
                .chain(&d.prereqs)
                .any(|(other, _)| *other == u.skill)
        })
    });
    if on_its_way_out {
        refuse(
            net,
            world,
            &s.skill_table,
            skill,
            refusal::PARENT_BEING_UNTRAINED,
        );
        return;
    }
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let mut skills = held(&starting, &p.play.skills);
    let level = crate::examine::level_of(&p.qualities);
    let (new, changed, (cost, hero_cost)) = match trained(
        &s.skill_table,
        &mut skills,
        skill,
        level,
        p.race,
        Credits::of(p),
    ) {
        Ok(t) => t,
        Err(code) => {
            refuse(net, world, &s.skill_table, skill, code);
            return;
        }
    };
    let Some(d) = s.skill_table.skills.get(&skill).cloned() else {
        return;
    };
    for h in &changed {
        progress::private(net, world, &info_update(h, None));
    }
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    p.play.credits -= cost;
    p.play.hero_credits -= hero_cost;
    keep(p, &starting, &skills);
    if let Some(p) = s.players.get(&world) {
        progress::private(net, world, &repository_of(s, p));
    }
    progress::private(net, world, &info_update(&new, None));
    let said = text_with(
        (text::TRAINED_IT, TEXTS),
        vec![nested(VAR_SKILL, progress::text(d.name))],
    );
    progress::say(net, world, said);
    crate::inventory::bags_follow_skills(s, net, world);
    crate::world::keep_player(s, world);
}

/// A player asks to raise a skill.
pub fn raise<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    v: &[Value],
    clock: Clock,
) {
    let Some(skill) = skill_of(v) else {
        s.unhandled.note("a raise that does not read");
        return;
    };
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let mut skills = held(&starting, &p.play.skills);
    let available = quals::long(&p.qualities, progress::q::AVAILABLE_XP).unwrap_or(0);
    let hero = crate::focus::is_hero(&p.qualities);
    // A skill on its way out takes no more: only what it held when that began comes back.
    if p.untraining.is_some_and(|u| u.skill == skill) {
        refuse(net, world, &s.skill_table, skill, refusal::BEING_UNTRAINED);
        return;
    }
    let cost = match s.skill_table.raise(&skills, skill, available, hero) {
        Ok(c) => c,
        Err(code) => {
            refuse(net, world, &s.skill_table, skill, code);
            return;
        }
    };
    let before = s.skill_table.rating(&skills, skill, hero);
    let Some(h) = skills.iter_mut().find(|h| h.skill == skill) else {
        return;
    };
    h.xp += cost;
    let h = *h;
    let after = s.skill_table.rating(&skills, skill, hero);
    let time = net.game_time(clock.local);
    let name = skill_name(&s.skill_table, skill);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let left = available - cost;
    quals::set_long(&mut p.qualities, progress::q::AVAILABLE_XP, left);
    keep(p, &starting, &skills);
    progress::private(net, world, &info_update(&h, Some((before, time))));
    progress::send_long(net, world, progress::q::AVAILABLE_XP, left);
    let said = text_with(
        (text::RAISED_IT, TEXTS),
        vec![nested(VAR_SKILL, name), word(VAR_RATING, 2, after)],
    );
    progress::say(net, world, said);
    crate::world::keep_player(s, world);
}

/// What holds an untraining up by when it's asked: the skill is on its timer; it's a perk, within a
/// week of the last perk untrained; it's the bags' perk, with the last bag full.
fn untrain_refusal_now<S: Store>(
    s: &Server<S>,
    world: ConnId,
    skill: u32,
    now: f64,
) -> Option<u32> {
    let d = s.skill_table.skills.get(&skill)?;
    let p = s.players.get(&world)?;
    if let Some(perk) = d.perk {
        let last = quals::read(&p.qualities)
            .timestamps
            .get(untraining::LAST_PERK_UNTRAIN)
            .copied();
        if last.is_some_and(|t| t + untraining::PERK_WAIT > now) {
            return Some(refusal::PERK_TOO_SOON);
        }
        if perk.kind == untraining::BAGS_PERK && last_bag_full(p, &crate::inventory::rooms_of(s, p))
        {
            return Some(refusal::LAST_BAG_FULL);
        }
    }
    let on_timer = d
        .usage
        .as_ref()
        .is_some_and(|u| crate::skill_use::time_left(s, world, skill, u, now) > 0.0);
    on_timer.then_some(refusal::ON_ITS_TIMER)
}

/// Is every place of the player's last bag (the one the bags' perk grows) taken?
fn last_bag_full(p: &crate::world::Player, rooms: &crate::inventory::Rooms) -> bool {
    last_bag_held(p) >= rooms[rooms.len() - 1] as usize
}

/// The bags' perks a reset leaves of those it takes: as untraining them one at a time, the highest
/// first, while the last bag has a free place; those left when it has none stay.
fn bags_perks_a_reset_keeps(
    table: &SkillTable,
    skills: &[Held],
    taken: &impl Fn(u32) -> bool,
    in_last_bag: usize,
) -> Vec<u32> {
    let bags_perk = |h: &Held| {
        table
            .skills
            .get(&h.skill)
            .and_then(|d| d.perk)
            .filter(|x| x.kind == untraining::BAGS_PERK && taken(h.skill))
    };
    let mut left = skills.to_vec();
    loop {
        let mut top: Option<(u32, i32)> = None;
        for h in &left {
            if let Some(x) = bags_perk(h) {
                if top.is_none_or(|(_, p)| x.priority > p) {
                    top = Some((h.skill, x.priority));
                }
            }
        }
        let Some((skill, _)) = top else {
            break;
        };
        let rooms = crate::inventory::rooms(bag_places(table, &left));
        if in_last_bag >= rooms[rooms.len() - 1] as usize {
            break;
        }
        left.retain(|h| h.skill != skill);
    }
    left.iter()
        .filter(|h| bags_perk(h).is_some())
        .map(|h| h.skill)
        .collect()
}

/// How many items the player's last bag holds.
fn last_bag_held(p: &crate::world::Player) -> usize {
    let last_bag = crate::inventory::SEGMENTS.len() - 1;
    p.play
        .items
        .iter()
        .filter(|h| h.location == 0 && crate::inventory::segment_of(h.slot) == last_bag)
        .count()
}

/// A player asks to untrain a skill it trained. With no experience put into it, it is untrained at
/// once: told so with the credits it regains, its parent's trained children one fewer, the time
/// kept, the skill forgotten, the credits back. With experience in it, the untraining waits until
/// the player has earned that much again: the repository names the skill and the experience, and
/// the player is told.
pub fn untrain<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    v: &[Value],
    clock: Clock,
) {
    let Some(skill) = skill_of(v) else {
        s.unhandled.note("an untraining that does not read");
        return;
    };
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let skills = held(&starting, &p.play.skills);
    // The client asks only when its own copy of this rule lets it, so a refusal isn't answered.
    let now = net.game_time(clock.local);
    if s.skill_table
        .untrain_refusal(&skills, skill, p.untraining.is_some())
        .or_else(|| untrain_refusal_now(s, world, skill, now))
        .is_some()
    {
        return;
    }
    let Some(h) = skills.iter().find(|h| h.skill == skill).copied() else {
        return;
    };
    if h.xp == 0 {
        untrained(s, net, world, skill, 0, now);
        return;
    }
    let total = quals::long(&p.qualities, progress::q::TOTAL_XP).unwrap_or(0);
    let name = skill_name(&s.skill_table, skill);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    p.untraining = Some(Untraining {
        skill,
        xp: h.xp,
        total_at_start: total,
    });
    if let Some(p) = s.players.get(&world) {
        progress::private(
            net,
            world,
            &repository_of_untraining(s, p, Some((skill, h.xp))),
        );
    }
    let said = text_with(
        (untraining::UNDER_WAY, TEXTS),
        vec![
            progress::long(untraining::VAR_XP, 12, h.xp),
            nested(VAR_SKILL, name),
        ],
    );
    progress::private(
        net,
        world,
        &crate::chat::show_text(untraining::SHOWN_AS, said),
    );
}

/// The skill is untrained: told so (with the experience it gives back), its parents' trained
/// children one fewer, the time kept, the skill forgotten, its credits back.
fn untrained<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    skill: u32,
    xp_back: u64,
    now: f64,
) {
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let mut skills = held(&starting, &p.play.skills);
    let Some(h) = skills.iter().find(|h| h.skill == skill).copied() else {
        return;
    };
    let def = s.skill_table.skills.get(&skill).cloned();
    let said = text_with(
        (untraining::UNTRAINED, TEXTS),
        vec![
            nested(VAR_SKILL, skill_name(&s.skill_table, skill)),
            word(untraining::VAR_CREDITS, 6, h.cost),
            progress::long(untraining::VAR_XP, 12, xp_back),
        ],
    );
    progress::private(
        net,
        world,
        &crate::chat::show_text(untraining::SHOWN_AS, said),
    );
    let mut changed = Vec::new();
    for (parent, _) in def.iter().flat_map(|d| d.parents.iter()) {
        if let Some(x) = skills.iter_mut().find(|x| x.skill == *parent) {
            x.children = x.children.saturating_sub(1);
            changed.push(*x);
        }
    }
    for (pre, _) in def.iter().flat_map(|d| d.prereqs.iter()) {
        if let Some(x) = skills.iter_mut().find(|x| x.skill == *pre) {
            x.dependents = x.dependents.saturating_sub(1);
            changed.push(*x);
        }
    }
    skills.retain(|x| x.skill != skill);
    for x in &changed {
        progress::private(net, world, &info_update(x, None));
    }
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let kinds = [
        Some(untraining::LAST_UNTRAIN),
        def.as_ref()
            .and_then(|d| d.perk)
            .map(|_| untraining::LAST_PERK_UNTRAIN),
    ];
    for quality in kinds.into_iter().flatten() {
        quals::set_timestamp(&mut p.qualities, quality, now);
        progress::private(
            net,
            world,
            &ServerMessage::UpdateTimestamp(auberean_protocol::quality::PrivateQuality {
                quality,
                value: now,
            }),
        );
    }
    let gone = session::call(function::REMOVE_INFO, &[Arg::Int(skill)]).expect("a skill packs");
    progress::private(net, world, &gone);
    // A hero skill's cost goes back to the hero skill credits it was paid in.
    if def.as_ref().is_some_and(|d| d.flags & flag::HERO != 0) {
        p.play.hero_credits += h.cost;
    } else {
        p.play.credits += h.cost;
    }
    p.untraining = None;
    keep(p, &starting, &skills);
    if let Some(p) = s.players.get(&world) {
        progress::private(net, world, &repository_of(s, p));
    }
    crate::effects::vitals_within_their_greatest(s, net, world);
    crate::inventory::bags_follow_skills(s, net, world);
    crate::world::keep_player(s, world);
}

/// A player has earned experience: an untraining under way is finished once the player has earned
/// its experience since it began, the skill's experience given back to spend.
pub fn earned<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, total: u64) {
    let Some(u) = s.players.get(&world).and_then(|p| p.untraining) else {
        return;
    };
    if total.saturating_sub(u.total_at_start) < u.xp {
        return;
    }
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let available = quals::long(&p.qualities, progress::q::AVAILABLE_XP).unwrap_or(0) + u.xp;
    quals::set_long(&mut p.qualities, progress::q::AVAILABLE_XP, available);
    let now = s.game_now;
    untrained(s, net, world, u.skill, u.xp, now);
}

/// An effect finishes a player's untraining under way at once, as earning its experience again
/// would: the skill untrained, its credits back and its experience given back to spend, the player
/// told. Whether there was one to finish.
pub fn untrained_at_once<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) -> bool {
    let Some(p) = s.players.get_mut(&world) else {
        return false;
    };
    let Some(u) = p.untraining else {
        return false;
    };
    let available = quals::long(&p.qualities, progress::q::AVAILABLE_XP).unwrap_or(0) + u.xp;
    quals::set_long(&mut p.qualities, progress::q::AVAILABLE_XP, available);
    progress::send_long(net, world, progress::q::AVAILABLE_XP, available);
    let now = s.game_now;
    untrained(s, net, world, u.skill, u.xp, now);
    true
}

/// May a step run for a player, by an untraining it waits on: none, or one under way.
#[must_use]
pub fn untraining_allows_step<S: Store>(
    s: &Server<S>,
    world: ConnId,
    step: &yalain_content::quests::Step,
) -> bool {
    let gates = &s.content.untraining_gates;
    gates.is_empty() || !gates.of_step(step) || under_way(s, world)
}

/// May a give take its item from a player, by an untraining it waits on.
#[must_use]
pub fn untraining_allows_give<S: Store>(
    s: &Server<S>,
    world: ConnId,
    give: &yalain_content::quests::Give,
) -> bool {
    let gates = &s.content.untraining_gates;
    gates.is_empty() || !gates.of_give(give) || under_way(s, world)
}

/// Has a player an untraining under way?
fn under_way<S: Store>(s: &Server<S>, world: ConnId) -> bool {
    s.players
        .get(&world)
        .is_some_and(|p| p.untraining.is_some())
}

/// The qualities of a kind of reset: the resets held, and when one was last used.
const fn reset_qualities(kind: Reset) -> (u32, u32) {
    match kind {
        Reset::Skills => (reset::SKILLS_HELD, reset::SKILLS_LAST),
        Reset::HeroSkills => (reset::HERO_SKILLS_HELD, reset::HERO_SKILLS_LAST),
    }
}

/// An effect grants a player one complete reset of a kind of its skills: one more held, and the
/// player told that it may reset and by which command.
pub fn grant_reset<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, kind: Reset) {
    let (held_q, _) = reset_qualities(kind);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let held = quals::int(&p.qualities, held_q).unwrap_or(0).max(0) + 1;
    quals::set_int(&mut p.qualities, held_q, held);
    progress::send_int(net, world, held_q, held);
    let said = match kind {
        Reset::Skills => reset::SKILLS_GRANTED,
        Reset::HeroSkills => reset::HERO_SKILLS_GRANTED,
    };
    progress::private(
        net,
        world,
        &crate::chat::show_text(reset::SHOWN_AS, progress::text(said)),
    );
    crate::world::keep_player(s, world);
}

/// A player asks to sell back all its skills, hero skills or craft skills at once. Within the hour
/// after it last used a reset of that kind it may; otherwise it uses one it holds, which starts the
/// hour; holding none, it is refused in the install's words and nothing is untrained. A reset of
/// craft skills is never granted here, so that is always refused.
pub fn sell_back_all<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    asked: u32,
    clock: Clock,
) {
    let (kind, refused) = match asked {
        function::SELL_BACK_ALL => (Some(Reset::Skills), no_reset::SKILLS),
        function::SELL_BACK_ALL_HERO => (Some(Reset::HeroSkills), no_reset::HERO_SKILLS),
        _ => (None, no_reset::CRAFT_SKILLS),
    };
    let now = net.game_time(clock.local);
    let may = kind.is_some_and(|kind| use_reset(s, net, world, kind, now));
    match kind {
        Some(kind) if may => reset_all(s, net, world, kind),
        _ => progress::private(
            net,
            world,
            &crate::chat::show_text(untraining::SHOWN_AS, progress::text(refused)),
        ),
    }
}

/// May the player reset this kind now: within the hour after it last used a reset of it, or by
/// using one it holds (one fewer held, and the hour starts now)?
fn use_reset<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    kind: Reset,
    now: f64,
) -> bool {
    let (held_q, last_q) = reset_qualities(kind);
    let Some(p) = s.players.get_mut(&world) else {
        return false;
    };
    let last = quals::timestamp(&p.qualities, last_q);
    if last.is_some_and(|t| now < t + reset::AGAIN_FOR) {
        return true;
    }
    let held = quals::int(&p.qualities, held_q).unwrap_or(0);
    if held <= 0 {
        return false;
    }
    quals::set_int(&mut p.qualities, held_q, held - 1);
    progress::send_int(net, world, held_q, held - 1);
    reset_started(p, net, world, last_q, now);
    true
}

/// The hour of resets again starts now.
fn reset_started(
    p: &mut crate::world::Player,
    net: &mut ServerNet,
    world: ConnId,
    last_q: u32,
    now: f64,
) {
    quals::set_timestamp(&mut p.qualities, last_q, now);
    progress::private(
        net,
        world,
        &ServerMessage::UpdateTimestamp(auberean_protocol::quality::PrivateQuality {
            quality: last_q,
            value: now,
        }),
    );
}

/// An admin resets a player's skills, granted or not: as a reset it uses, with the hour of resets
/// again starting now.
pub fn force_reset<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, now: f64) {
    let (_, last_q) = reset_qualities(Reset::Skills);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    reset_started(p, net, world, last_q, now);
    reset_all(s, net, world, Reset::Skills);
}

/// A complete reset of a kind of a player's skills (those bought with skill credits, or its hero
/// skills): each it trained itself is untrained, its cost back in the credits it was paid in; every
/// one of the kind gives back the experience put into it, at once, to spend again, and those it
/// keeps (its race's starting skills, skills an effect gave) are back at the level they were
/// given at. An untraining under way of one of them ends with it. A perk that gives the last bag
/// stays while that bag is full, as untraining it alone would, and so does whatever a skill that
/// stays stands on (a hero skill's parent, say), as it was. The player is told, and its client is
/// given each skill as it now stands.
fn reset_all<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, kind: Reset) {
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let mut skills = held(&starting, &p.play.skills);
    let table = &s.skill_table;
    let hero = kind == Reset::HeroSkills;
    let of_kind = |skill: u32| {
        table
            .skills
            .get(&skill)
            .is_some_and(|d| (d.flags & flag::HERO != 0) == hero)
    };
    // What the reset leaves as it is: skills of the other kind, the bags' perks whose places the
    // last bag still holds items in, and whatever a skill it leaves stands on (a parent or a
    // prerequisite), as untraining would.
    let bags_kept = bags_perks_a_reset_keeps(table, &skills, &of_kind, last_bag_held(p));
    let mut untouched: Vec<u32> = skills
        .iter()
        .map(|h| h.skill)
        .filter(|&k| !of_kind(k) || bags_kept.contains(&k))
        .collect();
    let mut grew = true;
    while grew {
        grew = false;
        for h in &skills {
            if untouched.contains(&h.skill) {
                continue;
            }
            let stood_on = untouched.iter().any(|u| {
                table.skills.get(u).is_some_and(|d| {
                    d.parents
                        .iter()
                        .chain(&d.prereqs)
                        .any(|(x, _)| *x == h.skill)
                })
            });
            if stood_on {
                untouched.push(h.skill);
                grew = true;
            }
        }
    }
    let mut gone = Vec::new();
    let mut lowered = Vec::new();
    let (mut credits, mut xp) = (0u32, 0u64);
    for h in &mut skills {
        if untouched.contains(&h.skill) {
            continue;
        }
        xp += h.xp;
        if h.mask & mask::PLAYERS_TO_UNTRAIN != 0 {
            credits += h.cost;
            gone.push(h.skill);
        } else if h.xp != 0 {
            h.xp = 0;
            lowered.push(h.skill);
        }
    }
    let mut changed = lowered;
    for skill in &gone {
        let Some(d) = table.skills.get(skill) else {
            continue;
        };
        let stood_on = d
            .parents
            .iter()
            .map(|(x, _)| (*x, true))
            .chain(d.prereqs.iter().map(|(x, _)| (*x, false)));
        for (other, parent) in stood_on {
            if gone.contains(&other) {
                continue;
            }
            if let Some(x) = skills.iter_mut().find(|x| x.skill == other) {
                if parent {
                    x.children = x.children.saturating_sub(1);
                } else {
                    x.dependents = x.dependents.saturating_sub(1);
                }
                if !changed.contains(&other) {
                    changed.push(other);
                }
            }
        }
    }
    skills.retain(|x| !gone.contains(&x.skill));
    for skill in &gone {
        let call =
            session::call(function::REMOVE_INFO, &[Arg::Int(*skill)]).expect("a skill packs");
        progress::private(net, world, &call);
    }
    for skill in &changed {
        if let Some(x) = skills.iter().find(|x| x.skill == *skill) {
            progress::private(net, world, &info_update(x, None));
        }
    }
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    if p.untraining.is_some_and(|u| gone.contains(&u.skill)) {
        p.untraining = None;
    }
    if hero {
        p.play.hero_credits += credits;
    } else {
        p.play.credits += credits;
    }
    let available = quals::long(&p.qualities, progress::q::AVAILABLE_XP).unwrap_or(0) + xp;
    quals::set_long(&mut p.qualities, progress::q::AVAILABLE_XP, available);
    progress::send_long(net, world, progress::q::AVAILABLE_XP, available);
    keep(p, &starting, &skills);
    if let Some(p) = s.players.get(&world) {
        let untraining = p.untraining.map(|u| (u.skill, u.xp));
        progress::private(net, world, &repository_of_untraining(s, p, untraining));
    }
    let said = if hero {
        reset::HERO_SKILLS_DONE
    } else {
        reset::SKILLS_DONE
    };
    progress::private(
        net,
        world,
        &crate::chat::show_text(reset::SHOWN_AS, progress::text(said)),
    );
    crate::effects::vitals_within_their_greatest(s, net, world);
    crate::inventory::bags_follow_skills(s, net, world);
    crate::world::keep_player(s, world);
}

/// A player cancels its untraining under way: the repository names none, the skill is shown as it
/// stands, and the player is told.
pub fn cancel_untraining<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let Some(u) = p.untraining.take() else {
        return;
    };
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let skills = held(&starting, &p.play.skills);
    if let Some(p) = s.players.get(&world) {
        progress::private(net, world, &repository_of(s, p));
    }
    if let Some(h) = skills.iter().find(|h| h.skill == u.skill) {
        progress::private(net, world, &info_update(h, None));
    }
    let said = progress::text((untraining::CANCELLED, TEXTS));
    progress::private(
        net,
        world,
        &crate::chat::show_text(untraining::CANCELLED_SHOWN_AS, said),
    );
}
