//! Fighting: a player's basic attacks on creatures and creatures' attacks on players, each resolved
//! by [`crate::rules`] and told as a combat story to the clients that see the fight.
//!
//! **A player's attack run.** The client asks once to attack a target; the server answers that the
//! player is attacking, puts it in its weapon's combat mode, and swings for it until the target
//! dies, the client stops, or the target is gone. The swings are the player's basic attacks that
//! fit its weapon, drawn at random among those whose ranges hold the distance to the target.
//! With a weapon whose attacks walk the player (a sword's): each swing a movement order toward the
//! target (the client closes in), then the story: the attacker, its swing's behavior and time
//! scale, the skill, and the result on the target (a hit or a critical with the damage, or an
//! evade), the damage done as the strike lands. A skill with two blows has a result hook for each,
//! each blow's outcome drawn apart, its damage its hand's weapon's, landing at its own time. With
//! a bow or a stave the player stands: a moment before each swing it is stopped and turned to the
//! target (the run's first, turned to as it begins);
//! a bow shoots beyond a meter between the bodies and strikes within one, a stave strikes within ten
//! meters and throws beyond nine; a thrown attack's story names the weapon, and its target tells how
//! it came out as it arrives (after the throw's windup and its flight), a miss when it has gone out
//! of its thrower's sight by then ([`crate::ai::sees`]); a strike lands at its hit point. A skill that throws twice names each hand's weapon, each throw drawn apart with its own
//! damage and its own arrival. Out of range a bow's or a stave's run is told it is too far, and moving it cannot shoot,
//! each a second apart; its combat mode comes with its first swing. A run that walks and is out of
//! reach has its one order to walk and is told nothing, swinging as soon as it arrives. A creature
//! hurt to 80% or less shows it. A run that ends is answered with the player not attacking and at
//! peace.
//!
//! **Who swings.** A dead player, or one in portal space, is refused a run. One already under way
//! ends at a death and waits out a trip.
//!
//! **Another target.** While a run is under way the client may name the target it goes on to
//! (as its player picks another): the run's next swing aims at it, or the one after when the next
//! swing's turn to its target has been sent already; the server answers nothing. A run that has
//! ended is not begun again by it, and a selection alone moves no run. A swing aimed at the player
//! itself, at a monster's corpse, at one a player talks to, or within its fellowship (a fellow, its
//! own pet or a fellow's) is refused with the reason and the run ends.
//!
//! **On another player.** A run may target another player where who may harm whom allows it
//! ([`crate::kingdoms::may_harm`]): it begins, and each swing goes on, only while it does, else the
//! basic attacks fail with the reason and the run ends. Its stories are a run's on a creature, each
//! hit's hook also giving the health it takes as PK damage; as the strike lands the target loses that
//! health, and with none left dies at the attacker's hand.
//!
//! **A creature's attack.** In reach of its target, a creature strikes as often as its attacks
//! allow, with one of its melee skills; the player's health goes down by the damage, and shows it
//! at 80% or less; with none left the player dies ([`crate::death`]). Creatures' missiles and
//! specials are [`crate::missiles`].

use auberean_primitives::Vec3;
use auberean_protocol::physics::{Fx, ObjectEvent, Word};
use auberean_protocol::types::{
    BehaviorParams, MoveTarget, MovementParams, ObjectStamp, PhysicsStory, StoryHook,
};
use auberean_protocol::{queue, ServerMessage};
use auberean_script::args::Arg;
use yalain_net::{BlobKind, ConnId, ServerNet};
use yalain_store::Store;

use crate::calls::Value;
use crate::effects::On;
use crate::player::quality;
use crate::ratings::Rater;
use crate::rules::{self, Direction, Kind, Outcome};
use crate::world::Player;
use crate::{progress, quals, session, Clock, Server};

/// The combat functions.
pub mod function {
    /// The client's requests.
    pub const START_ATTACK: u32 = 0x8204_0008;
    pub const STOP_ATTACK: u32 = 0x8204_0010;
    pub const STOP_ATTACKING: u32 = 0x8204_0020;
    pub const SET_NEXT_TARGET: u32 = 0x8204_0001;
    /// The answers.
    pub const ATTACK_STATE: u32 = 0x8204_001B;
    pub const BASIC_ATTACKS_FAILED: u32 = 0x8204_001C;
}

/// Why basic attacks failed (the client writes the text).
pub mod error {
    /// The run was cut short (its player died).
    pub const INTERRUPTED: u32 = 91;
    pub const WRONG_IMPLEMENT: u32 = 30026;
    pub const TARGET_DEAD: u32 = 22000;
    pub const TARGET_GONE: u32 = 20002;
    /// The target is one a player talks to, not one it fights.
    pub const CANNOT_USE_ON_NPC: u32 = 22014;
    pub const TOO_FAR: u32 = 30019;
    /// Its player is logging off.
    pub const ACTIONS_LOCKED: u32 = 1029;
}

/// How the line of a creature players may not harm is shown when one attacks it: as a refusal.
pub const KEPT_OUT_SHOWN_AS: u32 = crate::social::REFUSED;

/// Modes.
pub mod mode {
    pub use auberean_physics::motion::PEACE;
    /// A player with a one-handed melee weapon (or none).
    pub const ONE_HANDED: u32 = 0x4100_000A;
    /// A creature without a weapon.
    pub const MONSTER: u32 = 0x4100_0012;
    /// A one-handed weapon with a shield, two wielded at once, a polearm, a handblade, a spear
    /// thrown or a bow, a vial or a boulder.
    pub const WITH_SHIELD: u32 = 0x4100_000B;
    pub const DUAL: u32 = 0x4100_000E;
    pub const POLEARM: u32 = 0x4100_000C;
    pub const HANDBLADE: u32 = 0x4100_000F;
    pub const THROWN: u32 = 0x4100_0010;
    pub const ALCHEMY: u32 = 0x4100_0015;
}

/// A creature's combat mode, from the weapon its template has it wield, as a player's comes from
/// what it wields: none, the monster's own; a weapon of one stance (a polearm, a handblade, a
/// javelin or bow, a vial or boulder, a gunblade) that stance; any other one-handed weapon alone,
/// with a shield beside it, or two of them (2017: 5,356 of 5,427 creatures with a weapon took this
/// mode, 10,362 of 10,362 without one the monster's). The stance is the weapon's kind's, as the
/// weapons' templates set it, read off the first word of the weapon's name. A creature that does
/// not wield implements fights as a monster whatever it names (2017: 4,390 of 4,421 with a weapon
/// so, seen fighting).
#[must_use]
pub fn creature_mode(stats: &yalain_content::CreatureStats) -> u32 {
    let Some(weapon) = stats.weapon.as_deref().filter(|_| stats.wields) else {
        return mode::MONSTER;
    };
    if let Some(m) = kind_stance(weapon) {
        return m;
    }
    let shield = stats.weapon_and_shield
        && stats
            .beside
            .as_deref()
            .is_some_and(|b| b.starts_with("Shield"));
    let second = stats
        .beside
        .as_deref()
        .is_some_and(|b| !b.starts_with("Shield"));
    if stats.dual_wields && (stats.weapons_held >= 2 || second) {
        mode::DUAL
    } else if shield {
        mode::WITH_SHIELD
    } else {
        mode::ONE_HANDED
    }
}

/// The stance a weapon's kind is fought with however it is held, read off the first word of its
/// name; `None` for the kinds held alone, with a shield or two at once.
#[must_use]
pub fn kind_stance(weapon: &str) -> Option<u32> {
    let word = weapon
        .char_indices()
        .skip(1)
        .find(|(_, c)| c.is_ascii_uppercase())
        .map_or(weapon, |(i, _)| &weapon[..i]);
    match word {
        "Polearm" | "Arc" => Some(mode::POLEARM),
        "Handblade" => Some(mode::HANDBLADE),
        "Javelin" | "Bow" => Some(mode::THROWN),
        "Vial" | "Phial" | "Boulder" => Some(mode::ALCHEMY),
        "Gunblade" => Some(mode::ONE_HANDED),
        _ => None,
    }
}

/// The effect of a wounded object (its scalar how wounded), and the share of health at or below
/// which it shows.
pub const WOUNDED_FX: u32 = 0x4100_0002;
pub const WOUNDED_AT: f32 = 0.8;
/// How many steps of its greatest health an object's wounded look moves by: it is told again only
/// as its health crosses a fifth (full health a step of its own).
pub const WOUNDED_STEPS: f32 = 5.0;

/// A player's basic melee attacks (with a one-handed weapon, a bow up close, or nothing): five
/// skills and the behavior each plays.
pub const MELEE_SKILLS: [(u32, u32); 5] = [
    (122, 0x4100_0089),
    (123, 0x4100_008A),
    (124, 0x4100_008B),
    (125, 0x4100_008C),
    (126, 0x4100_008D),
];

/// A story's bits: the attacker, its behavior, the skill, a basic attack.
pub const BASIC_SWING: u32 =
    PhysicsStory::ATTACKER | PhysicsStory::BEHAVIOR | PhysicsStory::SKILL | 0x20;

/// A hook's bits: its kind is the low four bits.
pub mod hook {
    /// The first hook of every swing: kind 2, nothing more.
    pub const OPENING: u32 = 0x2;
    /// A landed hit: kind 1 with the target, result, animation hook and target health change.
    pub const HIT: u32 = 0xB81;
    /// An evade: kind 1 with the target, result and animation hook.
    pub const EVADE: u32 = 0x381;
}

/// The behavior bits of a swing: behavior, time scale, and the two words of flags 0x400 (1) and
/// 0x200 (0).
pub const SWING_BEHAVIOR_BITS: u32 = 0x605;

/// A creature's time scale.
pub const CREATURE_TIME_SCALE: f32 = 1.296;

/// How far a player's melee attack reaches, in meters (2017's bow-up-close swings 1.3-2.4 m, at
/// most 3.2).
pub const PLAYER_REACH: f32 = 3.2;

/// When a player's first swing comes after it is answered that it is attacking, in seconds; the same
/// for every weapon and attack speed (2017: a mean 0.127 s over 2,039 runs that needed no walk, the
/// swing in one of the next few ticks). A swing owed from before that came due no longer ago than
/// this is still owed.
pub const FIRST_SWING: f64 = 0.13;

/// What a player may ask to attack ahead of its next swing's time, and still swing as soon as it
/// asks: so many at once, then so many a second. Asking does not lose a swing or put it off. 2017's
/// clients swung soon after asking, at once after a swing or a special too (36 asks within 0.9 s of
/// a swing, 0.05 to 0.42 s after asking, most at another target), and asked so 148 times of 4,226, at
/// most 2 in 5 s, 4 in 30 s and 9 in 300 s; these numbers, which would have held none of them back,
/// are ours.
pub const EARLY_SWINGS_AT_ONCE: f64 = 5.0;
pub const EARLY_SWINGS_PER_SECOND: f64 = 0.2;

/// How often a run walking to its target looks whether it has arrived, in seconds (a world step).
pub const WALKING_CHECK: f64 = 0.2;

/// The stat of a weapon that adds to its chance of a critical.
pub const CRITICAL_BONUS: u32 = 0x3_03E9;

/// A player's attack run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    pub target: u64,
    pub next_swing: f64,
    pub context: u32,
    /// Its combat mode has been sent (a run begun out of range sends it with its first swing).
    pub mode_sent: bool,
    /// It has been ordered to walk to its target and has not arrived.
    pub walking: bool,
    /// The target the client named to go on to, kept until the swing under way has gone.
    pub next_target: Option<u64>,
}

/// Why a standing run cannot swing (the client writes the text): moving.
pub const MOVING: u32 = 30_027;

/// When a run told it is too far, or moving, tries again (2017: 1.01 and 1.02 s).
pub const STANDING_RETRY: f64 = 1.01;

/// How long before a standing run's swing its player is stopped and turned to its target, so the
/// swing's story comes with no movement order of its own (2017: a run's later throws, the turn a
/// median 0.099 s before the story, the stop beside it, 2,520 of 2,546; the story's own tick held no
/// movement order in 2,132 of 3,000 throws).
pub const TURNS_BEFORE: f64 = 0.1;

/// Seconds from a story of a player's to its next one: what it plays, over its time scale, and the
/// pause after.
#[must_use]
pub fn next_story_after(played: &auberean_animation::timeline::Timeline, ts: f32) -> f64 {
    crate::timings::ends(played, ts) + crate::timings::PLAYER_PAUSE
}

/// A basic attack on its way to its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Landing {
    pub world: ConnId,
    pub target: u64,
    pub skill: u32,
    pub outcome: Outcome,
    pub damage: i32,
    /// What its target's effects send back, as told with a strike (a thrown one's is drawn as it
    /// arrives).
    pub back: i32,
    /// Its result hook's index among the skill's hooks, whether it is thrown (its target tells it
    /// as it arrives), and the animation hook its arrival names.
    pub index: u32,
    pub thrown: bool,
    pub anim_hook: u32,
    /// A thrown one's target's place as it was thrown, and whether it is a bolt (else an arrow).
    pub aimed: Option<(yalain_store::StoredPosition, bool)>,
}

/// A thrown basic attack's arrival, told by its target: the attacker, the skill, a basic attack.
pub const BASIC_ARRIVAL: u32 = PhysicsStory::ATTACKER | PhysicsStory::SKILL | 0x20;

/// The basic attacks a player's weapon swings: those that fit it (see [`fitting_attacks`]) that
/// the player may swing as it is now.
pub(crate) fn auto_attacks<S: Store>(
    s: &Server<S>,
    world: ConnId,
) -> Vec<(u32, crate::skills::Usage)> {
    let mut autos = fitting_attacks(s, world);
    autos.retain(|(_, u)| crate::skill_use::may_swing(s, world, u));
    autos
}

/// Does a player's weapon have basic attacks, and none it may swing now?
fn all_attacks_withheld<S: Store>(
    s: &Server<S>,
    world: ConnId,
    autos: &[(u32, crate::skills::Usage)],
) -> bool {
    autos.is_empty() && !fitting_attacks(s, world).is_empty()
}

/// The skills a player holds that are basic attacks and fit what it wields (none for a weapon the
/// server does not know).
fn fitting_attacks<S: Store>(s: &Server<S>, world: ConnId) -> Vec<(u32, crate::skills::Usage)> {
    let Some(p) = s.players.get(&world) else {
        return Vec::new();
    };
    let hands = crate::skill_use::hands(s, p.character);
    if hands
        .right
        .is_none_or(|(_, t)| crate::skill_use::implement_of(&s.catalog, t).is_none())
    {
        return Vec::new();
    }
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    crate::skills::held(&starting, &p.play.skills)
        .iter()
        .filter_map(|h| {
            let d = s.skill_table.skills.get(&h.skill)?;
            let u = d.usage.clone()?;
            (d.auto_attack && crate::skill_use::implement_allowed(&s.catalog, &u, hands))
                .then_some((h.skill, u))
        })
        .collect()
}

/// Does a basic attack reach across this distance between the bodies (beyond its least range,
/// within its greatest)?
#[must_use]
pub fn reaches(u: &crate::skills::Usage, gap: f32) -> bool {
    (u.min_range < 0.0 || gap > u.min_range) && gap <= u.max_range
}

/// Do a weapon's basic attacks walk the player to its target (a sword's), or does it stand?
fn walks(autos: &[(u32, crate::skills::Usage)]) -> bool {
    autos.is_empty()
        || autos
            .iter()
            .any(|(_, u)| u.ui_flags & crate::skill_use::ui_flag::MOVE_TO != 0)
}

/// The distance between a player's body and a target's.
fn gap_to<S: Store>(s: &Server<S>, world: ConnId, target: u64) -> Option<f32> {
    let p = s.players.get(&world)?;
    let at = match player_target(s, world, target) {
        Some(other) => s.players.get(&other)?.position,
        None => s.things.get(target)?.at?,
    };
    crate::reach::gap(
        &p.position,
        crate::reach::PLAYER,
        &at,
        body(s, world, target),
    )
}

/// A target's body: a player's, or a thing's.
fn body<S: Store>(s: &Server<S>, world: ConnId, target: u64) -> crate::reach::Body {
    if player_target(s, world, target).is_some() {
        crate::reach::PLAYER
    } else {
        crate::reach::body_of(s, target)
    }
}

/// The ratings of a player's attack with a skill on what it is aimed at: another player, else the
/// thing.
fn ratings_on<S: Store>(s: &Server<S>, world: ConnId, skill: u32, target: u64) -> rules::Ratings {
    let defender = player_target(s, world, target).map_or(Rater::Thing(target), Rater::Player);
    crate::ratings::of(s, skill, Rater::Player(world), defender)
}

/// A player's damage pool for one attack of a skill: its damage attribute (the rating of the skill
/// it holds of [`crate::skills::DAMAGE_CATEGORY`] times that skill's measure) times the attack
/// skill's measure of it, at the attack skill's chance. Empty for a player who holds no such skill.
#[must_use]
pub fn damage_pool<S: Store>(s: &Server<S>, world: ConnId, skill: u32) -> rules::DamagePool {
    let (Some(p), Some(d)) = (s.players.get(&world), s.skill_table.skills.get(&skill)) else {
        return rules::DamagePool::default();
    };
    let held = crate::skill_use::rated_skills(s, p);
    let attribute = crate::effects::attribute(s, p, &held, crate::skills::DAMAGE_CATEGORY);
    #[allow(clippy::cast_precision_loss)]
    let points = attribute as f32 * d.damage_pool_modifier.unwrap_or(1.0);
    rules::DamagePool {
        points: dereth_primitives::num::to_i32(points),
        chance: d.damage_pool_chance.unwrap_or(0.0),
    }
}

/// The chance a player's basic attack lands on a creature, as examining the creature shows it, in
/// whole percent: the landing chance of the first basic attack it may swing (a bare-handed swing
/// without one) against the creature's evasion, with the player's luck, kept to 5 to 95 (2017: basic attacks landed at the
/// chance shown, 49,173 of them by band). A class's adept part and heroes' perks are no part of a
/// basic attack's ratings.
#[must_use]
pub fn shown_chance<S: Store>(s: &Server<S>, world: ConnId, creature: Rater) -> u32 {
    let skill = auto_attacks(s, world)
        .first()
        .map_or(MELEE_SKILLS[0].0, |(k, _)| *k);
    let ratings = crate::ratings::of(s, skill, Rater::Player(world), creature);
    let chance = (rules::landing_chance(ratings) * 100.0).round();
    dereth_primitives::num::to_i32_f64(chance)
        .clamp(5, 95)
        .cast_unsigned()
}

/// The client of another player a player's attack is aimed at (none: a thing, the player itself,
/// or one it may not be told of).
#[must_use]
pub fn player_target<S: Store>(s: &Server<S>, world: ConnId, target: u64) -> Option<ConnId> {
    crate::presence::player_for(s, world, target).filter(|c| *c != world)
}

/// May a player harm another ([`crate::kingdoms::may_harm`])?
///
/// # Errors
/// Why not (the client writes the text).
pub fn may_attack_player<S: Store>(s: &Server<S>, world: ConnId, other: ConnId) -> Result<(), u32> {
    let (Some(me), Some(them)) = (s.players.get(&world), s.players.get(&other)) else {
        return Err(error::TARGET_GONE);
    };
    crate::kingdoms::may_harm(
        &crate::kingdoms::fighter(them),
        &crate::kingdoms::fighter(me),
    )
}

/// May a player help another with a skill, a heal or not ([`crate::kingdoms::may_help`])?
///
/// # Errors
/// Why not (the client writes the text).
pub fn may_help_player<S: Store>(
    s: &Server<S>,
    world: ConnId,
    other: ConnId,
    heal: bool,
) -> Result<(), u32> {
    let (Some(me), Some(them)) = (s.players.get(&world), s.players.get(&other)) else {
        return Err(error::TARGET_GONE);
    };
    crate::kingdoms::may_help(
        &crate::kingdoms::fighter(them),
        &crate::kingdoms::fighter(me),
        heal,
    )
}

/// May a player harm a thing? A pet is as its owner ([`may_attack_player`]), its own owner's
/// excepted; a creature the world's rows keep players from harming is kept out (as the client's own
/// check refuses a target whose permissions keep players out); one that holds a kingdom of its own
/// (aligned by the world's rows) may not be harmed by a player of that kingdom; any other creature
/// may be fought.
///
/// # Errors
/// Why not (the client writes the text).
pub fn may_attack_thing<S: Store>(s: &Server<S>, world: ConnId, thing: u64) -> Result<(), u32> {
    if kept_out_line(s, thing).is_some() {
        return Err(crate::kingdoms::refusal::KEPT_OUT);
    }
    let Some(owner) = s.pets.by_id.get(&thing).map(|p| p.owner) else {
        let its = s.things.get(thing).and_then(|t| t.kingdom);
        let mine = s
            .players
            .get(&world)
            .and_then(|p| crate::kingdoms::of(&p.qualities));
        if its.is_some() && its == mine {
            return Err(crate::kingdoms::refusal::SAME_KINGDOM);
        }
        return Ok(());
    };
    match s.players.iter().find(|(_, p)| p.character == owner) {
        Some((c, _)) if *c != world => may_attack_player(s, world, *c),
        _ => Ok(()),
    }
}

/// Is a target one a player talks to and never fights: a placed person or object (never a creature,
/// which is no placed object) that the player talks to by using it, or of a template with a table
/// of a person's doings. An attack
/// on one, or a skill used on one, is refused as one not used on such (2017: 6 of 6 refusals at the
/// two training-hall stones, the Artefon tomb and the Master of the Gauntlet that no earlier check
/// refused; that every such object answers so is our reading of the refusal). A creature (a barrel
/// too, though it holds such a table) is fought as any creature.
#[must_use]
pub fn talks_not_fights<S: Store>(s: &Server<S>, target: u64) -> bool {
    let Some(i) = crate::presence::content_by_id(&s.content.objects, target) else {
        return false;
    };
    let o = &s.content.objects[i];
    crate::places::talks_to(s, o)
        || s.catalog
            .get(o.template)
            .is_some_and(|t| t.props.text("AI_NPCTable").is_some())
}

/// Is a thing a creature players may not harm, and with what line is a player's attack on it told
/// (none for one whose row gives none)?
pub(crate) fn kept_out_line<S: Store>(s: &Server<S>, thing: u64) -> Option<Option<(u32, u32)>> {
    if s.creature_rows.kept_out.is_empty() {
        return None;
    }
    let t = s.things.get(thing).filter(|t| t.creature.is_some())?;
    s.creature_rows.kept_out.get(&t.template).copied()
}

/// The bits of a hook's attacker health change and attacker PK damage change.
pub(crate) use auberean_physics::story::hook_bits::ATTACKER_HEALTH;
use auberean_physics::story::hook_bits::ATTACKER_PK_DAMAGE;
/// The bits of a hook's target health change and target PK damage change.
use auberean_physics::story::hook_bits::{TARGET_HEALTH, TARGET_PK_DAMAGE};

/// A story's hits on another player are told as PK damage too: each hook that takes that player's
/// health gives the same amount as PK damage (2017: every harmful hook between two players, 109 of
/// 109, basic attacks 13 of them).
pub fn with_pk_damage(m: &mut ServerMessage, player: u64) {
    if let ServerMessage::DoStory(e) = m {
        for h in &mut e.action.hooks {
            if h.target == player && h.bits & TARGET_HEALTH != 0 && h.numbers[3] < 0 {
                h.bits |= TARGET_PK_DAMAGE;
                h.numbers[5] = -h.numbers[3];
            }
            // Harm sent back to a player, told the same way. Our choice: no recording holds one.
            if h.target == player && h.bits & ATTACKER_HEALTH != 0 && h.numbers[4] < 0 {
                h.bits |= ATTACKER_PK_DAMAGE;
                h.numbers[6] = -h.numbers[4];
            }
        }
    }
}

/// A story's harm to another player told as PK damage ([`with_pk_damage`]), and kept as its
/// attacker's part in a fight with the player ([`crate::pk_points::harmed`]) at `now`.
pub fn pk_harm<S: Store>(s: &mut Server<S>, m: &mut ServerMessage, player: u64, now: f64) {
    with_pk_damage(m, player);
    crate::pk_points::harmed(s, m, player, now);
}

/// Is a player dead (its health gone)?
#[must_use]
pub fn is_dead(p: &Player) -> bool {
    crate::quals::int(&p.qualities, crate::player::quality::HEALTH) == Some(0)
}

/// Send a visual event about a player or a thing to its own client (a player) and every client
/// that knows it.
pub fn to_all_seeing<S: Store>(s: &Server<S>, net: &mut ServerNet, id: u64, m: &ServerMessage) {
    let bytes = m.encode();
    for (conn, q) in &s.players {
        if q.character == id || q.known.contains_key(&id) {
            net.send(*conn, queue::EVENT, BlobKind::VISUAL, bytes.clone());
        }
    }
}

pub(crate) fn player_event<A>(p: &mut Player, action: A) -> ObjectEvent<A> {
    p.visual = p.visual.wrapping_add(1);
    ObjectEvent {
        sender: ObjectStamp {
            other_stamp: p.visual,
            ..p.stamp()
        },
        action,
    }
}

pub(crate) fn attack_state(on: bool) -> ServerMessage {
    session::call(function::ATTACK_STATE, &[Arg::Int(u32::from(on))]).expect("packs")
}

pub(crate) fn failed(err: u32) -> ServerMessage {
    session::call(function::BASIC_ATTACKS_FAILED, &[Arg::Int(err)]).expect("packs")
}

/// Put a player in a mode, for all who see it.
pub(crate) fn set_player_mode<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    m: u32,
) {
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let e = ServerMessage::DoMode(player_event(p, Word(m)));
    let id = p.character;
    to_all_seeing(s, net, id, &e);
}

/// The client asks to attack a target.
pub fn start<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    v: &[Value],
    clock: Clock,
) {
    let target = v.iter().find_map(|x| match x {
        Value::Long(l) => Some(*l),
        _ => None,
    });
    let Some(target) = target else {
        s.unhandled.note("an attack that does not read");
        return;
    };
    begin(s, net, world, target, clock);
}

/// A player begins attacking a target.
pub fn begin<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    target: u64,
    clock: Clock,
) {
    // Nobody swings from death or from portal space.
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let (dead, away, was) = (
        p.dying.is_some() || is_dead(p),
        p.trip.is_some(),
        attacking_still(p),
    );
    // A start refused is told as begun first: the attack state on, the refusal, then (a refusal at
    // the target) the state off (2017, by the order sent: the state on before the refusal 254 of 254
    // refused starts).
    if dead || away {
        let why = if dead {
            crate::skill_use::refusal::DEAD
        } else {
            crate::places::ACTIONS_LOCKED
        };
        if !was {
            progress::private(net, world, &attack_state(true));
        }
        progress::private(net, world, &failed(why));
        if !was {
            progress::private(net, world, &attack_state(false));
            crate::follow::stop(s, net, world);
        }
        return;
    }
    // Any living creature may be attacked: a practice target that never fights back (the halls'
    // Straw Drudges) is struck like any other. Another player, only as who may harm whom allows.
    let fightable = match player_target(s, world, target) {
        Some(other) => match may_attack_player(s, world, other) {
            Ok(()) => Some(true),
            Err(err) => {
                progress::private(net, world, &attack_state(true));
                progress::private(net, world, &failed(err));
                progress::private(net, world, &attack_state(false));
                crate::follow::stop(s, net, world);
                return;
            }
        },
        None => {
            if let Err(err) = may_attack_thing(s, world, target) {
                progress::private(net, world, &attack_state(true));
                progress::private(net, world, &failed(err));
                if let Some(Some(line)) = kept_out_line(s, target) {
                    let m = crate::chat::show_text(KEPT_OUT_SHOWN_AS, progress::text(line));
                    progress::private(net, world, &m);
                }
                progress::private(net, world, &attack_state(false));
                crate::follow::stop(s, net, world);
                return;
            }
            s.things
                .get(target)
                .map(|t| t.alive() && t.creature.is_some())
        }
    };
    if fightable != Some(true) {
        // A monster's corpse is refused as one (2017: 7 of 7 starts at a corpse); a creature dead
        // but not yet a corpse, as a dead target.
        let monster_corpse = s
            .things
            .get(target)
            .and_then(|t| t.corpse.as_ref())
            .is_some_and(|c| c.creature != 0);
        let err = if monster_corpse {
            crate::skill_use::refusal::ON_MONSTER_CORPSES
        } else if fightable.is_some() {
            error::TARGET_DEAD
        } else if talks_not_fights(s, target) {
            error::CANNOT_USE_ON_NPC
        } else {
            error::TARGET_GONE
        };
        progress::private(net, world, &attack_state(true));
        progress::private(net, world, &failed(err));
        progress::private(net, world, &attack_state(false));
        crate::follow::stop(s, net, world);
        return;
    }
    // A human has no basic attack with an empty hand.
    let me = s.players.get(&world).map_or(0, |p| p.character);
    let armed = s
        .players
        .get(&world)
        .is_some_and(|p| p.play.items.iter().any(|h| h.location != 0));
    let was = s.players.get(&world).is_some_and(attacking_still);
    if !armed && !was {
        progress::private(net, world, &attack_state(true));
        progress::private(net, world, &failed(error::WRONG_IMPLEMENT));
        progress::private(net, world, &attack_state(false));
        crate::follow::stop(s, net, world);
        return;
    }
    let mode = crate::skill_use::player_mode(s, me);
    s.next_context = s.next_context.wrapping_add(1);
    let context = s.next_context;
    let autos = auto_attacks(s, world);
    let stands = !walks(&autos);
    let in_range = !stands
        || gap_to(s, world, target).is_some_and(|g| autos.iter().any(|(_, u)| reaches(u, g)));
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let held = p.attacking.is_none() && was;
    let mode_sent = p.attacking.is_some_and(|r| r.mode_sent) || held || in_range;
    let next_swing = swing_when_asked(p, clock.local.0);
    p.attacking = Some(Run {
        target,
        next_swing,
        context,
        mode_sent,
        walking: false,
        next_target: None,
    });
    if !was {
        progress::private(net, world, &attack_state(true));
        // Attacking ends a lifestone protection, before the attack's mode.
        crate::effects::unprotect(s, net, world, |_, _| {});
        if in_range {
            set_player_mode(s, net, world, mode);
        }
        let following = s.players.get(&world).is_some_and(|p| p.following.is_some());
        if stands && (in_range || !following) {
            let followed = crate::follow::order_stopped(s, net, world);
            if let Some(p) = s.players.get_mut(&world) {
                let turn = crate::skill_use::turn_to(p, target, context);
                // Its first swing is turned for: it comes with no movement of its own (2017: a
                // run's first throw, the attack state, the mode, the turn, then its story; a stop in
                // 206 of 454, the player's own).
                p.turned_for = next_swing;
                to_all_seeing(s, net, me, &turn);
            }
            if followed {
                crate::follow::told_stopped(net, world);
            }
        }
    }
}

/// Is a player attacking still: a run under way, or one ended whose end waits for its special? A
/// run begun again meanwhile goes on from it, and the special's end swings on.
fn attacking_still(p: &Player) -> bool {
    p.attacking.is_some() || p.using.as_ref().is_some_and(|x| x.run_ended.is_some())
}

/// When a player asking to attack next swings: a moment after it asks, unless its next swing's time
/// is nearer. Ahead of that time, or while it uses a skill, as soon as it asks only within what
/// [`EARLY_SWINGS_AT_ONCE`] allows; past that its swing keeps its time, or waits for the use's end.
fn swing_when_asked(p: &mut Player, now: f64) -> f64 {
    let first = now + FIRST_SWING;
    let ready = if p.using.is_some() {
        f64::INFINITY
    } else {
        p.swing_ready
    };
    // Long past, no swing is owed; just past or near, this is the one it is owed.
    let at = if ready < now - FIRST_SWING {
        first
    } else if ready <= first {
        ready
    } else {
        let at_now = yalain_net::LocalTime(now);
        let allowed = p
            .early_swings
            .get_or_insert_with(|| {
                crate::call_limit::Bucket::with(
                    EARLY_SWINGS_AT_ONCE,
                    EARLY_SWINGS_PER_SECOND,
                    at_now,
                )
            })
            .allow(at_now);
        if allowed {
            first
        } else {
            ready
        }
    };
    if at.is_finite() {
        p.swing_ready = at;
    }
    at
}

/// A player has swung: its run's next swing, the time asking again goes by; the target the client
/// named meanwhile is the run's from now.
fn swung<S: Store>(s: &mut Server<S>, world: ConnId, next: f64) {
    if let Some(p) = s.players.get_mut(&world) {
        p.swing_ready = next;
        if let Some(r) = p.attacking.as_mut() {
            r.next_swing = next;
            take_next_target(r);
        }
    }
}

/// A run's target becomes the one the client named to go on to, if any; a walking run walks anew.
fn take_next_target(r: &mut Run) {
    if let Some(t) = r.next_target.take() {
        r.target = t;
        r.walking = false;
    }
}

/// The client names the target its run is to go on to (2017: it sends one with each pick of
/// another target while attacking). Nothing answers it. With a run under way the run's next swing
/// aims at it, or the one after when that swing's turn to the old target has been sent already
/// (2017: of 46 runs that next swung at the target named, 23 did so at once, 22 after one swing at
/// the old target, 1 after two). With no run it is kept nowhere: a run the client stopped is not
/// begun again (2017: of 2,400 named with a stop while attacking, the run ended in 2,236).
pub fn set_next_target<S: Store>(s: &mut Server<S>, world: ConnId, v: &[Value]) {
    let Some(target) = v.iter().find_map(|x| match x {
        Value::Long(l) => Some(*l),
        _ => None,
    }) else {
        s.unhandled.note("a next target that does not read");
        return;
    };
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let turned = p.turned_for;
    let Some(r) = p.attacking.as_mut() else {
        return;
    };
    if target == 0 || target == r.target {
        r.next_target = None;
    } else if turned == r.next_swing && !r.walking {
        r.next_target = Some(target);
    } else {
        r.next_target = Some(target);
        take_next_target(r);
    }
}

/// Why a run's swing may not go at its target whatever who may harm whom says: the player itself,
/// a monster's corpse, one a player talks to, or one within its fellowship: a fellow, or a pet of
/// its own or of a fellow (2017, a run moved on to the target named and refused: 3 of 3 at the
/// player itself as on itself, 11 of 11 at a corpse as on monster corpses, 4 of 4 at a person as
/// not used on one, and 143 of 143 within the fellowship at a fellow, 139, or a pet, 4; no run
/// moved on to a fellow swung at it).
fn aimed_amiss<S: Store>(s: &Server<S>, world: ConnId, target: u64) -> Option<u32> {
    use crate::skill_use::refusal;
    let me = s.players.get(&world)?.character;
    if target == me {
        return Some(refusal::ON_YOURSELF);
    }
    let corpse = s.things.get(target).and_then(|t| t.corpse.as_ref());
    if corpse.is_some_and(|c| c.creature != 0) {
        return Some(refusal::ON_MONSTER_CORPSES);
    }
    if talks_not_fights(s, target) {
        return Some(error::CANNOT_USE_ON_NPC);
    }
    let in_fellowship = |id: u64| {
        id == me
            || s.fellowships
                .of(me)
                .is_some_and(|f| s.fellowships.list[f].has(id))
    };
    let within = match s.pets.by_id.get(&target) {
        Some(pet) => in_fellowship(pet.owner),
        None => in_fellowship(target),
    };
    within.then_some(refusal::WITHIN_FELLOWSHIP)
}

/// A player's attack run ends: it is not attacking, and at peace. A special of the run still under
/// way is left to finish and the end waits for it, told as the special ends, after its skill's
/// information (2017: of 1,080 run ends with a special under way, 985 told its information in the
/// end's tick, and 83 more had it cut; the end came within 0.3 s of the special's own length in 357
/// of 368 after a client's stop; of 5,395 run ends with none under way, 2 told any). A special asked
/// behind it is over at once, alone, while it finishes (2017: of 107 client's stops with a special
/// left to finish and one asked behind it, 89 ended that one so, 44 of them at once, none with a
/// reason; 5 of 5 at a portal or a logoff).
pub fn end<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    if p.attacking.take().is_none() {
        return;
    }
    // A special waiting for the run's next swing will not come.
    if let Some(r) = p.in_run.take() {
        progress::private(net, world, &crate::skill_use::ended(r.id));
    }
    if let Some(x) = p.using.as_mut().filter(|x| !x.alone) {
        x.run_ended = Some(None);
        if let Some(r) = p.queued.take() {
            progress::private(net, world, &crate::skill_use::ended(r.id));
        }
        return;
    }
    lowered(s, net, world, None);
}

/// A player's attack run ends as [`end`], its attacks failed for a reason: the reason told before
/// the attack state, and held with the end while a special of the run finishes (2017: 70 run ends
/// after a client's stop with a special left to finish told its information, the failure, the
/// attack state, then peace, in one tick). A special asked of the run and not begun is checked
/// first ([`failed_told`]).
fn end_failed<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    err: u32,
    clock: Clock,
) {
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    if p.attacking.take().is_none() {
        return;
    }
    if let Some(x) = p.using.as_mut().filter(|x| !x.alone) {
        x.run_ended = Some(Some(err));
        return;
    }
    failed_told(s, net, world, err, clock);
}

/// A run ended as its attacks failed is told now. A special asked of it and not begun (waiting for
/// the run's next swing, or behind the special just over) is checked first, as its start would
/// check it: refused, it is over and why (its own first failing check, naming its skill and its
/// target) before the failure; one that would go begins from rest after the peace (2017: of the run
/// ends that failed with a special asked before, 141 refused it in the end's tick, naming its skill
/// in 141 and its target in 134, before the failure in each of the 137 whose order is known; 12 ran
/// it from rest after the end).
pub(crate) fn failed_told<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    err: u32,
    clock: Clock,
) {
    let waiting = s
        .players
        .get_mut(&world)
        .and_then(|p| p.in_run.take().or_else(|| p.queued.take()));
    let goes = waiting.filter(|r| !crate::skill_use::waiting_refused(s, net, world, *r, clock));
    lowered(s, net, world, Some(err));
    if let (Some(r), Some(p)) = (goes, s.players.get_mut(&world)) {
        p.queued = Some(r);
    }
}

/// A player's attack run ends at once, whatever of it is under way: a special of the run goes on by
/// itself, and its information comes alone as it ends.
pub fn end_at_once<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    if p.attacking.take().is_none() {
        return;
    }
    if let Some(r) = p.in_run.take() {
        progress::private(net, world, &crate::skill_use::ended(r.id));
    }
    lowered(s, net, world, None);
}

/// A run's end told: why its attacks failed (if they did), not attacking, and at peace.
pub(crate) fn lowered<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    err: Option<u32>,
) {
    if let Some(err) = err {
        progress::private(net, world, &failed(err));
    }
    progress::private(net, world, &attack_state(false));
    set_player_mode(s, net, world, mode::PEACE);
}

/// Why a run must end rather than swing, if it must: its player logs off; or, out of portal space,
/// its target is one it may not swing at, or is dead or gone.
fn must_end<S: Store>(s: &Server<S>, world: ConnId, target: u64) -> Option<u32> {
    let p = s.players.get(&world)?;
    // A player logging off swings no more: its run ends, the attacks failed as its actions are
    // locked (2017: 2 of 2 runs under way at a logoff request ended 0.5 and 1.8 s after it).
    if p.logging_off {
        return Some(error::ACTIONS_LOCKED);
    }
    // In portal space the run waits for its player to come out.
    if p.trip.is_some() {
        return None;
    }
    if let Some(err) = aimed_amiss(s, world, target) {
        return Some(err);
    }
    // Another player or its pet: only while who may harm whom still allows it.
    let other = player_target(s, world, target);
    let allowed = other.map_or_else(
        || may_attack_thing(s, world, target),
        |o| may_attack_player(s, world, o),
    );
    if let Err(err) = allowed {
        return Some(err);
    }
    let there = match other {
        Some(o) => s.players.contains_key(&o),
        None => s
            .things
            .get(target)
            .is_some_and(|t| t.alive() && t.at.is_some()),
    };
    (!there).then_some(error::TARGET_DEAD)
}

/// A special of a run is over: the run swings on after a pause, or ends now, in the special's tick,
/// when its next swing would find it must (2017: of 20 runs whose target died while a special was
/// under way, 16 told the special's information, the failure, the attack state, then peace, in one
/// tick).
pub(crate) fn special_over<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    clock: Clock,
) {
    let Some(run) = s.players.get_mut(&world).and_then(|p| p.attacking.as_mut()) else {
        return;
    };
    run.next_swing = clock.local.0 + crate::timings::PLAYER_PAUSE;
    let target = run.target;
    if let Some(err) = must_end(s, world, target) {
        end_failed(s, net, world, err, clock);
    }
}

/// The client stops attacking (a target, or whatever it is attacking).
pub fn stop<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, v: &[Value]) {
    let target = v.iter().find_map(|x| match x {
        Value::Long(l) => Some(*l),
        _ => None,
    });
    let attacking = s
        .players
        .get(&world)
        .and_then(|p| p.attacking)
        .map(|r| r.target);
    if target.is_none() || target == attacking {
        end(s, net, world);
    }
}

/// The swings due now, for every player attacking.
pub fn swing_all<S: Store>(s: &mut Server<S>, net: &mut ServerNet, clock: Clock) {
    let now = clock.local.0;
    let turning: Vec<ConnId> = s
        .players
        .iter()
        .filter(|(_, p)| {
            p.attacking.is_some_and(|r| {
                r.next_swing > now
                    && r.next_swing - TURNS_BEFORE <= now
                    && p.turned_for != r.next_swing
            })
        })
        .map(|(c, _)| *c)
        .collect();
    for world in turning {
        turn_before(s, net, world);
    }
    let due: Vec<ConnId> = s
        .players
        .iter()
        .filter(|(_, p)| p.attacking.is_some_and(|r| r.next_swing <= clock.local.0))
        .map(|(c, _)| *c)
        .collect();
    for world in due {
        swing(s, net, world, clock);
    }
}

/// A standing run's player a moment before its swing: stopped and turned to its target, unless it
/// follows (its follow's own order turns it), is in portal space or logs off. A run that walks is
/// left as it is.
fn turn_before<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let walking = walks(&auto_attacks(s, world));
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    if let Some(r) = p.attacking.as_mut() {
        take_next_target(r);
    }
    let Some(run) = p.attacking else {
        return;
    };
    p.turned_for = run.next_swing;
    let following = p.following.is_some() && p.in_run.is_none();
    if walking || following || p.trip.is_some() || p.logging_off {
        return;
    }
    let id = p.character;
    let stop = crate::skill_use::stop_moving(p);
    let turn = crate::skill_use::turn_to(p, run.target, run.context);
    to_all_seeing(s, net, id, &stop);
    to_all_seeing(s, net, id, &turn);
}

/// A movement order taking a player into reach of its target.
pub(crate) fn close_in(p: &mut Player, target: u64, context: u32) -> ServerMessage {
    p.move_to_stamp = p.move_to_stamp.wrapping_add(1);
    crate::places::move_order(
        p,
        MovementParams {
            flags: 0x46B,
            desired_velocity: 1.0,
            fail_distance: f32::MAX,
            desired_distance: 1.0,
            max_success_distance: 1.0,
            min_success_distance: 0.0,
            target: MoveTarget::Object(target),
            offset: Vec3::ZERO,
            offset_id: 0,
            waypoints: Vec::new(),
            context,
        },
    )
}

/// One swing of a player's run.
fn swing<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, clock: Clock) {
    let now = clock.local.0;
    let Some(run) = s.players.get(&world).and_then(|p| p.attacking) else {
        return;
    };
    if let Some(err) = must_end(s, world, run.target) {
        end_failed(s, net, world, err, clock);
        crate::skill_use::take_up_waiting(s, net, world, clock);
        return;
    }
    // In portal space the run waits for its player to come out.
    if s.players.get(&world).is_some_and(|p| p.trip.is_some()) {
        if let Some(r) = s.players.get_mut(&world).and_then(|p| p.attacking.as_mut()) {
            r.next_swing = now + WALKING_CHECK;
        }
        return;
    }
    let other = player_target(s, world, run.target);
    let target = match other {
        Some(o) => s
            .players
            .get(&o)
            .map(|q| (Some(q.position), crate::examine::level_of(&q.qualities), 0)),
        None => s.things.get(run.target).filter(|t| t.alive()).map(|t| {
            (
                t.at,
                t.level(),
                t.creature.as_ref().map_or(0, |c| c.stats.armor),
            )
        }),
    };
    let Some((Some(at), level, armor)) = target else {
        end_failed(s, net, world, error::TARGET_DEAD, clock);
        crate::skill_use::take_up_waiting(s, net, world, clock);
        return;
    };
    let autos = auto_attacks(s, world);
    // Our choice: with nothing it may swing, the run waits; a special waiting for a swing still goes.
    if all_attacks_withheld(s, world, &autos) {
        let special = s.players.get_mut(&world).and_then(|p| p.in_run.take());
        if let Some(r) = special {
            if crate::skill_use::slot(s, net, world, r, clock) {
                return;
            }
        }
        if let Some(r) = s.players.get_mut(&world).and_then(|p| p.attacking.as_mut()) {
            r.next_swing = now + WALKING_CHECK;
        }
        return;
    }
    if !walks(&autos) {
        return stand_and_swing(s, net, world, run, &autos, (at, level, armor), clock);
    }
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    // A run on its way has its order already: the client keeps following the target. A follow
    // ends as the walk begins: its stop, the walk, then its line.
    let walks_now = !run.walking;
    let id = p.character;
    let special = p.in_run.take();
    let followed = walks_now && crate::follow::order_stopped(s, net, world);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let order = walks_now.then(|| close_in(p, run.target, run.context));
    if let Some(order) = &order {
        to_all_seeing(s, net, id, order);
    }
    if followed {
        crate::follow::told_stopped(net, world);
    }
    // A special waiting for this swing takes it, and what it walks to is its own: the next swing
    // orders the walk again.
    if let Some(r) = special {
        if crate::skill_use::slot(s, net, world, r, clock) {
            if let Some(r) = s.players.get_mut(&world).and_then(|p| p.attacking.as_mut()) {
                r.walking = false;
            }
            return;
        }
    }
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let far = crate::presence::distance(&p.position, &at).is_none_or(|d| d > PLAYER_REACH);
    if let Some(r) = s.players.get_mut(&world).and_then(|p| p.attacking.as_mut()) {
        r.walking = far;
        if far {
            r.next_swing = now + WALKING_CHECK;
            return;
        }
    }
    if !s.players.contains_key(&world) {
        return;
    }
    let (skill, behavior, usage) = if autos.is_empty() {
        let (skill, behavior) = MELEE_SKILLS[s.rng.below(MELEE_SKILLS.len())];
        (skill, behavior, None)
    } else {
        let (k, u) = &autos[s.rng.below(autos.len())];
        (*k, u.behavior_other[0], Some(u))
    };
    let two_blows = usage
        .map(crate::skill_use::strikes)
        .filter(|strikes| strikes.len() > 1);
    let hands = crate::skill_use::hands(s, id);
    let kind = kind_of(s, skill, false);
    let rating = crate::skill_use::rating_of(s, world, skill);
    let mut pool = damage_pool(s, world, skill);
    // Each blow is drawn apart, with its own hand's weapon (2017: the two outcomes of 23,872
    // stories as often together as apart; each hand's damage the same in every skill).
    let mut blows = Vec::new();
    for index in two_blows.clone().unwrap_or_else(|| vec![0]) {
        let left = two_blows.is_some()
            && usage
                .and_then(|u| u.hooks.get(index))
                .is_some_and(|h| h.flags & crate::skill_use::hook_flag::LEFT_HAND != 0);
        let weapon = if left { hands.left } else { hands.right };
        let bonus = player_critical(s, world, weapon.map(|(w, _)| w));
        let ratings = ratings_on(s, world, skill, run.target);
        let outcome = rules::roll_basic(&mut s.rng, kind, ratings, bonus);
        let Some(p) = s.players.get(&world) else {
            return;
        };
        let damage = if outcome.landed() {
            let me = hitter_with(s, p, weapon.map(|(w, _)| w));
            let striking = usage.and_then(|u| {
                let strikes = crate::skill_use::strikes(u);
                let at = if two_blows.is_some() {
                    Some(index)
                } else {
                    strikes.first().copied()
                };
                at.and_then(|i| u.hooks.get(i))
            });
            let me = striking.map_or(me, |h| crate::skill_use::hitting_with(me, h, rating));
            let me = rules::Hitter {
                pool: pool.take(&mut s.rng),
                ..me
            };
            rules::player_hit(&mut s.rng, me, armor, outcome == Outcome::Critical)
                + armor_taken(s, run.target)
        } else {
            0
        };
        let harm = if outcome.landed() {
            let on = other.map_or(On::Creature(run.target), On::Player);
            let damage = other.map_or(damage, |o| crate::pvp::hit(s, world, o, damage));
            crate::effects::answer_harm(s, on, damage, other.is_some())
        } else {
            crate::effects::Harm::default()
        };
        blows.push(crate::skill_use::Landing {
            target: run.target,
            hook: index,
            outcome,
            damage: harm.left,
            back: harm.back,
        });
    }
    let ts = player_time_scale(s, world);
    let mut st = story(
        s,
        Attacker::Player(world),
        Swing {
            skill,
            behavior,
            time_scale: ts,
            target: run.target,
            outcome: blows[0].outcome,
            damage: blows[0].damage,
            back: blows[0].back,
        },
    );
    if let (true, Some(u), ServerMessage::DoStory(e)) = (two_blows.is_some(), usage, &mut st) {
        e.action.hooks = crate::skill_use::story_hooks_with(u, run.target, 0, &blows);
    }
    if other.is_some() {
        pk_harm(s, &mut st, run.target, clock.local.0);
    }
    to_all_seeing(s, net, id, &st);
    let played = crate::timings::of_player(s, world, behavior);
    swung(s, world, now + next_story_after(&played, ts));
    for blow in &blows {
        if blow.outcome.landed() {
            // The hook its story names: a single blow's is the first.
            let n = if two_blows.is_some() {
                usage
                    .and_then(|u| u.hooks.get(blow.hook))
                    .map_or(1, |h| h.anim_hook)
            } else {
                1
            };
            s.after(
                clock,
                crate::timings::lands(&played, n, ts),
                crate::Timer::Landing(Landing {
                    world,
                    target: run.target,
                    skill,
                    outcome: blow.outcome,
                    damage: blow.damage,
                    back: blow.back,
                    index: u32::try_from(blow.hook).unwrap_or(0),
                    thrown: false,
                    anim_hook: 1,
                    aimed: None,
                }),
            );
        }
    }
    // A creature swung at goes after the one who swung.
    if other.is_none() && s.things.get(run.target).is_some_and(|t| t.alive()) {
        crate::ai::go_after(s, net, run.target, id, clock);
    }
}

/// A swing of a run that stands (a bow's, a stave's): the player stopped and turned to its target;
/// a special waiting takes the swing; else, moving, it cannot shoot, and out of every basic
/// attack's range it is too far; else a basic attack in range is drawn and swung.
fn stand_and_swing<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    run: Run,
    autos: &[(u32, crate::skills::Usage)],
    (at, level, armor): (yalain_store::StoredPosition, i32, i32),
    clock: Clock,
) {
    let now = clock.local.0;
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let id = p.character;
    let following = p.following.is_some() && p.in_run.is_none();
    if !following {
        // Stopped and turned a moment before ([`TURNS_BEFORE`]), or as the run began; else now.
        let moves = (p.turned_for != run.next_swing).then(|| {
            (
                crate::skill_use::stop_moving(p),
                crate::skill_use::turn_to(p, run.target, run.context),
            )
        });
        let special = p.in_run.take();
        if let Some((stop, turn)) = moves {
            to_all_seeing(s, net, id, &stop);
            to_all_seeing(s, net, id, &turn);
        }
        if let Some(r) = special {
            if crate::skill_use::slot(s, net, world, r, clock) {
                return;
            }
        }
    }
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let gap = crate::reach::gap(
        &p.position,
        crate::reach::PLAYER,
        &at,
        body(s, world, run.target),
    )
    .unwrap_or(f32::MAX);
    let moving = crate::skill_use::moving(p);
    let in_range: Vec<&(u32, crate::skills::Usage)> =
        autos.iter().filter(|(_, u)| reaches(u, gap)).collect();
    let usable: Vec<&(u32, crate::skills::Usage)> = in_range
        .iter()
        .copied()
        .filter(|(_, u)| !moving || u.ui_flags & crate::skill_use::ui_flag::USE_WHILE_MOVING != 0)
        .collect();
    if usable.is_empty() {
        let err = if in_range.is_empty() {
            error::TOO_FAR
        } else {
            MOVING
        };
        progress::private(net, world, &failed(err));
        if let Some(r) = s.players.get_mut(&world).and_then(|p| p.attacking.as_mut()) {
            r.next_swing = now + STANDING_RETRY;
        }
        return;
    }
    let mut run = run;
    if following {
        if !run.mode_sent {
            let mode = crate::skill_use::player_mode(s, id);
            set_player_mode(s, net, world, mode);
            run.mode_sent = true;
            if let Some(r) = s.players.get_mut(&world).and_then(|p| p.attacking.as_mut()) {
                r.mode_sent = true;
            }
        }
        crate::follow::order_stopped(s, net, world);
        if let Some(p) = s.players.get_mut(&world) {
            let turn = crate::skill_use::turn_to(p, run.target, run.context);
            to_all_seeing(s, net, id, &turn);
        }
        crate::follow::told_stopped(net, world);
    }
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let my_level = crate::examine::level_of(&p.qualities);
    let added = crate::effects::damage_added(s, p);
    let held = crate::skill_use::wielded(s, id);
    let weapon = held.first().map_or(0, |(i, _)| *i);
    if !run.mode_sent {
        let mode = crate::skill_use::player_mode(s, id);
        set_player_mode(s, net, world, mode);
        if let Some(r) = s.players.get_mut(&world).and_then(|p| p.attacking.as_mut()) {
            r.mode_sent = true;
        }
    }
    let (skill, u) = usable[s.rng.below(usable.len())].clone();
    if crate::skill_use::throws_of(&u).len() > 1 {
        return throw_twice(s, net, world, run, (skill, &u), (at, level, armor), clock);
    }
    let thrown = crate::skill_use::missile_hook(&u).cloned();
    let kind = kind_of(s, skill, thrown.is_some());
    let critical = player_critical(s, world, Some(weapon));
    let ratings = ratings_on(s, world, skill, run.target);
    let bolt = crate::skill_use::thrown_as_bolt(&u);
    let outcome = if thrown.is_some() {
        let chance = rules::fit(rules::Direction::PlayerOnCreature, kind).critical + critical;
        rules::roll_thrown(&mut s.rng, ratings, chance, bolt)
    } else {
        rules::roll_basic(&mut s.rng, kind, ratings, critical)
    };
    let damage = if outcome.landed() {
        let mut pool = damage_pool(s, world, skill);
        let me = rules::Hitter {
            level: my_level,
            weapon: weapon_damage(s, weapon),
            added,
            critical,
            pool: pool.take(&mut s.rng),
        };
        let strike = crate::skill_use::strikes(&u)
            .first()
            .and_then(|i| u.hooks.get(*i))
            .or(thrown.as_ref());
        let me = strike.map_or(me, |h| {
            crate::skill_use::hitting_with(me, h, crate::skill_use::rating_of(s, world, skill))
        });
        rules::player_hit(&mut s.rng, me, armor, outcome == Outcome::Critical)
            + armor_taken(s, run.target)
    } else {
        0
    };
    // A strike is told as it starts; a thrown one's target tells it as it arrives.
    let other = player_target(s, world, run.target);
    let harm = if outcome.landed() && thrown.is_none() {
        let on = other.map_or(On::Creature(run.target), On::Player);
        let damage = other.map_or(damage, |o| crate::pvp::hit(s, world, o, damage));
        crate::effects::answer_harm(s, on, damage, other.is_some())
    } else {
        crate::effects::Harm::plain(damage)
    };
    let ts = player_time_scale(s, world);
    let behavior = u.behavior_other[0];
    let hooks = crate::skill_use::story_hooks(&u, run.target, weapon, Some((outcome, harm)));
    let index = hooks.len().saturating_sub(2);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let mut told = ServerMessage::DoStory(player_event(
        p,
        PhysicsStory {
            bits: BASIC_SWING,
            attacker: id,
            attacker_behavior: crate::skill_use::story_params(
                behavior,
                ts,
                crate::skill_use::moving_cancels(&u),
            ),
            attack_context: 0,
            skill,
            hooks,
        },
    ));
    if player_target(s, world, run.target).is_some() {
        pk_harm(s, &mut told, run.target, clock.local.0);
    }
    to_all_seeing(s, net, id, &told);
    if crate::skill_use::moving_cancels(&u) && weapon != 0 {
        let plays = ServerMessage::PlayBehavior(ObjectEvent {
            sender: crate::inventory::visual(s, weapon),
            action: BehaviorParams::behavior(behavior),
        });
        to_all_seeing(s, net, id, &plays);
    }
    let played = crate::timings::of_player(s, world, behavior);
    let landing = Landing {
        world,
        target: run.target,
        skill,
        outcome,
        damage: harm.left,
        back: harm.back,
        index: u32::try_from(index).unwrap_or(0),
        thrown: thrown.is_some(),
        anim_hook: 1,
        aimed: thrown.is_some().then_some((at, bolt)),
    };
    let after = match &thrown {
        Some(h) => {
            let centre = s
                .players
                .get(&world)
                .and_then(|p| crate::presence::distance(&p.position, &at))
                .unwrap_or(gap);
            let speed = if h.missile_speed > 0.0 {
                h.missile_speed
            } else {
                35.0
            };
            f64::from(played.hook(h.anim_hook)) / f64::from(ts) + f64::from(centre / speed)
        }
        None => crate::timings::lands(&played, 1, ts),
    };
    s.after(clock, after, crate::Timer::Landing(landing));
    swung(s, world, now + next_story_after(&played, ts));
}

/// A swing of a skill with two thrown hooks: its story names each hand's weapon, each throw's
/// outcome and damage drawn apart, the target telling each as it arrives (2017: 39 swings, 18 both
/// plain and the rest apart; each hook's weapon its hand's, 46 of 46).
fn throw_twice<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    run: Run,
    (skill, u): (u32, &crate::skills::Usage),
    (at, _, armor): (yalain_store::StoredPosition, i32, i32),
    clock: Clock,
) {
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let id = p.character;
    let hands = crate::skill_use::hands(s, id);
    let kind = kind_of(s, skill, true);
    let rating = crate::skill_use::rating_of(s, world, skill);
    let mut pool = damage_pool(s, world, skill);
    let ts = player_time_scale(s, world);
    let played = crate::timings::of_player(s, world, u.behavior_other[0]);
    let centre = s
        .players
        .get(&world)
        .and_then(|p| crate::presence::distance(&p.position, &at))
        .unwrap_or(0.0);
    let mut hooks = crate::skill_use::story_hooks(u, run.target, 0, None);
    let mut told_of = Vec::new();
    for (i, h) in crate::skill_use::throws_of(u) {
        let left = h.flags & crate::skill_use::hook_flag::LEFT_HAND != 0;
        let weapon = if left { hands.left } else { hands.right }.map(|(w, _)| w);
        // Each throw is critical with what its own hand's weapon adds, as a swing is.
        let bonus = player_critical(s, world, weapon);
        let ratings = ratings_on(s, world, skill, run.target);
        let chance = rules::fit(rules::Direction::PlayerOnCreature, kind).critical + bonus;
        let bolt = crate::skill_use::thrown_as_bolt(u);
        let outcome = rules::roll_thrown(&mut s.rng, ratings, chance, bolt);
        let Some(p) = s.players.get(&world) else {
            return;
        };
        let damage = if outcome.landed() {
            let me = rules::Hitter {
                pool: pool.take(&mut s.rng),
                ..crate::skill_use::hitting_with(hitter_with(s, p, weapon), h, rating)
            };
            rules::player_hit(&mut s.rng, me, armor, outcome == Outcome::Critical)
                + armor_taken(s, run.target)
        } else {
            0
        };
        // The first hook is the story's opening.
        if let Some(k) = hooks.get_mut(i + 1) {
            k.weapon = weapon.unwrap_or(0);
        }
        let speed = if h.missile_speed > 0.0 {
            h.missile_speed
        } else {
            35.0
        };
        told_of.push((
            Landing {
                world,
                target: run.target,
                skill,
                outcome,
                damage,
                back: 0,
                index: u32::try_from(i).unwrap_or(0),
                thrown: true,
                anim_hook: h.anim_hook,
                aimed: Some((at, bolt)),
            },
            f64::from(played.hook(h.anim_hook)) / f64::from(ts) + f64::from(centre / speed),
        ));
    }
    let behavior = u.behavior_other[0];
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let mut told = ServerMessage::DoStory(player_event(
        p,
        PhysicsStory {
            bits: BASIC_SWING,
            attacker: id,
            attacker_behavior: crate::skill_use::story_params(
                behavior,
                ts,
                crate::skill_use::moving_cancels(u),
            ),
            attack_context: 0,
            skill,
            hooks,
        },
    ));
    if player_target(s, world, run.target).is_some() {
        pk_harm(s, &mut told, run.target, clock.local.0);
    }
    to_all_seeing(s, net, id, &told);
    for (landing, after) in told_of {
        s.after(clock, after, crate::Timer::Landing(landing));
    }
    swung(s, world, clock.local.0 + next_story_after(&played, ts));
}

/// The kind of a player's swing, for its landing chance: its skill's (a bow's strikes up close are
/// missile attacks, a stave's magic), else a missile when thrown and a melee attack when struck.
fn kind_of<S: Store>(s: &Server<S>, skill: u32, thrown: bool) -> Kind {
    s.skill_table
        .skills
        .get(&skill)
        .and_then(|d| d.kind)
        .unwrap_or(if thrown { Kind::Missile } else { Kind::Melee })
}

/// A basic attack lands: a thrown one's target tells how it came out (with no result when it died
/// on the way), then the hit hurts it; a creature struck goes after the one who struck it.
pub fn lands<S: Store>(s: &mut Server<S>, net: &mut ServerNet, mut l: Landing, clock: Clock) {
    let Some(me) = s.players.get(&l.world).map(|p| p.character) else {
        return;
    };
    let other = player_target(s, l.world, l.target);
    let alive = match other {
        // One gone into portal space by now is not hurt by it, as with a creature's strike.
        Some(o) => s
            .players
            .get(&o)
            .map(|q| q.dying.is_none() && q.trip.is_none() && !is_dead(q)),
        None => s.things.get(l.target).map(crate::things::Thing::alive),
    };
    let Some(alive) = alive else {
        return;
    };
    // A thrown attack whose target has gone out of its thrower's sight meets what stands between;
    // one that would land on a target that has moved since is often missed.
    if l.thrown
        && alive
        && (crate::skill_use::thrown_out_of_sight(s, l.world, l.target)
            || (l.outcome.landed() && crate::skill_use::misses_the_moved(s, l.target, l.aimed)))
    {
        l.outcome = Outcome::Miss;
        l.damage = 0;
    }
    if l.thrown && alive && l.outcome.landed() {
        let on = other.map_or(On::Creature(l.target), On::Player);
        let damage = other.map_or(l.damage, |o| crate::pvp::hit(s, l.world, o, l.damage));
        let harm = crate::effects::answer_harm(s, on, damage, other.is_some());
        (l.damage, l.back) = (harm.left, harm.back);
    }
    let hurts = alive && l.outcome.landed() && l.damage > 0;
    if hurts && other.is_none() {
        crate::treasure::on_hit(s, net, l.world, l.target, clock);
    }
    if alive && l.outcome.landed() && other.is_none() {
        crate::treasure::applied_on_blow(s, net, l.world, l.target, clock);
    }
    if alive && l.outcome.landed() {
        crate::equip::blow_landed(s, net, l.world);
    }
    if l.thrown {
        let hooks = if alive {
            let extra = if l.index > 0 {
                crate::skill_use::story_hook::ATTACK_HOOK
            } else {
                0
            };
            let mut h = StoryHook {
                bits: if hurts { hook::HIT } else { hook::EVADE } | extra,
                target: l.target,
                ..StoryHook::default()
            };
            h.numbers[0] = l.outcome.code().cast_signed();
            h.numbers[1] = l.anim_hook.cast_signed();
            h.numbers[2] = l.index.cast_signed();
            if hurts {
                h.numbers[3] = -l.damage;
            }
            if alive && l.back > 0 {
                h.bits |= ATTACKER_HEALTH;
                h.numbers[4] = -l.back;
            }
            vec![h]
        } else {
            Vec::new()
        };
        let Some(sender) = stamp_of(s, l.target) else {
            return;
        };
        let mut told = ServerMessage::DoStory(ObjectEvent {
            sender,
            action: PhysicsStory {
                bits: BASIC_ARRIVAL,
                attacker: me,
                skill: l.skill,
                hooks,
                ..PhysicsStory::default()
            },
        });
        if other.is_some() {
            pk_harm(s, &mut told, l.target, clock.local.0);
        }
        to_all_seeing(s, net, l.target, &told);
    }
    if let Some(o) = other {
        if hurts {
            hurt_player(s, net, o, me, l.damage, clock);
        }
        if alive {
            crate::effects::harm_back(s, net, me, l.target, l.back, clock);
        }
        if alive && l.outcome.landed() && s.players.get(&o).is_some_and(|q| !is_dead(q)) {
            attack_effects(s, net, &l, On::Player(o), me, clock);
        }
        return;
    }
    if hurts {
        hurt_creature_by_skill(s, net, l.target, (me, me, l.skill), l.damage, clock);
    }
    if alive {
        crate::effects::harm_back(s, net, me, l.target, l.back, clock);
    }
    if alive
        && l.outcome.landed()
        && s.things
            .get(l.target)
            .is_some_and(crate::things::Thing::alive)
    {
        attack_effects(s, net, &l, On::Creature(l.target), me, clock);
    }
    if s.things
        .get(l.target)
        .is_some_and(crate::things::Thing::alive)
    {
        crate::ai::go_after(s, net, l.target, me, clock);
    }
}

/// A blow struck with a weapon lands: each effect the weapon's template names for what it hits
/// ([`crate::item_use::HIT`]) goes on, at the template's spellcraft, by the effect's own chance at
/// it; a slayer among them harms a creature of a superclass it names by its spellcraft times the
/// number with it ([`crate::treasure::slayer_harm`]), told as its own story, and does nothing to
/// anything else. An effect put on is cast by the striker from the weapon.
pub(crate) fn weapon_hit_effects<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    by: u64,
    weapon: u64,
    on: On,
    clock: Clock,
) {
    let Some(list) = s
        .things
        .get(weapon)
        .and_then(|w| s.hit_effects.get(&w.template))
        .cloned()
    else {
        return;
    };
    let by_player = s.players.values().any(|p| p.character == by);
    for e in list {
        if let On::Creature(t) = on {
            if !s.things.get(t).is_some_and(crate::things::Thing::alive) {
                return;
            }
        }
        let Some(kind) = s.effect_table.get(e.state).map(|d| d.kind.clone()) else {
            continue;
        };
        let chance = s.effect_table.chance(e.state, e.spellcraft);
        if chance < 1.0 && !s.rng.chance(chance) {
            continue;
        }
        if let crate::effect_defs::Kind::Slayer(classes) = kind {
            let On::Creature(target) = on else { continue };
            let superclass = s
                .things
                .get(target)
                .and_then(|t| s.catalog.get(t.template))
                .and_then(|t| {
                    t.props
                        .word(yalain_content::props::creature_property::SUPER_CLASS)
                });
            let harm = superclass.map_or(0, |c| {
                crate::treasure::slayer_harm(&classes, c, e.spellcraft)
            });
            if harm > 0 {
                crate::effects::creature_health(s, net, target, -harm, by, clock);
            }
            continue;
        }
        crate::effects::apply_on(
            s,
            net,
            on,
            e.state,
            crate::effects::Cast {
                caster: by,
                spellcraft: e.spellcraft,
                pk: by_player,
                item: weapon,
                ..crate::effects::Cast::default()
            },
            clock,
        );
    }
}

/// The first weapon a creature holds, which its blows are struck with.
fn creature_weapon<S: Store>(s: &Server<S>, creature: u64) -> Option<u64> {
    s.things
        .get(creature)
        .and_then(|t| t.creature.as_ref())
        .and_then(|c| c.weapons.first().copied())
}

/// A creature's blow lands on a player still standing: its weapon's effects for what it hits go on
/// ([`weapon_hit_effects`]).
pub(crate) fn creature_blow_landed<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    creature: u64,
    target: ConnId,
    clock: Clock,
) {
    let standing = s
        .players
        .get(&target)
        .is_some_and(|p| p.trip.is_none() && !is_dead(p));
    if let Some(weapon) = creature_weapon(s, creature).filter(|_| standing) {
        weapon_hit_effects(s, net, creature, weapon, On::Player(target), clock);
    }
}

/// A creature's attack lands on a player still standing: the attack's own target effects go on
/// the player, cast by the creature at its rating in the skill (2017: the records' spellcraft is
/// that rating, 1,975 of creatures' records). Which skill puts on what is the install's (the
/// creatures' basic attacks put on none); a harming missile's effect is its drain, told on its own
/// ([`crate::missiles`]).
pub(crate) fn creature_skill_landed<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    creature: u64,
    skill: crate::missiles::AttackSkill,
    target: ConnId,
    clock: Clock,
) {
    if skill.drains {
        return;
    }
    let standing = s
        .players
        .get(&target)
        .is_some_and(|p| p.trip.is_none() && !is_dead(p));
    let Some(states) = s
        .skill_table
        .skills
        .get(&skill.skill)
        .and_then(|d| d.usage.as_ref())
        .map(|u| u.target_effects.clone())
        .filter(|e| standing && !e.is_empty())
    else {
        return;
    };
    let rating = s
        .things
        .get(creature)
        .and_then(|t| t.creature.as_ref())
        .and_then(|c| c.stats.skills.iter().find(|(k, _)| *k == skill.skill))
        .map_or(1, |(_, r)| (*r).max(1));
    #[allow(clippy::cast_precision_loss)]
    let cast = crate::effects::Cast {
        caster: creature,
        spellcraft: rating as f32,
        ..crate::effects::Cast::default()
    };
    for state in states {
        crate::effects::apply_on(s, net, On::Player(target), state, cast, clock);
    }
}

/// A basic attack that names target effects puts them on what it landed on, at its user's rating
/// in it, as a special's do.
fn attack_effects<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    l: &Landing,
    on: On,
    me: u64,
    clock: Clock,
) {
    let Some(u) = s
        .skill_table
        .skills
        .get(&l.skill)
        .and_then(|d| d.usage.as_ref())
        .filter(|u| !u.target_effects.is_empty())
        .cloned()
    else {
        return;
    };
    let rating = crate::skill_use::rating_of(s, l.world, l.skill);
    crate::skill_use::put_target_effects(s, net, me, &u, on, rating, clock);
}

/// Who a story is from.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Attacker {
    Player(ConnId),
    Thing(u64),
}

/// One swing: its skill and behavior, its time scale, its target and how it came out.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Swing {
    pub skill: u32,
    pub behavior: u32,
    pub time_scale: f32,
    pub target: u64,
    pub outcome: Outcome,
    pub damage: i32,
    /// What the target's effects send back.
    pub back: i32,
}

impl Swing {
    pub(crate) fn hook(&self) -> StoryHook {
        let mut h = StoryHook {
            bits: if self.outcome.landed() && self.damage != 0 {
                hook::HIT
            } else {
                hook::EVADE
            },
            target: self.target,
            ..StoryHook::default()
        };
        // The numbers: the result, the animation hook (1), the target's health change, the
        // attacker's when something goes back.
        h.numbers[0] = self.outcome.code().cast_signed();
        h.numbers[1] = 1;
        h.numbers[3] = -self.damage;
        if self.back > 0 {
            h.bits |= ATTACKER_HEALTH;
            h.numbers[4] = -self.back;
        }
        h
    }
}

/// A swing's story.
pub(crate) fn story<S: Store>(s: &mut Server<S>, who: Attacker, sw: Swing) -> ServerMessage {
    let mut b = BehaviorParams {
        bits: SWING_BEHAVIOR_BITS,
        behavior: sw.behavior,
        time_scale: sw.time_scale,
        ..BehaviorParams::default()
    };
    // Flag 0x400's word (the eighth of the flags followed by a word) is 1; flag 0x200's 0.
    b.words[7] = 1;
    b.words[9] = 0;
    let (sender, attacker) = match who {
        Attacker::Player(world) => {
            let Some(p) = s.players.get_mut(&world) else {
                return ServerMessage::DoStory(ObjectEvent::default());
            };
            p.visual = p.visual.wrapping_add(1);
            (
                ObjectStamp {
                    other_stamp: p.visual,
                    ..p.stamp()
                },
                p.character,
            )
        }
        Attacker::Thing(id) => (crate::inventory::visual(s, id), id),
    };
    ServerMessage::DoStory(ObjectEvent {
        sender,
        action: PhysicsStory {
            bits: BASIC_SWING,
            attacker,
            attacker_behavior: b,
            attack_context: 0,
            skill: sw.skill,
            hooks: vec![
                StoryHook {
                    bits: hook::OPENING,
                    ..StoryHook::default()
                },
                sw.hook(),
            ],
        },
    })
}

/// The next visual stamp of a player or a thing.
pub(crate) fn stamp_of<S: Store>(s: &mut Server<S>, id: u64) -> Option<ObjectStamp> {
    if let Some(p) = s.players.values_mut().find(|p| p.character == id) {
        p.visual = p.visual.wrapping_add(1);
        return Some(ObjectStamp {
            other_stamp: p.visual,
            ..p.stamp()
        });
    }
    s.things
        .get(id)
        .is_some()
        .then(|| crate::inventory::visual(s, id))
}

/// The step of an object's health a share of its greatest is in: a fifth from none to four, each
/// from its edge up to the next (four fifths exactly is in the fifth above it), full health five.
#[must_use]
pub(crate) fn wounded_step(share: f32) -> i32 {
    dereth_primitives::num::floor_to_i32(share.clamp(0.0, 1.0) * WOUNDED_STEPS)
}

/// An object's wounded look as its health moves from one share of its greatest to another: told
/// only when the health crosses into another fifth of its greatest ([`wounded_step`]), or reaches
/// or leaves full health; at or below four fifths the look, how wounded, else its end (2017: as
/// 13,495 of 13,961 changes of a player's health did; of a creature's or a pet's looks in a row,
/// 29,973 of 29,986 were a fifth apart; coming down to four fifths exactly, 14 of 16 told nothing,
/// and coming up to it, 5 of 5 the look).
pub(crate) fn wounded<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    share: f32,
    was: f32,
) {
    if wounded_step(share) == wounded_step(was) {
        return;
    }
    let m = if share <= WOUNDED_AT {
        let Some(sender) = stamp_of(s, id) else {
            return;
        };
        ServerMessage::DoFx(ObjectEvent {
            sender,
            action: Fx {
                fx: WOUNDED_FX,
                scalar: 1.0 - share,
            },
        })
    } else {
        let Some(sender) = stamp_of(s, id) else {
            return;
        };
        ServerMessage::StopFx(ObjectEvent {
            sender,
            action: Word(WOUNDED_FX),
        })
    };
    to_all_seeing(s, net, id, &m);
}

/// A creature takes damage from a player; at no health it dies.
pub fn hurt_creature<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    by: u64,
    damage: i32,
    clock: Clock,
) {
    hurt_creature_as(s, net, id, (by, by), damage, clock);
}

/// A creature takes damage a skill did: as [`hurt_creature_as`], with the harm it remembers as
/// [`crate::ai::harm_noticed`] counts it.
pub(crate) fn hurt_creature_by_skill<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    (by, damager, skill): (u64, u64, u32),
    damage: i32,
    clock: Clock,
) {
    let noticed = crate::ai::harm_noticed(&s.skill_table, skill, damage);
    hurt_creature_noticed(s, net, id, (by, damager), (damage, noticed), clock);
}

/// A creature takes damage from a player, or from its pet (the player and the damager): the hurt is
/// the player's; the health taken, no more than the creature had left, is the damager's part of
/// its kill.
pub(crate) fn hurt_creature_as<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    who: (u64, u64),
    damage: i32,
    clock: Clock,
) {
    hurt_creature_noticed(s, net, id, who, (damage, i64::from(damage)), clock);
}

fn hurt_creature_noticed<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    (by, damager): (u64, u64),
    (damage, noticed): (i32, i64),
    clock: Clock,
) {
    // Its hurter's pets take it on; a pet a player hurt may fight back.
    if damage > 0 {
        crate::pets::owner_hurt(s, by, id, clock.local.0);
        if s.pets.is_pet(id) && by == damager {
            crate::pets::hurt_by_player(s, net, id, by);
        }
    }
    // A player's Facade changes how much of it the creature notices.
    let noticed = s
        .players
        .values()
        .find(|p| p.character == by)
        .map_or(noticed, |p| {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let scaled = (noticed as f64 * crate::combat_perks::noticed(s, p)).round() as i64;
            scaled
        });
    let Some(t) = s.things.get_mut(id) else {
        return;
    };
    #[allow(clippy::cast_precision_loss)]
    let was = t.health as f32 / t.max_health.max(1) as f32;
    let taken = i64::from(damage.clamp(0, t.health.max(0)));
    t.health = (t.health - damage).max(0);
    t.last_hurt = clock.local.0;
    #[allow(clippy::cast_precision_loss)]
    let share = t.health as f32 / t.max_health.max(1) as f32;
    if let Some(c) = t.creature.as_mut() {
        match c.damage_by.iter_mut().find(|(p, _)| *p == by) {
            Some(e) => e.1 += i64::from(damage),
            None => c.damage_by.push((by, i64::from(damage))),
        }
        if taken > 0 {
            match c.taken_by.iter_mut().find(|(p, _)| *p == damager) {
                Some(e) => e.1 += taken,
                None => c.taken_by.push((damager, taken)),
            }
        }
        let now = clock.local.0;
        c.harm
            .retain(|(when, _, _)| now - when < crate::ai::HARM_REMEMBERED);
        c.harm.push((now, by, noticed));
    }
    // Health taken moves the steps of a hurt nearby, ahead of its death's.
    let hurt_at = t.at.filter(|_| taken > 0 && t.creature.is_some());
    let (template, dead) = (t.template, t.health == 0);
    if let Some(at) = hurt_at {
        crate::quests::hurt_near(s, net, (id, template), &at, clock);
    }
    if dead {
        crate::death::creature_dies(s, net, id, by, clock);
    } else {
        wounded(s, net, id, share, was);
    }
}

/// A creature has noticed a player and goes after it: it takes its combat mode.
pub fn creature_engages<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64, _player: u64) {
    let m = crate::arms::stance(s, id);
    // Its weapons drawn with its mode.
    crate::arms::draw(s, net, id, m);
}

/// A creature gives up: it is at peace again.
pub fn creature_calms<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64) {
    // Its weapons put away first, then the monster's mode before peace (2017: 957 of the calms of
    // a creature holding one weapon so).
    let armed = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .is_some_and(|c| !c.weapons.is_empty());
    if armed {
        crate::arms::put_away(s, net, id);
        let m = ServerMessage::DoMode(ObjectEvent {
            sender: crate::inventory::visual(s, id),
            action: Word(mode::MONSTER),
        });
        to_all_seeing(s, net, id, &m);
    }
    let m = ServerMessage::DoMode(ObjectEvent {
        sender: crate::inventory::visual(s, id),
        action: Word(mode::PEACE),
    });
    to_all_seeing(s, net, id, &m);
}

/// The damage of a weapon (a thing in the world): a made one's own, else as its template sets it,
/// under what auras hold on it while it is in hand.
#[must_use]
pub fn weapon_damage<S: Store>(s: &Server<S>, weapon: u64) -> Option<rules::WeaponDamage> {
    let t = s.things.get(weapon)?;
    let own = if let Some((most, variance)) = t.own.made.and_then(|m| m.damage) {
        rules::WeaponDamage { most, variance }
    } else {
        let props = &s.catalog.get(t.template)?.props;
        let most = props.int("Weapon_Damage").filter(|d| *d > 0)?;
        rules::WeaponDamage {
            most: i32::try_from(most).unwrap_or(i32::MAX),
            variance: props.float("Weapon_Variance").unwrap_or(0.0),
        }
    };
    let held = crate::effects::on_thing(s, t);
    Some(rules::WeaponDamage {
        most: crate::effects::held_damage(s, &held, own.most),
        ..own
    })
}

/// What a weapon adds to the chance of a critical, whoever holds it: its template's own
/// `Weapon_CriticalHitMod` and stat 197609's additions on it at their spellcraft (2017: a bow with a
/// 0.03 hit critically 0.084 of 1,137 basic attacks and 0.032 of 3,765 specials, staves with a 0.08
/// 0.127 of 4,117 and 0.075 of 637, against 0.043-0.055 of 9,134 and 0.001 of 5,397 with neither;
/// creatures holding a weapon of 0.17, landed attacks of skills that set none critical 24 of 145
/// times, of skills that set 0.05 68 of 299). No effect on a player was seen to hold the stat.
#[must_use]
pub fn critical_bonus<S: Store>(s: &Server<S>, weapon: Option<u64>) -> f64 {
    let Some(t) = weapon.and_then(|w| s.things.get(w)) else {
        return 0.0;
    };
    let own = s
        .catalog
        .get(t.template)
        .and_then(|c| c.props.float(WEAPON_CRITICAL))
        .map_or(0.0, f64::from);
    own + t
        .enchantments
        .iter()
        .filter_map(|(state, spellcraft)| Some((s.effect_table.get(*state)?, *spellcraft)))
        .flat_map(|(d, spellcraft)| d.changes(spellcraft))
        .filter(|(stat, multiply, _)| *stat == CRITICAL_BONUS && !*multiply)
        .map(|(_, _, by)| f64::from(by))
        .sum::<f64>()
}

/// What a player's weapon and its perks add to the chance of its criticals ([`critical_bonus`],
/// [`crate::combat_perks::critical`]).
#[must_use]
pub fn player_critical<S: Store>(s: &Server<S>, world: ConnId, weapon: Option<u64>) -> f64 {
    critical_bonus(s, weapon)
        + s.players
            .get(&world)
            .map_or(0.0, |p| crate::combat_perks::critical(s, p))
}

/// What the weapon a creature holds adds to the chance of its attacks' criticals: the first one's
/// ([`critical_bonus`]).
#[must_use]
pub fn creature_critical_bonus<S: Store>(s: &Server<S>, creature: u64) -> f64 {
    let weapon = s
        .things
        .get(creature)
        .and_then(|t| t.creature.as_ref())
        .and_then(|c| c.weapons.first().copied());
    critical_bonus(s, weapon)
}

/// A weapon template's own addition to the chance of a critical.
pub const WEAPON_CRITICAL: &str = "Weapon_CriticalHitMod";

/// A player as its hits on creatures are reckoned: its level, the first weapon it wields, what its
/// effects add.
#[must_use]
pub fn hitter<S: Store>(s: &Server<S>, p: &Player) -> rules::Hitter {
    let weapon = crate::skill_use::wielded(s, p.character)
        .first()
        .map(|(i, _)| *i);
    hitter_with(s, p, weapon)
}

/// A player as a blow of this weapon is reckoned.
#[must_use]
fn hitter_with<S: Store>(s: &Server<S>, p: &Player, weapon: Option<u64>) -> rules::Hitter {
    rules::Hitter {
        level: crate::examine::level_of(&p.qualities),
        weapon: weapon.and_then(|w| weapon_damage(s, w)),
        added: crate::effects::damage_added(s, p),
        critical: critical_bonus(s, weapon) + crate::combat_perks::critical(s, p),
        pool: 0,
    }
}

/// The slowest a creature's effects make its attacks: a fifth of their pace (2017's held creatures
/// still attacked, their stories at a fifth of the time scale or more).
pub const SLOWEST_ATTACKS: f32 = 0.2;

/// The pace of a creature's attacks under its effects: its effects' attack speed (a product: a
/// hold's 0 too), of whose slowing the creature takes its template's share, never below a fifth.
/// 2017's creatures told their attacks at the time scale times this pace, and struck that much
/// less often (Still Water on creatures taking 0.7 of it: 544 of 545 stories within the band it
/// gives; Paralyze 98 of 101 on those taking 0.65; stories outside any such effect 54,394 of
/// 56,137 at the plain time scale).
#[must_use]
pub fn attack_pace<S: Store>(s: &Server<S>, id: u64) -> f32 {
    let Some(c) = s.things.get(id).and_then(|t| t.creature.as_ref()) else {
        return 1.0;
    };
    let (add, mult) = crate::effects::creature_modifier(s, id, crate::effects::ATTACK_SPEED);
    let speed = ((1.0 + add) * mult).max(0.0);
    (1.0 - c.stats.speed_resistance * (1.0 - speed)).max(SLOWEST_ATTACKS)
}

/// The pace of a player's attacks under its effects, swung and used alike: its effects' attack
/// speed, never below a fifth. 2017's players told their attacks at the time scale times this
/// (the same session's plain swings against Alacrity at 1.3: 1.30, 1.31, 1.32; Quickening's 1.7
/// over Alacrity in its class 1.70; a Fate Card's 0.3 added on top of them; a hold's 0.21-0.23).
#[must_use]
pub fn player_pace<S: Store>(s: &Server<S>, world: ConnId) -> f32 {
    let Some(p) = s.players.get(&world) else {
        return 1.0;
    };
    let (add, mult) = crate::effects::modifier(
        &s.effect_table,
        &p.play.effects,
        crate::effects::ATTACK_SPEED,
    );
    ((1.0 + add) * mult).max(SLOWEST_ATTACKS)
}

/// The combat delay of all a player wears and wields: each item's own number, as examining it
/// shows it without what is held on it for now (the same weapon showing 14 under Swift Killer
/// was no quicker than at 18 without).
#[must_use]
pub fn delay_worn<S: Store>(s: &Server<S>, world: ConnId) -> i32 {
    let Some(p) = s.players.get(&world) else {
        return 0;
    };
    p.play
        .items
        .iter()
        .filter(|h| h.location != 0)
        .filter_map(|h| s.things.get(h.id))
        .map(|t| {
            let props = s.catalog.get(t.template).map(|x| &x.props);
            crate::made::combat_delay(t.own.made.as_ref(), props)
        })
        .sum()
}

/// A player's time scale, before its effects, at the combat delay it wears and wields (2017: over
/// 43 sets of what was worn and 12,755 swings, 1.2325 - 0.00244 a point, rms 0.012; 1.10 at delays
/// of 50-59, 1.08 at 60-69, 1.05 at 70-79, 1.02 at 80-89; plain swings and all other skills alike;
/// a first-level character's drum of 70 alone 1.057). The delays seen run from 46 to 96, and
/// the bounds are ours: nothing outside what was seen, 1.13 down to 1.00.
#[must_use]
pub fn time_scale_at_delay(delay: i32) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let delay = delay.clamp(0, 1_000) as f32;
    (1.23 - 0.0024 * delay).clamp(1.0, 1.13)
}

/// The time scale of a player's next attack: a tenth about what it wears and wields gives it, at
/// its pace.
pub fn player_time_scale<S: Store>(s: &mut Server<S>, world: ConnId) -> f32 {
    let base = time_scale_at_delay(delay_worn(s, world));
    player_pace(s, world) * base * s.rng.between(0.9, 1.1)
}

/// The damage a player's direct hit on a creature gains from the armor rating the creature's
/// effects have taken away, a point for each point (2017: Rend Armor's 150 at its casters'
/// spellcraft, +144 on the same player's same strikes; Gossamer Flesh's 170, +181; Vacuum's 100,
/// +98; the same gain whatever the creature's plain hits). A change over time is not a hit and
/// gains nothing.
#[must_use]
pub fn armor_taken<S: Store>(s: &Server<S>, id: u64) -> i32 {
    let (add, _) = crate::effects::creature_modifier(s, id, crate::effects::ARMOR_RATING);
    dereth_primitives::num::to_i32((-add).max(0.0).round())
}

/// The armor a player has: the rating each piece it wears or holds shows, what skills have put on a
/// piece in that, and what effects on the player give, an item's own worn effects among them (2017:
/// Encase's 50 alone 51, an Obelisk Ward's 6 alone 5.4, Lumbering Might's 41 alone 45, one effect
/// of each class). No piece's rating shows what the effects on its wearer give, so nothing counts
/// twice. Below nothing under effects that take it away.
///
/// The level table caps it: the worn armor with the effects at the level's armor cap, the shield
/// apart at its shield cap (2017: a character's own profile showed each against its cap, the worn
/// armor with an effect held at the cap at levels 7 to 12, and the hits on it fit the held value).
#[must_use]
pub fn armor_on<S: Store>(s: &Server<S>, world: ConnId) -> f32 {
    armor_with(s, world, true)
}

/// The armor a player has against an attack from a place: its armor ([`armor_on`]), its shield's
/// rating counted only when the attacker stands in the front half of where the player faces
/// (2017: hits from behind on players holding a shield did the shield's worth more, 16.4 of the
/// 18.9 the rule gives over 303 hits, 20.4 of 18.7 with both still; from in front, none).
#[must_use]
pub fn armor_against<S: Store>(
    s: &Server<S>,
    world: ConnId,
    from: Option<&yalain_store::StoredPosition>,
) -> f32 {
    let in_front = match (s.players.get(&world), from) {
        (Some(p), Some(from)) => in_front_of(&p.position, from),
        _ => true,
    };
    armor_with(s, world, in_front)
}

/// Does a place stand in the front half of where a body at another faces?
#[must_use]
pub fn in_front_of(
    at: &yalain_store::StoredPosition,
    other: &yalain_store::StoredPosition,
) -> bool {
    let (dx, dy, _) = crate::ai::offset(at, other);
    // The heading turns clockwise from north (+y), x east.
    let heading = -2.0 * dereth_primitives::num::math::atan2f(at.rotation[3], at.rotation[0]);
    dx * dereth_primitives::num::math::sinf(heading)
        + dy * dereth_primitives::num::math::cosf(heading)
        >= 0.0
}

/// A player's armor, its shield's rating counted or not.
fn armor_with<S: Store>(s: &Server<S>, world: ConnId, shield_counts: bool) -> f32 {
    let Some(p) = s.players.get(&world) else {
        return 0.0;
    };
    let (mut worn, mut shield) = (0, 0);
    for t in p
        .play
        .items
        .iter()
        .filter(|h| h.location != 0)
        .filter_map(|h| s.things.get(h.id))
    {
        let v = crate::requests::item_view(s, t);
        match v.shield {
            Some(rating) if shield_counts => shield += rating,
            Some(_) => {}
            None => worn += v.armor.map(|a| a.0).or(v.rating_given).unwrap_or(0),
        }
    }
    let (add, mult) = crate::effects::modifier(
        &s.effect_table,
        &p.play.effects,
        crate::effects::ARMOR_RATING,
    );
    let level = s.levels.level(crate::examine::level_of(&p.qualities));
    let capped = |value: f32, cap: Option<i32>| match cap.filter(|c| *c > 0) {
        #[allow(clippy::cast_precision_loss)]
        Some(cap) => value.min(cap as f32),
        None => value,
    };
    #[allow(clippy::cast_precision_loss)]
    let (worn, shield) = (worn as f32, shield as f32);
    capped((worn + add) * mult, level.map(|l| l.armor_cap))
        + capped(shield * mult, level.map(|l| l.shield_cap))
}

/// A creature within reach of its target strikes, when its next attack is due: a heal or a buff on
/// itself by its chance ([`crate::missiles::helps`]), else a special at hand by its chance (one that
/// throws a missile looses it even this near), else one of its basic melee and magic attacks
/// drawn by their weights, a bolt of magic cast from where it stands (the plain strike for a
/// creature that names neither). Its basic missiles are for afar.
pub fn creature_strikes<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    target: ConnId,
    clock: Clock,
) {
    let now = clock.local.0;
    let Some(c) = s.things.get(id).and_then(|t| t.creature.as_ref()) else {
        return;
    };
    if now < c.next_attack {
        return;
    }
    let (basic, specials) = crate::missiles::attacks_of(
        &s.skill_table,
        s.creature_rows.skips(c.stats.npc_table.as_deref()),
        &c.stats,
    );
    // In reach it draws among its melee and magic basic attacks: a bolt of magic is cast from
    // where it stands, a missile only from afar.
    let near: Vec<crate::missiles::AttackSkill> = basic
        .into_iter()
        .filter(|a| a.kind != Kind::Missile)
        .collect();
    let distance = s
        .things
        .get(id)
        .and_then(|t| t.at)
        .zip(s.players.get(&target).map(|p| p.position))
        .and_then(|(a, b)| crate::presence::distance(&a, &b))
        .unwrap_or(0.0);
    if crate::missiles::helps(s, net, id, clock) {
        return;
    }
    let pace = attack_pace(s, id);
    // Until what it plays says otherwise: a cycle it does not know.
    let unknown = crate::timings::ends(&crate::timings::unknown(), CREATURE_TIME_SCALE * pace)
        + crate::timings::THING_PAUSE;
    if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
        c.next_attack = now + unknown;
    }
    if let Some(sp) = crate::missiles::pick_special(s, id, &specials, distance, now) {
        if sp.missile {
            crate::missiles::launch(s, net, id, target, sp, true, clock);
        } else {
            let next = creature_strike_with(s, net, id, target, sp, true, clock);
            if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
                c.next_attack = now + next;
            }
        }
        return;
    }
    let stats = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .map(|c| c.stats.clone())
        .unwrap_or_default();
    let skill = crate::missiles::pick_basic(s, &stats, &near)
        .unwrap_or(crate::missiles::CREATURE_ATTACKS[0]);
    if skill.missile {
        crate::missiles::launch(s, net, id, target, skill, false, clock);
        return;
    }
    let next = creature_strike_with(s, net, id, target, skill, false, clock);
    if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
        c.next_attack = now + next;
    }
}

/// A creature strikes its target where it stands with a skill (a special told without the
/// basic-attack flag): the story with its result, the player hurt as a hit reaches it. Returns how
/// long until its next attack may come: its cycle over its time scale and the pause after.
pub fn creature_strike_with<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    target: ConnId,
    skill: crate::missiles::AttackSkill,
    special: bool,
    clock: Clock,
) -> f64 {
    let unknown = crate::timings::ends(&crate::timings::unknown(), CREATURE_TIME_SCALE)
        + crate::timings::THING_PAUSE;
    let Some((pid, outcome, harm)) = creature_blow_on_player(s, id, skill, target) else {
        return unknown;
    };
    // A special with an area reaches every other player and pet in it as well.
    let (players, pets) = if special && skill.radius > 0.0 {
        crate::missiles::area_victims(s, target, skill.radius)
    } else {
        (Vec::new(), Vec::new())
    };
    let others: Vec<(ConnId, u64, Outcome, crate::effects::Harm)> = players
        .into_iter()
        .filter_map(|c| creature_blow_on_player(s, id, skill, c).map(|(p, o, h)| (c, p, o, h)))
        .collect();
    let stats = s
        .things
        .get(id)
        .and_then(|t| t.creature.as_ref())
        .map(|c| c.stats.clone())
        .unwrap_or_default();
    let pets: Vec<(u64, Outcome, crate::effects::Harm)> = pets
        .into_iter()
        .map(|pet| {
            let (o, h) = creature_blow_on_thing(s, id, &stats, skill, pet);
            (pet, o, h)
        })
        .collect();
    let ts = CREATURE_TIME_SCALE * s.rng.between(0.9, 1.1) * attack_pace(s, id);
    let mut st = story(
        s,
        Attacker::Thing(id),
        Swing {
            skill: skill.skill,
            behavior: skill.behavior,
            time_scale: ts,
            target: pid,
            outcome,
            damage: harm.left,
            back: harm.back,
        },
    );
    if let ServerMessage::DoStory(e) = &mut st {
        if special {
            e.action.bits = crate::missiles::SPECIAL;
        }
        let swing = |target, outcome, harm: crate::effects::Harm| Swing {
            skill: skill.skill,
            behavior: skill.behavior,
            time_scale: ts,
            target,
            outcome,
            damage: harm.left,
            back: harm.back,
        };
        e.action.hooks.extend(
            others
                .iter()
                .map(|&(_, p, o, h)| swing(p, o, h).hook())
                .chain(pets.iter().map(|&(t, o, h)| swing(t, o, h).hook())),
        );
    }
    to_all_seeing(s, net, id, &st);
    if OPENS_AFTER_ATTACK.contains(&skill.skill) {
        crate::skill_use::creature_attacked(s, id, clock);
    }
    let played = crate::timings::of_thing(s, id, skill.behavior);
    let lands = crate::timings::lands(&played, 1, ts);
    for (target, _, outcome, harm) in std::iter::once((target, pid, outcome, harm)).chain(others) {
        if outcome.landed() {
            s.after(
                clock,
                lands,
                crate::Timer::CreatureStrikeLands {
                    creature: id,
                    target,
                    harm,
                    skill,
                },
            );
        }
    }
    for (target, outcome, harm) in pets {
        if outcome.landed() {
            s.after(
                clock,
                lands,
                crate::Timer::ThingStrikeLands {
                    by: id,
                    target,
                    skill: skill.skill,
                    harm,
                },
            );
        }
    }
    crate::timings::ends(&played, ts) + crate::timings::THING_PAUSE
}

/// A creature's strike on a player with a skill, rolled: whom it names, how it came out and the
/// harm it does once the player's effects have answered it; none for a player not in the world.
/// Strikes are evaded, never missed.
fn creature_blow_on_player<S: Store>(
    s: &mut Server<S>,
    id: u64,
    skill: crate::missiles::AttackSkill,
    target: ConnId,
) -> Option<(u64, Outcome, crate::effects::Harm)> {
    let c = s.things.get(id).and_then(|t| t.creature.as_ref())?;
    let (natural, variance) = (c.stats.natural_damage, c.stats.natural_variance);
    let threshold = rules::threshold_of(&c.stats);
    let p = s.players.get(&target)?;
    let (pid, my_level) = (p.character, crate::examine::level_of(&p.qualities));
    let critical = skill.critical + creature_critical_bonus(s, id);
    let ratings = crate::ratings::of(s, skill.skill, Rater::Thing(id), Rater::Player(target));
    let outcome = rules::roll_with_critical(
        &mut s.rng,
        Direction::CreatureOnPlayer,
        skill.kind,
        ratings,
        critical,
    );
    let outcome = if outcome == Outcome::Miss {
        Outcome::Evade
    } else {
        outcome
    };
    let more = crate::missiles::effects_add(s, id);
    let damage = if outcome.landed() {
        let from = s.things.get(id).and_then(|t| t.at);
        let armor = armor_against(s, target, from.as_ref());
        rules::creature_hit_on_player(
            &mut s.rng,
            skill.kind,
            rules::Natural {
                damage: natural,
                variance,
                added: skill.added + more,
                factor: skill.factor,
                threshold,
                critical: skill.critical_size,
            },
            my_level,
            armor,
            outcome == Outcome::Critical,
        )
    } else {
        0
    };
    let harm = if outcome.landed() {
        crate::effects::answer_harm(s, On::Player(target), damage, false)
    } else {
        crate::effects::Harm::default()
    };
    Some((pid, outcome, harm))
}

/// A creature's strike reaches its target: the player hurt, and dead if that was the last of its
/// health. One gone into portal space or dead by now is not hurt by it.
pub fn creature_strike_lands<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    creature: u64,
    target: ConnId,
    harm: crate::effects::Harm,
    clock: Clock,
) {
    if let Some(id) = s
        .players
        .get(&target)
        .filter(|p| p.trip.is_none() && !is_dead(p))
        .map(|p| p.character)
    {
        hurt_player(s, net, target, creature, harm.left, clock);
        crate::effects::harm_back(s, net, creature, id, harm.back, clock);
        creature_blow_landed(s, net, creature, target, clock);
    }
}

/// The creatures' attacks after which they are open to a special that exploits openings (their
/// plain and strong melee attacks: 2017's openings followed them, 724 and 611 times).
pub const OPENS_AFTER_ATTACK: [u32; 2] = [1845, 1846];

/// A player loses health (down to none): its health is sent to it when that changed it. Returns
/// its share of health after and before.
pub(crate) fn lose_health<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    damage: i32,
) -> (f32, f32) {
    let Some(p) = s.players.get(&world) else {
        return (1.0, 1.0);
    };
    let max = crate::effects::own_greatest(s, p, quality::HEALTH_MAX).max(1);
    let Some(p) = s.players.get_mut(&world) else {
        return (1.0, 1.0);
    };
    let health = quals::int(&p.qualities, quality::HEALTH).unwrap_or(max);
    let least = i32::from(p.admin.never_say_die);
    let now = (health - damage).clamp(least, max.max(health));
    quals::set_int(&mut p.qualities, quality::HEALTH, now);
    // Only a change is sent: a hit that takes nothing sends no health (2017: 912 of 912 hits with
    // no change of health sent none).
    if now != health {
        progress::send_int(net, world, quality::HEALTH, now);
    }
    #[allow(clippy::cast_precision_loss)]
    let shares = (now as f32 / max as f32, health as f32 / max as f32);
    shares
}

/// [`lose_health`] for tests of what bounds it.
#[doc(hidden)]
pub fn lose_health_for_test<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    damage: i32,
) {
    lose_health(s, net, world, damage);
}

/// A player has been hurt by a creature or another player: with no health left it dies, `by` its
/// killer.
pub fn after_hurt<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    by: u64,
    clock: Clock,
) {
    crate::equip::hit_taken(s, net, world);
    if s.players.get(&world).is_some_and(is_dead) {
        crate::death::player_dies(s, net, world, Some(by), clock);
    }
}

/// A player takes a hit: a creature's melee hit, or another player's.
pub(crate) fn hurt_player<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    by: u64,
    damage: i32,
    clock: Clock,
) {
    let before = s
        .players
        .get(&world)
        .and_then(|p| quals::int(&p.qualities, quality::HEALTH));
    let (share, was) = lose_health(s, net, world, damage);
    // Another player's hit, or its pet's, is that player's.
    let behind = crate::pets::player_behind(s, by);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let id = p.character;
    let behind = behind.filter(|b| *b != id);
    if behind.is_some() {
        let after = quals::int(&p.qualities, quality::HEALTH).unwrap_or(0);
        crate::pvp::harmed(p, quality::HEALTH, before.unwrap_or(after) - after);
    }
    if let Some(b) = behind {
        crate::pets::player_hurt(s, net, (by, b), id, clock.local.0);
    }
    wounded(s, net, id, share, was);
    after_hurt(s, net, world, by, clock);
    crate::effects::answer_attack(s, net, world, by, clock);
}

/// A creature or a pet strikes another thing in its reach (a pet its target, a creature a pet that
/// fights it): with the attack given (a pet's), else when its next attack is due with one of its
/// basic melee attacks drawn by its weights; the story with its result, the target hurt by a hit.
/// A pet whose kind gives its armor takes the hit less that armor, as a player does; any other
/// target takes its level's share.
pub fn thing_strikes_thing<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    target: u64,
    with: Option<crate::missiles::AttackSkill>,
    clock: Clock,
) {
    let now = clock.local.0;
    let Some(c) = s.things.get(id).and_then(|t| t.creature.as_ref()) else {
        return;
    };
    let stats = c.stats.clone();
    let skill = if let Some(w) = with {
        w
    } else {
        if now < c.next_attack {
            return;
        }
        let (basic, _) = crate::missiles::attacks_of(
            &s.skill_table,
            s.creature_rows.skips(stats.npc_table.as_deref()),
            &stats,
        );
        let melee: Vec<crate::missiles::AttackSkill> =
            basic.into_iter().filter(|a| !a.missile).collect();
        crate::missiles::pick_basic(s, &stats, &melee)
            .unwrap_or(crate::missiles::CREATURE_ATTACKS[0])
    };
    let (outcome, harm) = creature_blow_on_thing(s, id, &stats, skill, target);
    let ts = CREATURE_TIME_SCALE * s.rng.between(0.9, 1.1);
    let st = story(
        s,
        Attacker::Thing(id),
        Swing {
            skill: skill.skill,
            behavior: skill.behavior,
            time_scale: ts,
            target,
            outcome,
            damage: harm.left,
            back: harm.back,
        },
    );
    to_all_seeing(s, net, id, &st);
    let played = crate::timings::of_thing(s, id, skill.behavior);
    if with.is_none() {
        if let Some(c) = s.things.get_mut(id).and_then(|t| t.creature.as_mut()) {
            c.next_attack = now + crate::timings::ends(&played, ts) + crate::timings::THING_PAUSE;
        }
    }
    if outcome.landed() {
        s.after(
            clock,
            crate::timings::lands(&played, 1, ts),
            crate::Timer::ThingStrikeLands {
                by: id,
                target,
                skill: skill.skill,
                harm,
            },
        );
    }
}

/// A creature's or a pet's strike on another thing with a skill, rolled: how it came out and the
/// harm it does once the target's effects have answered it. A pet whose kind gives its armor takes
/// the hit less that armor, as a player does; any other target takes its level's share.
pub(crate) fn creature_blow_on_thing<S: Store>(
    s: &mut Server<S>,
    id: u64,
    stats: &yalain_content::CreatureStats,
    skill: crate::missiles::AttackSkill,
    target: u64,
) -> (Outcome, crate::effects::Harm) {
    let their_level = s.things.get(target).map_or(1, crate::things::Thing::level);
    let critical = skill.critical + creature_critical_bonus(s, id);
    let ratings = crate::ratings::of(s, skill.skill, Rater::Thing(id), Rater::Thing(target));
    let outcome = rules::roll_with_critical(
        &mut s.rng,
        Direction::CreatureOnPlayer,
        skill.kind,
        ratings,
        critical,
    );
    let outcome = if outcome == Outcome::Miss {
        Outcome::Evade
    } else {
        outcome
    };
    let natural = rules::Natural {
        damage: stats.natural_damage,
        variance: stats.natural_variance,
        added: skill.added,
        factor: skill.factor,
        threshold: rules::threshold_of(stats),
        critical: skill.critical_size,
    };
    let critical = outcome == Outcome::Critical;
    let damage = match (outcome.landed(), crate::pets::armor_of(s, target)) {
        (false, _) => 0,
        (true, Some(armor)) => rules::creature_hit_on_armor(&mut s.rng, natural, armor, critical),
        (true, None) => rules::creature_hit(&mut s.rng, skill.kind, natural, their_level, critical),
    };
    let harm = if outcome.landed() {
        crate::effects::answer_harm(s, On::Creature(target), damage, false)
    } else {
        crate::effects::Harm::default()
    };
    (outcome, harm)
}

/// A strike between things reaches its target: one dead or gone by now is not hurt by it.
pub fn thing_strike_lands<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    (by, skill): (u64, u32),
    target: u64,
    harm: crate::effects::Harm,
    clock: Clock,
) {
    if s.things
        .get(target)
        .is_some_and(crate::things::Thing::alive)
    {
        crate::pets::struck(s, net, target, (by, skill), harm.left, clock);
        crate::effects::harm_back(s, net, by, target, harm.back, clock);
    }
}
