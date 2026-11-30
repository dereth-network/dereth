//! Death: a creature's death, the experience it is worth, its corpse and what the corpse holds;
//! corpses leaving the world.
//!
//! **The killing blow** (in one tick): the creature's experience is paid in parts, one for each
//! damager by the health it took ([`crate::xp`]): a player's to it, a pet's to its owner, each with
//! "You have gained %1 experience points!" and the totals (a hero is paid the creature's death focus
//! in the same parts: [`crate::focus`]; in a fellowship that shares experience,
//! shared out among the fellows without a text), another creature's to no one; then the killer is
//! told "You have killed the %1." and moves on any quest the kill triggers. Every client that sees
//! the creature sees it dead, wounded, unselectable, in its death pose, playing its death. Its camp's replacement is due after the
//! camp's period. **As its fall ends** its corpse appears where it fell (drawn as the creature,
//! named "Corpse of ..." the creature, its killer recorded, holding what the creature left), the
//! creature itself made passable in the same moment, and **three seconds after that** the creature
//! leaves the world.
//!
//! **The fall** ([`corpse_after`]) is the creature's death as its look plays it in the pose drawn,
//! its body's own clip (not that of a part hung from the body), then [`CORPSE_PAUSE`]; two seconds
//! where the install does not say. Its own physics type with the dead bit makes it passable
//! ([`look::DEAD_BIT`]). (2017: of 10,497 creature deaths, 98.9% came within 0.15 s of the fall's
//! end and the pause, and 332 of the 340 templates seen dying five times or more had their median
//! within 0.1 s of it: a Carnage Shreth's corpse 4.3 s after the death in poses 0 and 3 and 1.8 to
//! 1.9 s in the others, a Revenant Legionary's 1.2 s, a Chaos Berserker's 6.1 s where a part hung
//! from its body plays for 12.4; the dying creature was told its own type with the dead bit,
//! 10,520 of 10,520.)
//!
//! **Boosts** ([`kill_pays`]). What a creature is worth is first what its own effects make of its
//! death experience as it dies; each share a player is paid is then that times the player's
//! factor: what its own effects make of 1, times its Fast Learner, floored. Each effect changes the
//! value by its own flags (added, or multiplying), the top one of each class in turn, highest
//! class first (2017: every one of the 115 kills paid exactly twice the rule fell within an hour
//! its player held an effect that doubles experience; the kills just outside those hours paid the
//! rule).
//!
//! **A creature whose template says it never leaves a corpse** (training dummies among them) falls
//! as any does, is made ethereal and hidden in the same
//! tick, and leaves the world three seconds later: no corpse, so nothing to loot. Its experience,
//! its kill text and the quests its death moves are as any creature's.
//!
//! **No fair fight.** The part of a damager the creature could not reach in its fight (going after
//! it, nothing led to it: no way through the walls, or a closed door it could not open) is held
//! back, from it and its fellows alike, and the player it was for is told once "You receive no
//! experience, since that wasn't a fair fight. Your opponent couldn't even reach you!" in its
//! place among the parts; the other damagers' parts are paid. A killer it could not reach moves no
//! quest on, its corpse holds nothing, and its death changes no kingdom: a round's next creature
//! stands for the kingdom the dead one stood for, and no step a death nearby moves is moved. (2017:
//! 12 such texts, each before the kill text, 11 of 11; a pet's part held back and its owner's other
//! part paid, 2 of 2; a player's own held back and another part of the kill paid to it, 4 of 4; a
//! vault boss killed so did not complete its vault's quest, 8 of 8 uses of the vault's portal after
//! one refused. Of the 7 such corpses opened, the Revenant Legionary's held nothing where 61 of the
//! other 62 of its kind opened held 1 to 3 items; the two Gurog Collaborators whose killer it
//! reached, only a pet not, held an item each. None of the 11 was a guardian's, and no kingdom or
//! round message followed any. Turbine, February 2003: such a kill gives no death effects, and a
//! guardian killed so changes no kingdom.)
//!
//! **What a corpse holds**: the creature's fixed drops at their rates, the named extras of its
//! loot profile at theirs, and as many items again drawn from the profile's items as the
//! profile's count says (counting the extras already in, and not the fixed drops, which come
//! beside the count as the template's bounds on it do). Each item drawn carries what the
//! creature's level gives it of its own ([`crate::treasure`]). (2017: 1,672 of 1,702 corpses whose
//! templates set bounds held their other items within them, against 1,606 counting the fixed
//! drops too.)
//!
//! **Death treasures** ([`yalain_content::DeathTreasure`]): a world's fixed item for a creature's
//! template or its camp, each rolled once at its chance as the corpse is made, on top of all the
//! above and never pushed out of a full corpse. Only a creature a camp keeps leaves one, so they
//! come no faster than the camps make the creatures again; a creature made by a death or an item's
//! use, a pet, or one its camp let go leaves none. A corpse is given an item once, however many
//! rows name it. One that names a quest is rolled instead once for each player who may claim the
//! corpse (its killer, and the killer's fellows in the world) holding that quest where it needs it
//! as the corpse is made: so a quest's item lies on the corpse for each of its holders, and for no
//! one else (players' guides of 2003 and 2004: each fellow of the player who destroyed an outpost's
//! beacon loots one key of its own from the beacon, and only one).
//!
//! **What a treasure item is worth**: its own value is one of the values its world gives treasure
//! of its dropper's level ([`yalain_content::LootTable::values`]), drawn evenly, the nearest level's
//! where its own has none, and selling it pays that; a world that gives no values has the server's
//! own by level band ([`fallback_value_band`]). A rare and a trump of the tarot carry none: selling
//! one pays its template's value. (2017: 5,135 of the 5,205 treasure items recorded dropped carried
//! their own; none of the 44 trumps and 7 rares among them did.)
//!
//! **A corpse leaves the world** by its creature's template's times, for most creatures these: three
//! minutes after it appeared, or fifteen seconds if it can hold nothing (the creature has no loot
//! profile and left nothing); fifteen seconds after it was closed empty, a minute after it was
//! closed with items left, if that is sooner. A creature no player killed (killed by another
//! creature, a pet on its own, anything not a player) leaves a corpse that goes fifteen seconds
//! after it appeared; that it holds nothing is this server's inference from how soon 2017's went,
//! as none was seen opened. One still open when its time comes stays, looked at
//! again each time an empty one's time goes by, and goes at the first such look after it is closed.
//! A player's lasts a minute whatever is done to it.
//!
//! **Who may loot it** ([`may_loot`]): its killer and, in a fellowship that shares loot, the killer's
//! fellows as they stand at that moment. The first to open it ends the rights, as does two minutes
//! after the death, whoever is about by then; so no corpse is ever closed to everyone for longer
//! than that, and it leaves the world when it would have anyway. A creature killed by no player, and
//! a player's own corpse, which holds nothing, are open to all.
//!
//! **A character that leaves the world dead** comes back where a resurrection would take it (its
//! lifestone, else its start point) as it next enters, with no box and nothing to ask for
//! ([`back_after_entry`]); with nowhere to return to, it enters where it fell still dead, and owes
//! its resurrection ([`still_dead_after_entry`]).
//!
//! **A player left dead** with its box up is resurrected ten minutes after it was told it was dead,
//! as if it had asked ([`sent_back`]). This rests on one recording.

use auberean_protocol::physics::{CreateObject, Leave, ObjectEvent, ObjectOnly, Slide, Word};
use auberean_protocol::quality::VisualQuality;
use auberean_protocol::script::{ClientCall, FunctionId, ObjectCall, ScriptArgs};
use auberean_protocol::text::{StringInfo, Variable, VariableValue};
use auberean_protocol::types::{
    BehaviorParams, ObjectStamp, PhysicsDesc, RunningFx, SliderSetting, VisualDesc, WeenieDesc,
};
use auberean_protocol::{queue, ServerMessage};
use auberean_script::args::Arg;
use auberean_script::native_object::TextInfo;
use yalain_net::{BlobKind, ConnId, ServerNet};
use yalain_store::Store;

use crate::combat::to_all_seeing;
use crate::inventory::visual;
use crate::progress::{self, Award};
use crate::things::{Corpse, Kind, Mode, Thing};
use crate::world::Player;
use crate::{quals, session, Clock, Server, Timer};

/// The corpse's template and script package.
pub const CORPSE_TEMPLATE: u32 = 0x4700_0539;
pub const CORPSE_PACKAGE: u32 = 0x182;

/// The property naming the corpse a creature's template leaves in place of the common one, and the
/// one naming what a container's template is filled from.
pub const CORPSE_OVERRIDE: &str = "NPC_CorpseOverrideEntity";
pub const GENERATOR_PROFILE: &str = "GeneratorProfile";

/// The corpse's name ("Corpse of %1") and its variable.
pub const CORPSE_NAME: (u32, u32) = (0x509A_8FF6, 0x2500_0011);
pub const CORPSE_OF: u32 = 0xE4EA_98E6;

/// The corpse's physics type, movement and placement ethereality (low words; the high words 0).
pub const CORPSE_NUMBERS: [i32; 6] = [0x30, 0, 0x0220_0010, 0, 0x0220_0010, 0];

/// Qualities a death changes.
pub mod q {
    pub const DEAD: u32 = 279;
    pub const SELECTABLE: u32 = 624;
    pub const ETHEREAL_LOW: u32 = 3;
    /// An object is not drawn.
    pub const NO_DRAW: u32 = 10;
    pub const PLUNDERER: u32 = 320;
    pub const ORIGINATOR: u32 = 321;
    pub const CLAIMANT: u32 = 322;
    /// An object's name.
    pub const NAME: u32 = 256;
    /// A thing's scale.
    pub use auberean_physics::body::profile::quality::SCALE;
}

/// The death's look.
pub mod look {
    pub const POSE: u32 = 0x4000_001D;
    pub const DEATH: u32 = 0x4100_001F;
    pub const DEAD_MODE: u32 = 0x4100_0005;
    pub const WOUNDED: u32 = 0x4100_0002;
    pub const CORPSE_FX: u32 = 0x4100_0004;
    pub const CORPSE_MODE: u32 = 0x4100_0003;
    pub const SLIDER: u32 = 0x4000_000A;
    /// The bit a dead thing's own physics type takes: it can be walked through.
    pub const DEAD_BIT: i32 = 0x10;
}

/// When the corpse appears after the death where the install does not say how long the creature's
/// fall plays, and when the creature leaves after its corpse, in seconds (2017: a median 1.98 s
/// over every fall; the creature gone a median 3.00 s after its corpse).
pub const CORPSE_AFTER: f64 = 2.0;
pub const LEAVES_AFTER: f64 = 3.0;

/// After a creature's fall ends, when its corpse appears, in seconds (2017: a median 0.03 s at
/// every length of fall, so it is the server's, not the animation's).
pub const CORPSE_PAUSE: f64 = 0.03;

/// When a creature's corpse appears after its death in a pose: as its fall ends ([`crate::timings::fall`])
/// and [`CORPSE_PAUSE`] after; [`CORPSE_AFTER`] where the install does not say.
#[must_use]
pub fn corpse_after<S: Store>(s: &Server<S>, id: u64, pose: f32) -> f64 {
    crate::timings::fall(s, id, pose).map_or(CORPSE_AFTER, |f| f + CORPSE_PAUSE)
}

/// A dead thing's physics type: its own, with the dead bit.
fn dead_type(t: &Thing) -> i32 {
    t.description.numbers[0] | look::DEAD_BIT
}

/// How long after a death its corpse is kept for those with a right to it, in seconds: the game's
/// own corpses stay locked to their killer for 120 s, and open to all once someone has looted them.
pub const LOOT_LOCK: f64 = 120.0;

/// The most items a corpse holds.
pub const MOST_ITEMS: usize = 21;

/// The call that tells a fellow its blow killed a creature whose kill went to another fellow, with
/// the creature's name.
pub const KILLING_BLOW: u32 = 0x8207_002D;

/// Who a creature's kill goes to: the player in the world that did it the most damage (a pet's
/// counted as its owner's), else the one whose blow killed it.
#[must_use]
pub fn credited<S: Store>(s: &Server<S>, id: u64, blow: u64) -> u64 {
    let Some(c) = s.things.get(id).and_then(|t| t.creature.as_ref()) else {
        return blow;
    };
    let mut best: Option<(u64, i64)> = None;
    for (by, dealt) in &c.damage_by {
        if !s.players.values().any(|p| p.character == *by) {
            continue;
        }
        if best.is_none_or(|(_, d)| *dealt > d) {
            best = Some((*by, *dealt));
        }
    }
    best.map_or(blow, |(by, _)| by)
}

/// May this character open or cut this corpse now?
#[must_use]
pub fn may_loot<S: Store>(s: &Server<S>, me: u64, corpse: u64, now: f64) -> bool {
    let Some(c) = s.things.get(corpse).and_then(|t| t.corpse.as_ref()) else {
        return false;
    };
    if c.first_looted_by.is_some() || now >= c.unlocks {
        return true;
    }
    if c.claimant != 0 {
        return c.claimant == me;
    }
    if c.killer == me || c.killer == 0 || s.things.get(c.killer).is_some() {
        return true;
    }
    let f = s.fellowships.of(me);
    f.is_some_and(|i| s.fellowships.list[i].shares_loot()) && f == s.fellowships.of(c.killer)
}

/// A creature dies by a player's blow.
pub fn creature_dies<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    blow: u64,
    clock: Clock,
) {
    if s.pets.is_pet(id) {
        // A pet killed leaves no corpse and no award: it falls and is gone.
        crate::pets::dies(s, net, id, blow, clock);
        return;
    }
    // The kill goes to the player that did the most damage; a fellow of its whose blow killed the
    // creature is told so (2017: 5,038 of 5,362 fellowship kills credited to the most damage; 511
    // of 511 killing-blow calls to a fellow given no kill text).
    let killer = credited(s, id, blow);
    let blow_fellow = (blow != killer
        && s.fellowships
            .of(blow)
            .is_some_and(|f| s.fellowships.of(killer) == Some(f)))
    .then(|| {
        s.players
            .iter()
            .find(|(_, p)| p.character == blow)
            .map(|(w, _)| *w)
    })
    .flatten();
    let Some(t) = s.things.get_mut(id) else {
        return;
    };
    let fell_at = t.at;
    let Some(c) = t.creature.as_mut() else { return };
    if c.mode == Mode::Dead {
        return;
    }
    c.mode = Mode::Dead;
    c.target = None;
    let unfair = c.unreached.contains(&killer);
    let parts = std::mem::take(&mut c.taken_by);
    let unreached = c.unreached.clone();
    let death_effects = c.stats.death_effects.clone();
    let no_corpse = c.stats.never_leaves_corpse;
    let (template, level, death_xp, death_focus, camp, name, group) = (
        t.template,
        c.stats.level,
        c.stats.death_xp,
        c.stats.death_focus,
        c.camp,
        t.facts.name,
        t.facts.group,
    );
    let death_xp = worth_with_effects(s, id, death_xp);
    if let Some(i) = camp {
        crate::fought::record(s, i, &parts);
    }
    // In 2017's order, by the order sent: dead and wounded, the award, then the fall (no longer
    // selectable, the pose's slider, the death behavior), then the kill text, a fellow's killing
    // blow and the quest the kill moves (2017, 8,004 deaths with an award: dead and wounded, award,
    // fall 7,577; the award before the behavior 7,990; the kill text after it 5,382 of 5,386; the
    // killing blow after it 508 of 508 and before the quest's update 43 of 43; the update after
    // the behavior 739 of 747). Unmeasured: what the death makes comes before the fall, the
    // creature's death line, its round and the steps a death nearby moves after the killing blow.
    falls_dead(s, net, id);
    paid_in_parts(
        s,
        net,
        &parts,
        &unreached,
        Worth {
            xp: death_xp,
            focus: death_focus,
            level,
            group,
        },
    );
    // What its death makes is made where it lay, facing as it did, before it comes down.
    if let Some(world) = world_of(s, killer).filter(|_| !unfair) {
        crate::death_spawn::killed(s, net, world, id, template, &death_effects, clock);
    }
    let pose = falls_down(s, net, id, clock);
    if let Some(world) = world_of(s, killer) {
        progress::killed(net, world, name);
    }
    if let Some(w) = blow_fellow {
        let victim = name.map_or_else(Default::default, progress::text);
        let m =
            session::call(KILLING_BLOW, &[crate::chat::text_arg(victim)]).expect("a name packs");
        progress::private(net, w, &m);
    }
    crate::talk::dies(s, net, id, killer);
    if let Some(world) = world_of(s, killer) {
        // A killer the creature could not reach moves no quest on.
        if !unfair {
            let kill = (id, template, camp);
            crate::quests::killed(s, net, world, kill, &death_effects, clock);
        }
    }
    // Nor does it change a kingdom (a round's next creature stands for the dead one's) or move
    // a step a death nearby moves.
    let kingdom = if unfair {
        crate::rounds::kingdom_of(s, id)
    } else {
        world_of(s, killer)
            .and_then(|w| s.players.get(&w))
            .and_then(|p| crate::kingdoms::of(&p.qualities))
    };
    crate::rounds::died(s, net, id, kingdom, clock);
    if let Some(at) = fell_at.filter(|_| !unfair) {
        crate::quests::died_near(s, net, (id, template), &at, clock);
    }
    let after = corpse_after(s, id, pose);
    // Its camp's period runs from when its body leaves the world (2017: 373 of 1,638 timed
    // replacements came exactly 180.0 s after the body left, over 152 landblocks).
    let leaves = if no_corpse {
        NO_CORPSE_LEAVES_AFTER
    } else {
        after + LEAVES_AFTER
    };
    if let Some(i) = camp {
        crate::spawn::died(s, i, id, clock.local.0 + leaves);
        crate::spawn::master_lost(s, net, i);
    }
    if no_corpse {
        unseen(s, net, id);
        s.after(clock, NO_CORPSE_LEAVES_AFTER, Timer::Vanish { id });
        return;
    }
    s.after(
        clock,
        after,
        Timer::Corpse {
            creature: id,
            killer,
            pose,
            after,
        },
    );
}

/// How long after its death a creature that leaves no corpse leaves the world, in seconds.
pub const NO_CORPSE_LEAVES_AFTER: f64 = 3.0;

/// A creature that leaves no corpse, in its death tick: every client that sees it is told it is
/// passable (its own physics type with the dead bit) and not drawn (2017: both together, then gone
/// 3.0 s later, 10 of 10 such deaths).
fn unseen<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64) {
    let Some(value) = s.things.get(id).map(dead_type) else {
        return;
    };
    let ethereal = ServerMessage::UpdateIntVisual(VisualQuality {
        object: visual(s, id),
        quality: q::ETHEREAL_LOW,
        value,
    });
    to_all_seeing(s, net, id, &ethereal);
    let hidden = ServerMessage::UpdateBoolVisual(VisualQuality {
        object: visual(s, id),
        quality: q::NO_DRAW,
        value: 1,
    });
    to_all_seeing(s, net, id, &hidden);
}

/// The world connection of a player in the world, by character.
fn world_of<S: Store>(s: &Server<S>, character: u64) -> Option<ConnId> {
    s.players
        .iter()
        .find(|(_, p)| p.character == character)
        .map(|(w, _)| *w)
}

/// A creature's death experience with what its effects make of it as it dies (a product cut to a
/// whole number); a creature worth nothing stays so.
fn worth_with_effects<S: Store>(s: &Server<S>, id: u64, death_xp: i64) -> i64 {
    if death_xp <= 0 {
        return death_xp;
    }
    crate::effects::chained_long(
        &s.effect_table,
        crate::effects::records_of(s, crate::effects::On::Creature(id)),
        crate::effects::DEATH_EXPERIENCE,
        death_xp,
    )
}

/// What a kill pays a player, from its share: times the player's factor, floored. The factor is
/// what the player's own effects make of 1 ([`crate::effects::chained_float`]) times its Fast
/// Learner, when it holds one; none of either, the share itself.
#[must_use]
pub fn kill_pays<S: Store>(s: &Server<S>, world: ConnId, xp: u64) -> u64 {
    let Some(p) = s.players.get(&world) else {
        return xp;
    };
    let own = crate::effects::chained_float(
        &s.effect_table,
        &p.play.effects,
        crate::effects::KILL_EXPERIENCE,
        1.0,
    );
    let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
    let skills = crate::skills::held(&starting, &p.play.skills);
    let perk = crate::skills::perk_value(
        &s.skill_table,
        &skills,
        crate::skills::perk_kind::FAST_LEARNER,
    );
    if (own - 1.0).abs() < f32::EPSILON && perk.is_none() {
        return xp;
    }
    let factor = (f64::from(own) * perk.unwrap_or(1.0)).max(0.0);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let paid = (xp as f64 * factor).floor() as u64;
    paid
}

/// What a creature's death is worth: its experience and focus, its level, and whether it is a
/// group creature.
#[derive(Debug, Clone, Copy)]
struct Worth {
    xp: i64,
    focus: i32,
    level: i32,
    group: bool,
}

/// A kill's experience and focus, paid in parts in the order its damagers first hurt it: each
/// damager's part (a pet's paid to its owner, any other's to no one) is the creature's experience
/// by the level of the player it is paid to, and its focus, times the health the damager took over
/// all the health taken, rounded to the nearest; in a fellowship that shares experience it is
/// shared out. A part worth nothing is not sent. A part of a damager the creature could not reach
/// is held back, and the player it was for told once that the fight was not fair; the other parts
/// are paid.
fn paid_in_parts<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    parts: &[(u64, i64)],
    unreached: &[u64],
    worth: Worth,
) {
    let all: i64 = parts.iter().map(|(_, t)| *t).sum();
    let mut told: Vec<ConnId> = Vec::new();
    let hurt: Vec<u64> = parts
        .iter()
        .map(|(by, _)| s.pets.by_id.get(by).map_or(*by, |p| p.owner))
        .collect();
    let group = worth.group.then_some(hurt.as_slice());
    for &(by, taken) in parts {
        let owner = s.pets.by_id.get(&by).map_or(by, |p| p.owner);
        let Some(world) = world_of(s, owner) else {
            continue;
        };
        if unreached.contains(&by) {
            if !told.contains(&world) {
                told.push(world);
                progress::unfair(net, world);
            }
            continue;
        }
        if let Some(shares) =
            crate::fellowship::shares(s, owner, worth.xp, worth.level, group, (taken, all))
        {
            let focus = crate::fellowship::focus_shares(s, owner, worth.focus, (taken, all));
            for (w, amount) in shares {
                let f = focus.iter().find(|(x, _)| *x == w).map_or(0, |(_, f)| *f);
                let amount = kill_pays(s, w, amount);
                if amount > 0 || f > 0 {
                    progress::award_with_focus(s, net, w, amount, f, Award::Share);
                }
            }
        } else {
            let own_level = s
                .players
                .get(&world)
                .map_or(1, |p| crate::examine::level_of(&p.qualities));
            let award = crate::xp::kill_award(worth.xp, worth.level, own_level);
            let part = crate::xp::part(award, taken, all);
            let focus = crate::xp::part(i64::from(worth.focus), taken, all);
            let focus = i32::try_from(focus).unwrap_or(i32::MAX);
            let part = kill_pays(s, world, part.cast_unsigned());
            if part > 0 || focus > 0 {
                progress::award_with_focus(s, net, world, part, focus, Award::Part);
            }
        }
    }
}

/// A creature falls, for every client that sees it: dead, wounded ([`falls_dead`]), then no longer
/// selectable, its death pose's slider, its death behavior, and its place standing still
/// ([`falls_down`]). Returns the pose.
pub(crate) fn falls<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    clock: Clock,
) -> f32 {
    falls_dead(s, net, id);
    falls_down(s, net, id, clock)
}

/// A creature is dead, for every client that sees it: its dead flag, then its wounded effect.
fn falls_dead<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64) {
    let dead = ServerMessage::UpdateBoolVisual(VisualQuality {
        object: visual(s, id),
        quality: q::DEAD,
        value: 1,
    });
    to_all_seeing(s, net, id, &dead);
    let fx = ServerMessage::DoFx(ObjectEvent {
        sender: visual(s, id),
        action: auberean_protocol::physics::Fx {
            fx: look::WOUNDED,
            scalar: 1.0,
        },
    });
    to_all_seeing(s, net, id, &fx);
}

/// A dead creature comes down, for every client that sees it: no longer selectable, its death
/// pose's slider, its death behavior, and its place standing still. Returns the pose.
fn falls_down<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64, clock: Clock) -> f32 {
    let unselectable = ServerMessage::UpdateBoolVisual(VisualQuality {
        object: visual(s, id),
        quality: q::SELECTABLE,
        value: 0,
    });
    to_all_seeing(s, net, id, &unselectable);
    // One of the six death poses, a whole number (2017: every creature death so, 0 to 5).
    #[allow(clippy::cast_precision_loss)]
    let pose = s.rng.below(6) as f32;
    let slide = ServerMessage::MoveSlider(ObjectEvent {
        sender: visual(s, id),
        action: Slide {
            slider: look::POSE,
            value: pose,
            time: 0.0,
        },
    });
    to_all_seeing(s, net, id, &slide);
    s.next_context = s.next_context.wrapping_add(1);
    let behave = ServerMessage::PlayBehavior(ObjectEvent {
        sender: visual(s, id),
        action: BehaviorParams {
            bits: BehaviorParams::BEHAVIOR | BehaviorParams::MODE | BehaviorParams::CONTEXT,
            behavior: look::DEATH,
            mode: look::DEAD_MODE,
            context: s.next_context,
            ..BehaviorParams::default()
        },
    });
    to_all_seeing(s, net, id, &behave);
    if let Some(t) = s.things.get_mut(id) {
        t.pose = Some(pose);
    }
    // It stops where it fell: its place told once more, standing still (2017: 9,676 of 11,062
    // deaths, a median 0.07 s after the death, at the same place).
    crate::ai::stands(s, net, id, clock);
    comes_down(s, id, clock);
    pose
}

/// How a dead flier comes down: as anything falls, in meters a second squared, and how often its
/// place is told on the way (2017: 216 Phyntos wasps fell a median 0.97 m, its height in a fight,
/// told a median 3 times from 0.14 s to 0.59 s after the death, a free fall's drop at each, the
/// last on the floor; then the corpse there).
pub const FALL_GRAVITY: f32 = 9.8;
pub const FALL_TOLD_EVERY: f64 = 0.15;

/// How far over its floor a dead body counts as on it, in meters.
const ON_THE_FLOOR: f32 = 0.05;

/// A creature that flies has died: it falls to the floor under it, where its body comes to rest
/// going straight down through the walls, inside as outdoors (2017: 130 fliers that died inside
/// fell a median 0.96 m, their height in a fight, and their corpses lay where walkers' did in the
/// same cell, a median 0.03 m apart). Where the walls cannot read the cell or find nothing under
/// it: outdoors the ground's height there, when known and lower down; else its height in a fight
/// below it.
fn comes_down<S: Store>(s: &mut Server<S>, id: u64, clock: Clock) {
    let Some(t) = s.things.get(id) else {
        return;
    };
    let (template, scale) = (
        t.template,
        t.creature.as_ref().map_or(1.0, |c| c.stats.scale),
    );
    let (Some(at), Some(hover)) = (t.at, s.walls.as_ref().and_then(|w| w.hover(template))) else {
        return;
    };
    let read = s
        .walls
        .as_mut()
        .and_then(|w| w.floor_under(template, scale, &at));
    let ground = || {
        (!crate::presence::indoors(at.cell))
            .then(|| s.ground.as_ref()?.height(at.cell, at.origin))
            .flatten()
    };
    let floor = read.unwrap_or_else(|| {
        ground()
            .filter(|g| *g < at.origin[2])
            .unwrap_or(at.origin[2] - hover.fighting)
    });
    if at.origin[2] - floor <= ON_THE_FLOOR {
        return;
    }
    s.after(
        clock,
        FALL_TOLD_EVERY,
        Timer::DeadFalls {
            id,
            from: at.origin[2],
            floor,
            since: clock.local.0,
        },
    );
}

/// A dead flier's fall goes on: it comes down as far as it has fallen by now, never past its
/// floor, and its place is told; short of the floor, again a moment later.
pub fn falling<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    id: u64,
    (from, floor, since): (f32, f32, f64),
    clock: Clock,
) {
    #[allow(clippy::cast_possible_truncation)]
    let t = (clock.local.0 - since) as f32;
    let z = (from - 0.5 * FALL_GRAVITY * t * t).max(floor);
    let Some(thing) = s.things.get_mut(id) else {
        return;
    };
    let Some(at) = thing.at.as_mut() else {
        return;
    };
    at.origin[2] = z;
    crate::ai::stands(s, net, id, clock);
    if z > floor {
        s.after(
            clock,
            FALL_TOLD_EVERY,
            Timer::DeadFalls {
                id,
                from,
                floor,
                since,
            },
        );
    }
}

/// The corpse's object as clients are told of it, from the corpse's own state: its killer and the
/// one it was, its name, its pose (the pose's slider left out when it is the first pose: 2017's
/// corpses never carried a pose of 0), the look it is drawn with.
#[must_use]
pub fn corpse_create(t: &Thing) -> CreateObject {
    let at = t.at.unwrap_or(yalain_store::StoredPosition {
        cell: 0,
        origin: [0.0; 3],
        rotation: [1.0, 0.0, 0.0, 0.0],
    });
    let (killer, originator) = t
        .corpse
        .as_ref()
        .map_or((0, 0), |c| (c.killer, c.originator));
    let mut sliders = vec![SliderSetting {
        slider: look::SLIDER,
        value: 1.0,
        time: 0.0,
    }];
    if let Some(pose) = t.pose.filter(|p| *p != 0.0) {
        sliders.push(SliderSetting {
            slider: look::POSE,
            value: pose,
            time: 0.0,
        });
    }
    let physics = PhysicsDesc {
        bits: PhysicsDesc::SLIDERS | PhysicsDesc::MODE | PhysicsDesc::POSITION | PhysicsDesc::FX,
        instance_stamp: 0,
        visual_ordering_stamp: t.visual,
        mode: look::CORPSE_MODE,
        sliders,
        fx: vec![
            RunningFx {
                fx: look::WOUNDED,
                scalar: 1.0,
                target: 0,
            },
            RunningFx {
                fx: look::CORPSE_FX,
                scalar: 1.0,
                target: 0,
            },
        ],
        position: crate::player::placement(&at),
        stamps: [1, 0, 0, 0],
        ..PhysicsDesc::default()
    };
    let name = t.named.clone().unwrap_or(StringInfo {
        string_id: CORPSE_NAME.0,
        table_id: CORPSE_NAME.1,
        ..StringInfo::default()
    });
    let mut weenie = crate::player::weenie_with_numbers(
        WeenieDesc {
            mask: WeenieDesc::PACKAGE
                | WeenieDesc::ENTITY
                | WeenieDesc::NAME
                | WeenieDesc::SCALE
                | WeenieDesc::OBJECT_BITS[3]
                | WeenieDesc::OBJECT_BITS[4]
                | WeenieDesc::OBJECT_BITS[5],
            package_id: CORPSE_PACKAGE,
            entity_did: CORPSE_TEMPLATE,
            name,
            scale: t.description.scale.unwrap_or(1.0),
            ..WeenieDesc::default()
        },
        CORPSE_NUMBERS,
    );
    // The originator, the claimant, the killer.
    weenie.objects[3] = originator;
    weenie.objects[4] = t.corpse.as_ref().map_or(0, |c| c.claimant);
    weenie.objects[5] = killer;
    CreateObject {
        id: t.id,
        visual: t.drawn_as.clone().unwrap_or(VisualDesc {
            bits: VisualDesc::PARENT,
            parent: t.description.look,
            ..VisualDesc::default()
        }),
        physics,
        weenie,
    }
}

/// A corpse's name: "Corpse of" the name given (the creature's, from a string table).
#[must_use]
pub fn corpse_name(creature_name: Option<(u32, u32)>) -> StringInfo {
    let mut name = StringInfo {
        string_id: CORPSE_NAME.0,
        table_id: CORPSE_NAME.1,
        ..StringInfo::default()
    };
    if let Some((sid, table)) = creature_name {
        name.variable_count = 1;
        name.variables = vec![Variable {
            id: CORPSE_OF,
            kind: 9,
            value: VariableValue::Nested(Box::new(StringInfo {
                string_id: sid,
                table_id: table,
                ..StringInfo::default()
            })),
        }];
    }
    name
}

/// A dead creature's object as clients are told of it in the seconds before it leaves: as it
/// stood, but in its dead mode and its death pose (the pose's slider left out for the first pose).
#[must_use]
pub fn dead_create(t: &Thing) -> CreateObject {
    let mut o = crate::things::standing_create(t);
    o.physics.bits |= PhysicsDesc::MODE | PhysicsDesc::SLIDERS;
    o.physics.mode = look::DEAD_MODE;
    if let Some(pose) = t.pose.filter(|p| *p != 0.0) {
        o.physics.sliders.push(SliderSetting {
            slider: look::POSE,
            value: pose,
            time: 0.0,
        });
    }
    o
}

/// Whether a treasure item of a template is worth its template's value, with none of its own: a
/// rare, a trump of the tarot, or a gem.
#[must_use]
pub fn keeps_template_value<S: Store>(s: &Server<S>, template: u32) -> bool {
    s.catalog.get(template).is_some_and(|t| {
        let package = t.description.package;
        t.props.flag(crate::treasure::RARE)
            || s.treasure.trumps.contains(&package)
            || s.treasure.gems.contains(&package)
    })
}

/// The values treasure of a creature level draws from in a world that gives none
/// (`[[treasure_value]]`), by the creature's level: each whole number from the least to the most
/// evenly (2017's own values by dropper level, the tenth to the ninetieth percentile of each band:
/// 1-4 under level 10, then 4-11, 10-24, 21-34, 41-84, and 75-156 from level 50).
#[must_use]
pub fn fallback_value_band(level: i32) -> (u32, u32) {
    match level {
        ..=9 => (1, 4),
        10..=19 => (4, 11),
        20..=29 => (10, 24),
        30..=39 => (21, 34),
        40..=49 => (41, 84),
        _ => (75, 156),
    }
}

/// A treasure item of a template that a creature of a level leaves: its own value, one of the
/// world's values for the level drawn evenly, or in a world that gives none one of the server's
/// own by level ([`fallback_value_band`]); 0, none of its own, where it keeps its template's. The
/// value is drawn for every treasure item alike, so one that keeps its template's moves no other
/// draw.
fn treasure_value<S: Store>(s: &mut Server<S>, level: i32, template: u32) -> Option<u32> {
    let value = if s.loot.values.is_empty() {
        let (lo, hi) = fallback_value_band(level);
        lo + u32::try_from(s.rng.below((hi - lo + 1) as usize)).unwrap_or(0)
    } else {
        let values = s.loot.values_at(level);
        values.get(s.rng.below(values.len())).copied().unwrap_or(0)
    };
    Some(if keeps_template_value(s, template) {
        0
    } else {
        value
    })
}

/// A treasure weapon, shield, piece of armor or jewel, once it has drawn its own, is worth its
/// world's unit for its least level (its dropper's base where it drew none), drawn evenly, times
/// one more than the enchantments it drew (2017: 2,187 of 2,482 examined items inside their tier's
/// unit times one more than their enchantments). Nothing changes in a world with no units, for an
/// item of another kind, or for one that keeps its template's value.
pub fn worth_by_units<S: Store>(s: &mut Server<S>, item: u64, base: i32) {
    let Some(t) = s.things.get(item) else {
        return;
    };
    let package = t.description.package;
    if !(s.treasure.equipment.contains(&package) || s.treasure.jewelry.contains(&package))
        || keeps_template_value(s, t.template)
    {
        return;
    }
    let least = t.own.min_level.unwrap_or(base);
    let enchantments = u32::try_from(t.enchantments.len() + t.bonuses.len()).unwrap_or(0);
    let Some((low, high)) = s.loot.unit_at(least) else {
        return;
    };
    let unit = low + u32::try_from(s.rng.below((high - low + 1) as usize)).unwrap_or(0);
    let value = unit.saturating_mul(enchantments + 1);
    if let Some(t) = s.things.get_mut(item) {
        t.value = value;
        if let Some(m) = t.own.made.as_mut() {
            m.value = value;
        }
    }
}

/// A creature's item from outside its profile's draw (a fixed drop, an extra or a death
/// treasure): none of its own, except that a treasure potion is treasure however it comes, with its
/// own value ([`treasure_value`]) and so, once made, its own effect.
fn fixed<S: Store>(s: &mut Server<S>, level: i32, template: u32) -> (u32, Option<u32>) {
    let potion = s
        .catalog
        .get(template)
        .is_some_and(|t| s.treasure.potions.contains(&t.description.package));
    let value = if potion {
        treasure_value(s, level, template)
    } else {
        None
    };
    (template, value)
}

/// What a dead creature leaves: its fixed drops, its profile's extras, the profile's draw (from its
/// items, or its pools for its killer: [`crate::treasure_pools`]), the world's corpse finds its
/// killer and it are let through for ([`corpse_finds`]), its death treasures, and what its own
/// corpse holds ([`corpse_profile`]). Each item is its template and, for treasure (those drawn
/// from the profile, and a treasure potion wherever it comes from: [`fixed`]), its own value
/// ([`treasure_value`]); none for the rest.
pub fn roll_loot<S: Store>(
    s: &mut Server<S>,
    creature: &Thing,
    killer: u64,
    clock: Clock,
) -> Vec<(u32, Option<u32>)> {
    let Some(c) = creature.creature.as_ref() else {
        return Vec::new();
    };
    let level = c.stats.level;
    let mut out: Vec<(u32, Option<u32>)> = Vec::new();
    for (t, rate) in c.stats.trophies.clone() {
        if s.rng.chance(rate) {
            out.push(fixed(s, level, t));
        }
    }
    let name = c.stats.loot_profile.and_then(|v| s.catalog.profile_name(v));
    let pooled = name.is_some_and(|n| crate::treasure_pools::draws_from_pools(s, n));
    let name = name.map(str::to_string);
    let profile = name.as_deref().and_then(|n| s.loot.profile(n)).cloned();
    let trophies = out.len();
    if let Some(p) = profile {
        for (t, rate) in &p.extras {
            if s.rng.chance(*rate) {
                out.push(fixed(s, level, *t));
            }
        }
        let count = s.rng.weighted(p.counts.iter().copied()).unwrap_or(0);
        let min = c
            .stats
            .loot_min
            .and_then(|m| usize::try_from(m).ok())
            .unwrap_or(0);
        let max = c
            .stats
            .loot_max
            .and_then(|m| usize::try_from(m).ok())
            .unwrap_or(MOST_ITEMS);
        let count = count.clamp(min.min(max), max);
        let count = crate::rates::loot_count(&mut s.rng, s.cfg.rates.loot, count);
        let base = crate::treasure::base_of(level, c.stats.loot_quality);
        let race = crate::treasure_pools::race_of(s, killer);
        let profile_name = name.as_deref().unwrap_or_default();
        // The template's trophies are drawn beside the count; the profile's extras are in it.
        if pooled {
            let extras = out.len() - trophies;
            let items = crate::treasure_pools::drawn(
                s,
                profile_name,
                count.saturating_sub(extras),
                base,
                race,
            );
            for t in items {
                let value = treasure_value(s, level, t);
                out.push((t, value));
            }
        }
        while !pooled && out.len() - trophies < count && !p.items.is_empty() {
            #[allow(clippy::cast_precision_loss)]
            let Some(i) = s.rng.weighted(p.items.iter().map(|(_, w)| *w as f32)) else {
                break;
            };
            let value = treasure_value(s, level, p.items[i].0);
            out.push((p.items[i].0, value));
        }
        out.extend(crate::treasure_pools::rare(s, profile_name, base, race).map(|t| (t, None)));
    }
    for t in corpse_finds(s, creature, killer) {
        out.push(fixed(s, level, t));
    }
    let treasures = death_treasures(s, creature, killer, clock);
    let own = corpse_profile(s, creature);
    out.truncate(MOST_ITEMS.saturating_sub(treasures.len() + own.len()));
    for t in treasures.into_iter().chain(own) {
        out.push(fixed(s, level, t));
    }
    out
}

/// The world's corpse finds a dead creature leaves for its killer, one roll each: a find is rolled
/// only for a player's kill, of a creature whose template does not refuse it, at or above its least
/// level and no further below the killer than it allows, and (where it says so) for a killer whose
/// hero skill credits, held and spent, are under its level's cap; its item is drawn evenly from the
/// band of the killer's level. A find whose gates stop it rolls nothing.
fn corpse_finds<S: Store>(s: &mut Server<S>, creature: &Thing, killer: u64) -> Vec<u32> {
    let (Some(c), Some(p)) = (
        creature.creature.as_ref(),
        s.players.values().find(|p| p.character == killer),
    ) else {
        return Vec::new();
    };
    let dropper = c.stats.level;
    let level = crate::examine::level_of(&p.qualities);
    let had = i64::from(crate::skills::hero_credits_had(s, p));
    let cap = s.levels.level(level).map_or(0, |l| l.hero_credit_cap);
    let props = s.catalog.get(creature.template).map(|t| &t.props);
    let finds: Vec<usize> = s
        .loot
        .finds
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            f.never
                .as_deref()
                .is_none_or(|n| !props.is_some_and(|p| p.flag(n)))
                && f.least_level.is_none_or(|l| dropper >= l)
                && f.below_killer.is_none_or(|b| dropper >= level - b)
                && (!f.hero_cap || had < i64::from(cap))
        })
        .map(|(i, _)| i)
        .collect();
    let mut out = Vec::new();
    for i in finds {
        let f = &s.loot.finds[i];
        let (chance, band) = (f.chance, f.band(level).to_vec());
        if band.is_empty() || !s.rng.chance(chance) {
            continue;
        }
        out.push(band[s.rng.below(band.len())]);
    }
    out
}

/// What a creature's corpse holds by its own kind: a template that names its own corpse in place of
/// the common one, where that corpse's template names a generator profile, has the profile's row
/// drawn into its corpse as a chest's is at an opening (a boss's quest item lies on its corpse, as
/// players' guides tell of the bosses whose corpses name one), after all the creature leaves itself.
/// Like the death treasures it is kept whatever the creature leaves, and none of it is treasure.
/// Nothing is drawn for a creature whose corpse names no profile, or whose profile has no row.
fn corpse_profile<S: Store>(s: &mut Server<S>, creature: &Thing) -> Vec<u32> {
    let profile = s
        .catalog
        .get(creature.template)
        .and_then(|t| t.props.word(CORPSE_OVERRIDE))
        .and_then(|c| s.catalog.get(c))
        .and_then(|c| c.props.word(GENERATOR_PROFILE));
    crate::usable::chests::profile_fill(s, profile, None)
        .into_iter()
        .map(|(t, _)| t)
        .collect()
}

/// The death treasures a creature leaves: each of its template's and its camp's rolled once at its
/// chance, each item once; one that names a quest rolled once for each claimant holding it where it
/// needs it ([`claimants`]); none for a creature no camp keeps, unless a world's death spawn row
/// made it (its template's alone, then: what a death makes comes no faster than those deaths).
/// Nothing is drawn for a creature with no row.
fn death_treasures<S: Store>(
    s: &mut Server<S>,
    creature: &Thing,
    killer: u64,
    clock: Clock,
) -> Vec<u32> {
    let camp = creature
        .creature
        .as_ref()
        .and_then(|c| c.camp)
        .and_then(|i| s.spawns.camps.get(i))
        .map(|c| c.id.clone());
    let made_by_a_row = || {
        s.death_spawned
            .values()
            .any(|ids| ids.contains(&creature.id))
    };
    if camp.is_none() && !made_by_a_row() {
        return Vec::new();
    }
    let rows: Vec<(u32, f32, Option<yalain_content::QuestGate>)> = s
        .loot
        .treasures_of(creature.template, camp.as_deref())
        .map(|t| (t.item, t.chance, t.requires))
        .collect();
    let mut out: Vec<u32> = Vec::new();
    let mut once: Vec<u32> = Vec::new();
    for (item, chance, requires) in rows {
        match requires {
            None => {
                if !once.contains(&item) && s.rng.chance(chance) {
                    once.push(item);
                    out.push(item);
                }
            }
            Some(g) => {
                let retry = s.quests.quest(g.quest).map_or(0.0, |d| d.retry);
                let holders = claimants(s, killer)
                    .into_iter()
                    .filter(|w| {
                        s.players.get(w).is_some_and(|p| {
                            crate::item_use::quest_refusal(
                                &p.play.quests,
                                g.quest,
                                g.status,
                                retry,
                                clock.unix,
                            )
                            .is_none()
                        })
                    })
                    .count();
                for _ in 0..holders {
                    if s.rng.chance(chance) {
                        out.push(item);
                    }
                }
            }
        }
    }
    out
}

/// Who may claim a creature's corpse as it is made: its killer, if a player in the world, and the
/// killer's fellows in the world.
fn claimants<S: Store>(s: &Server<S>, killer: u64) -> Vec<ConnId> {
    let Some(me) = world_of(s, killer) else {
        return Vec::new();
    };
    let mut out = vec![me];
    if let Some(f) = s.fellowships.of(killer) {
        out.extend(
            s.fellowships.list[f]
                .fellows
                .iter()
                .filter(|x| x.id != killer)
                .filter_map(|x| world_of(s, x.id)),
        );
    }
    out
}

/// As a creature's fall ends (`after` seconds after its death): the corpse appears where it fell,
/// and the creature is made passable, keeping its own physics type, kingdom and all, with the dead
/// bit.
pub fn corpse_appears<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    creature: u64,
    killer: u64,
    (pose, after): (f32, f64),
    clock: Clock,
) {
    let Some(dead) = s.things.get(creature).cloned() else {
        return;
    };
    let ethereal = ServerMessage::UpdateIntVisual(VisualQuality {
        object: visual(s, creature),
        quality: q::ETHEREAL_LOW,
        value: dead_type(&dead),
    });
    to_all_seeing(s, net, creature, &ethereal);
    let Some(corpse_t) = s.catalog.get(CORPSE_TEMPLATE).cloned().or_else(|| {
        // A corpse looks like the creature whatever its own template says.
        s.catalog.get(dead.template).cloned()
    }) else {
        return;
    };
    let id = s.things.new_id();
    let mut corpse = Thing::of(id, &corpse_t, Kind::Corpse);
    corpse.description = dead.description.clone();
    corpse.description.package = CORPSE_PACKAGE;
    corpse.at = dead.at;
    corpse.instance = 0;
    corpse.visual = 10;
    // A killer the creature could not reach finds nothing on it.
    let unfair = dead
        .creature
        .as_ref()
        .is_some_and(|c| c.unreached.contains(&killer));
    // A kill no player is credited with leaves nothing: one by another creature, or a pet's own,
    // its owner's harm not counting. That is this server's inference: 2017's such corpses went
    // 13-17 s after they appeared, as one that holds nothing does, and none was seen opened. A
    // pet's kill credited to its owner was the owner's, lasting as players' kills do.
    // A character's id, in the world or not: a player's kill even once it has left.
    let by_player = killer & 0xFFFF_0000_0000_0000 == crate::login::PLAYER_ID_BASE;
    let loot = if unfair || !by_player {
        Vec::new()
    } else {
        roll_loot(s, &dead, killer, clock)
    };
    let (level, quality, rot, has_profile) = dead.creature.as_ref().map_or(
        (0, None, yalain_content::CorpseRot::default(), false),
        |c| {
            (
                c.stats.level,
                c.stats.loot_quality,
                c.stats.rot,
                c.stats.loot_profile.is_some(),
            )
        },
    );
    let mut contents = Vec::new();
    for (template, value) in loot {
        if let Some(item) = crate::inventory::make_item(s, template, 1, value.unwrap_or(0)) {
            // A treasure item (one drawn from the profile, or a treasure potion) carries its own.
            if value.is_some() {
                crate::treasure::endow(s, item, level, quality);
                worth_by_units(s, item, crate::treasure::base_of(level, quality));
            }
            contents.push(item);
        }
    }
    let killer_level = s
        .players
        .values()
        .find(|p| p.character == killer)
        .map_or(0, |p| crate::examine::level_of(&p.qualities));
    // One that can hold nothing, or that no player's kill made, goes as a corpse closed empty does.
    let lasts = if !by_player || (contents.is_empty() && !has_profile) {
        rot.empty
    } else {
        rot.untouched
    };
    let group = dead.facts.group;
    let claimant = s.fellowships.of(killer).map_or(0, |i| {
        let Server {
            fellowships, rng, ..
        } = &mut *s;
        fellowships.list[i].next_claimant(group, rng)
    });
    corpse.corpse = Some(Corpse {
        killer,
        originator: creature,
        expires: clock.local.0 + lasts,
        rot,
        creature: dead.template,
        butchered: false,
        killer_level,
        claimant,
        unlocks: clock.local.0 + LOOT_LOCK - after,
        killed_by: Some(killer_name(s, Some(killer))),
        ..Corpse::default()
    });
    corpse.named = Some(corpse_name(dead.facts.name));
    corpse.pose = Some(pose);
    let scale = corpse.description.scale.unwrap_or(1.0);
    let create = ServerMessage::CreateObject(corpse_create(&corpse));
    let at = corpse.at;
    s.things.insert(corpse);
    // What it holds goes in, in the order it was drawn.
    for item in contents {
        let _ = crate::holding::move_item(
            s,
            item,
            crate::holding::Place::Nowhere,
            crate::holding::To::Contents(id),
        );
    }
    if let Some(at) = at {
        let viewers: Vec<_> = s
            .players
            .iter()
            .filter(|(_, p)| crate::presence::in_sight(s.ground.as_deref(), p, at.cell, at.origin))
            .map(|(c, _)| *c)
            .collect();
        for c in viewers {
            net.send(c, queue::EVENT, BlobKind::UNORDERED, create.encode());
            if let Some(p) = s.players.get_mut(&c) {
                p.known.insert(
                    id,
                    crate::presence::Seen {
                        position_stream: net.new_stream(c).unwrap_or(0),
                        head_stream: net.new_stream(c).unwrap_or(0),
                    },
                );
            }
        }
    }
    let name = s
        .things
        .get(id)
        .and_then(|t| t.named.clone())
        .unwrap_or_else(|| corpse_name(None));
    for m in corpse_settles(id, scale, pose, (killer, claimant), creature, name) {
        to_all_seeing(s, net, id, &m);
    }
    s.after(clock, LEAVES_AFTER, Timer::Vanish { id: creature });
}

/// What follows a corpse's object whenever a client is told of it, a creature's or a player's, as it
/// appears or later, in 2017's order (9,601 of 10,856 corpses; 9,934 with the first five in some
/// order): its scale, its two effects, its pose, its mode, then who may claim it (nobody), its
/// killer, the creature or player it was, and its name. Their visual stamps run from 2 to 10, the
/// object's own, as the corpse was made up of them (the name at 10: 10,663 of 10,663 creatures'
/// corpses, 496 of 506 players').
#[must_use]
pub fn corpse_settles(
    id: u64,
    scale: f32,
    pose: f32,
    (killer, claimant): (u64, u64),
    creature: u64,
    name: StringInfo,
) -> Vec<ServerMessage> {
    let at = |n: u16| ObjectStamp {
        id,
        instance_stamp: 0,
        other_stamp: n,
    };
    let fx = |n: u16, fx: u32| {
        ServerMessage::DoFx(ObjectEvent {
            sender: at(n),
            action: auberean_protocol::physics::Fx { fx, scalar: 1.0 },
        })
    };
    let mut out = vec![
        ServerMessage::UpdateFloatVisual(VisualQuality {
            object: at(2),
            quality: q::SCALE,
            value: scale,
        }),
        fx(3, look::WOUNDED),
        fx(4, look::CORPSE_FX),
        ServerMessage::MoveSlider(ObjectEvent {
            sender: at(5),
            action: Slide {
                slider: look::POSE,
                value: pose,
                time: 0.0,
            },
        }),
        ServerMessage::SetMode(ObjectEvent {
            sender: at(6),
            action: Word(look::CORPSE_MODE),
        }),
    ];
    for (n, quality, value) in [
        (7, q::CLAIMANT, claimant),
        (8, q::PLUNDERER, killer),
        (9, q::ORIGINATOR, creature),
    ] {
        out.push(ServerMessage::UpdateInstanceIdVisual(VisualQuality {
            object: at(n),
            quality,
            value,
        }));
    }
    out.push(ServerMessage::UpdateStringInfoVisual(VisualQuality {
        object: at(10),
        quality: q::NAME,
        value: name,
    }));
    out
}

/// A name as its examination shows it, from the string reference the world tells clients.
#[must_use]
pub fn shown_name(i: &StringInfo) -> TextInfo {
    let mut t = TextInfo {
        string_id: i.string_id,
        table: i.table_id,
        has_literal: i.has_literal,
        literal: i.literal.as_ref().map(|l| l.0.clone()),
        ..TextInfo::default()
    };
    for v in &i.variables {
        if let VariableValue::Nested(n) = &v.value {
            t.set_variable(progress::nested(v.id, shown_name(n)));
        }
    }
    t
}

/// A corpse's block (see [`corpse_settles`]), from the corpse as the world keeps it; nothing for a
/// thing that is no corpse.
#[must_use]
pub fn corpse_block(t: &Thing) -> Vec<ServerMessage> {
    let Some(c) = t.corpse.as_ref() else {
        return Vec::new();
    };
    corpse_settles(
        t.id,
        t.description.scale.unwrap_or(1.0),
        t.pose.unwrap_or(0.0),
        (c.killer, c.claimant),
        c.originator,
        t.named.clone().unwrap_or_else(|| corpse_name(None)),
    )
}

/// A thing leaves the world: every client that knows it forgets it and sees it leave. A chest the
/// world made is let go first: its opener is told it closed, and what it holds goes with it.
pub fn vanish<S: Store>(s: &mut Server<S>, net: &mut ServerNet, id: u64) {
    if s.chests.by_id.contains_key(&id) {
        crate::usable::chests::release(s, net, id);
    }
    let Some(t) = s.things.remove(id) else { return };
    let forget = ServerMessage::ForgetObject(ObjectOnly(ObjectStamp {
        id,
        instance_stamp: t.instance,
        other_stamp: 0,
    }))
    .encode();
    let leave = ServerMessage::ObjectLeaves(ObjectEvent {
        sender: ObjectStamp {
            id,
            instance_stamp: t.instance,
            other_stamp: 0,
        },
        action: Leave {
            stamp: t.position_stamp.wrapping_add(1),
        },
    })
    .encode();
    // A creature's weapons go with it: forgotten after it, before it is seen to leave.
    let weapons = t
        .creature
        .as_ref()
        .map(|c| crate::arms::take_out(s, &c.weapons))
        .unwrap_or_default();
    let forget_weapons: Vec<(u64, Vec<u8>)> = weapons
        .iter()
        .map(|(w, instance)| {
            let m = ServerMessage::ForgetObject(ObjectOnly(ObjectStamp {
                id: *w,
                instance_stamp: *instance,
                other_stamp: 0,
            }));
            (*w, m.encode())
        })
        .collect();
    for (conn, p) in &mut s.players {
        if let Some(seen) = p.known.remove(&id) {
            net.send(*conn, queue::EVENT, BlobKind::UNORDERED, forget.clone());
            for (w, m) in &forget_weapons {
                if p.known.remove(w).is_some() {
                    net.send(*conn, queue::EVENT, BlobKind::UNORDERED, m.clone());
                }
            }
            net.send_ephemeral(*conn, queue::EVENT, seen.position_stream, leave.clone());
        }
    }
    crate::follow::target_left(s, net, id);
    // What it held goes with it (its list gone with it, each is its own still), and nothing it
    // lists that is elsewhere now.
    if let Some(c) = t.corpse {
        for item in c.contents {
            let _ = crate::holding::destroy_item(s, item, crate::holding::Place::Kept(id));
        }
    }
}

/// A corpse has been closed: it goes soon, sooner when it is empty, never later than it would have.
pub fn closed<S: Store>(s: &mut Server<S>, corpse: u64) {
    let now = s.last_step.map_or(0.0, |t| t.0);
    if let Some(c) = s.things.get_mut(corpse).and_then(|t| t.corpse.as_mut()) {
        let after = if c.contents.is_empty() {
            c.rot.empty
        } else {
            c.rot.items_left
        };
        c.expires = c.expires.min(now + after);
    }
}

/// Corpses whose time is up leave the world; one that is open or opening is looked at again later.
pub fn expire_corpses<S: Store>(s: &mut Server<S>, net: &mut ServerNet, now: f64) {
    let open: Vec<u64> = s
        .players
        .values()
        .filter_map(|p| p.open_container)
        .chain(crate::inventory::being_opened(s))
        .collect();
    let mut due = Vec::new();
    let corpses: Vec<u64> = s.things.corpses().collect();
    for id in corpses {
        let Some(t) = s.things.get_mut(id) else {
            continue;
        };
        let Some(c) = t.corpse.as_mut().filter(|c| c.expires <= now) else {
            continue;
        };
        if open.contains(&t.id) {
            c.expires = now.max(c.expires + c.rot.empty);
        } else {
            due.push(t.id);
        }
    }
    for id in due {
        vanish(s, net, id);
    }
}

/// What a player's death has come to: who killed it, its pose, its corpse once made, and the
/// chance its effects gave as it died that the death takes no vitae.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dying {
    pub killer: Option<u64>,
    pub pose: f32,
    /// The corpse, once it is made (the client may then ask to be resurrected).
    pub corpse: Option<u64>,
    /// What the player's effects added, as it died, to the chance that the death takes no vitae
    /// ([`vitae_kept_by_effects`]): read then, as its resurrection takes off the effects a death
    /// ends before its vitae is taken.
    pub vitae_kept: f32,
}

/// The quality an effect changes to add to its holder's chance that a death takes no vitae: the
/// quality of Death Hardiness's kind of perk (an effect names a kind of perk as `0x84 << 16 |
/// kind`).
pub const VITAE_KEPT: u32 = 0x84 << 16 | crate::skills::perk_kind::DEATH_HARDINESS;

/// What a player's effects add now to its chance that a death takes no vitae: what they add to
/// [`VITAE_KEPT`] (an effect of 1 spares every death while it runs), none below 0.
#[must_use]
pub fn vitae_kept_by_effects<S: Store>(s: &Server<S>, world: ConnId) -> f32 {
    s.players.get(&world).map_or(0.0, |p| {
        crate::effects::modifier(&s.effect_table, &p.play.effects, VITAE_KEPT)
            .0
            .max(0.0)
    })
}

/// The client functions of a player's death.
pub mod player_fn {
    /// "You died": the last attacker's name.
    pub const DEATH_MESSAGE: u32 = 0x8207_002B;
    /// Who killed the player, told on the player to it and everyone who sees it.
    pub const WHO_KILLED: u32 = 0x8207_0030;
    /// The player's death state (1 dead, 0 alive again).
    pub const DEATH_STATE: u32 = 0x8207_0033;
    /// The client asks to be resurrected.
    pub const RESURRECT: u32 = 0x8207_000E;
}

/// What killed a player that no creature killed ("misadventure").
pub const MISADVENTURE: (u32, u32) = (0x8A15_568C, 0x2500_0015);

/// The look of a player's death and return.
pub mod player_look {
    /// The death behavior's flags beside behavior, mode and context (0x40, 0x80, 0x4_0000, each
    /// with a word of 1).
    pub const DEATH_FLAGS: u32 = 0x4_00C0;
    /// The return: its behavior and its flag (0x8_0000, a word of 1).
    pub const REVIVE: u32 = 0x4100_0085;
    pub const REVIVE_FLAG: u32 = 0x8_0000;
}

/// When a player's corpse is made after its death (2017: 10.07 s for a human or tumerok body; a
/// lugian's in most poses 5.09 s).
pub const PLAYER_CORPSE_AFTER: f64 = 10.07;

/// The vitae a resurrection takes, and the share of health and vigor a player returns with (2017:
/// 191 of 191 resurrections took 5; 202 of 202 returned at 0.75 of the greatest health).
pub const VITAE_LOST: f32 = 5.0;
pub const RETURNS_WITH: f32 = 0.75;

/// How long a player may sit dead with its box up, in seconds, before the server resurrects it as if
/// it had asked (2017: one recording, 599.99 s after it was told it was dead, with no request; the
/// longest wait of the 227 that asked was 251.3 s).
pub const SENT_BACK_AFTER: f64 = 600.0;

/// How long after it comes out of portal space at its lifestone a resurrected player may move
/// again, in seconds. Its client holds it still for as long as it has been frozen more often than
/// freed: its death froze it, and so did the trip, whose freeze the drawn scene lifts; the death's
/// is lifted now (2017: 137 of 138 returns lifted a freeze twice or more; the first that did not
/// answer a drawn scene came a median 2.94 s after the exit, 2.59 to 3.04 s for 80% of 133, first
/// in its tick, ahead of any aura's pulse, in 132 of 133).
pub const MOVES_AFTER_RETURN: f64 = 2.94;

/// How long after its description a character that left the world dead comes back (2017: 1.43 s,
/// 1 of 1).
pub const BACK_AFTER_ENTRY: f64 = 1.43;

/// The vitae cost table's saved state.
pub const VITAE_COSTS: u32 = 0x7000_1BE6;

/// Read the vitae cost table's graph: its map, the cost of each level from 1.
///
/// # Errors
/// The map is missing.
pub fn vitae_costs_from_state(
    lib: &auberean_script::library::Library,
    g: &auberean_script::graph::Graph,
) -> Result<Vec<u64>, String> {
    use auberean_script::native_object::Item;
    let nav = crate::start::Nav::new(lib, g);
    let root = nav.object(g.root().ok_or("an empty graph")?)?;
    nav.items(nav.field(root, "m_map")?)?
        .into_iter()
        .map(|i| match i {
            Item::Long(v) => Ok(v),
            Item::Word(v) => Ok(u64::from(v)),
            other => Err(format!("{other:?} in the vitae cost table")),
        })
        .collect()
}

/// The vitae quality and the experience still to earn to raise it.
pub mod vitae_q {
    pub const VITAE: u32 = 286;
    pub const XP_TO_RAISE: u32 = 316;
}

/// The least vitae a player of a level may have: none lost below level 6, else 3 less a level
/// from 100, between 60 and 99 (the library's death rules).
#[must_use]
pub fn min_vitae(level: i32) -> f32 {
    if level < 6 {
        return 100.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let v = (100 - 3 * (level - 1)) as f32;
    v.clamp(60.0, 99.0)
}

/// The experience to earn to raise vitae by one, at a level and vitae: the level's cost (its row
/// of the vitae cost table) times the vitae's share, rounded, at least 1 (the library's death
/// rules); none at full vitae.
#[must_use]
pub fn xp_to_raise(costs: &[u64], level: i32, vitae: f32) -> Option<u64> {
    if !(1.0..100.0).contains(&vitae) {
        return None;
    }
    let row = usize::try_from(level - 1)
        .ok()
        .and_then(|i| costs.get(i).copied())
        .unwrap_or(1_000_000);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let x = (row as f64 * f64::from(vitae) / 100.0 + 0.5) as u64;
    Some(x.max(1))
}

fn player_stamp(p: &mut Player) -> ObjectStamp {
    p.visual = p.visual.wrapping_add(1);
    ObjectStamp {
        other_stamp: p.visual,
        ..p.stamp()
    }
}

/// What killed a player, as its death names it: a creature by its name, another player by its name
/// as the world writes it (2017: `Sighclops [M]`, the killer's own name with its mark, 1 of 1), else
/// misadventure.
fn killer_name<S: Store>(s: &Server<S>, killer: Option<u64>) -> TextInfo {
    let Some(k) = killer else {
        return progress::text(MISADVENTURE);
    };
    if let Some(w) = crate::social::world_of(s, k) {
        return crate::social::name_text(&crate::social::name_of(s, w));
    }
    progress::text(
        s.things
            .get(k)
            .and_then(|t| t.facts.name)
            .unwrap_or(MISADVENTURE),
    )
}

/// A player dies: in one tick a craft under way cut short; for everyone who sees it, it is dead and
/// wounded; its death message (the last attacker's name); then for everyone who sees it, its killer
/// announced, unselectable, stopped if a movement order still held, in a death pose, playing its
/// death; a creature that killed it may play its victory. Its corpse is made ten seconds later.
pub fn player_dies<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    killer: Option<u64>,
    clock: Clock,
) {
    let Some(p) = s.players.get(&world) else {
        return;
    };
    if p.dying.is_some() {
        return;
    }
    let me = p.character;
    // A pet's kill is its owner's.
    let by_player = killer
        .and_then(|k| crate::pets::player_behind(s, k))
        .is_some_and(|k| k != me && crate::social::world_of(s, k).is_some());
    crate::pk_points::died(s, world, by_player, clock.local.0);
    crate::places::walk_cut_short(s, net, world);
    // Its quests that fail when it dies fail first (2017: in the death's tick, before its
    // message).
    crate::quests::died(s, net, world, clock);
    // A craft under way is cut short before the message (2017: 1 of 1).
    crate::craft::interrupt(s, net, world);
    // Dead and wounded before its message, who killed it after (2017, by the order sent, 220
    // deaths: the dead flag before the message 211 of 211, the wounded look 219 of 219; who killed
    // it, unselectable, the pose's slider and the death after it, each 219 or 220 of as many). Its
    // fellows are told it died after its dead flag: it itself before its wounded look, the others
    // after (2017: after the flag 392 of 392; its own before its look 130 of 130, the others'
    // after 262 of 262).
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let dead = ServerMessage::UpdateBoolVisual(VisualQuality {
        object: player_stamp(p),
        quality: q::DEAD,
        value: 1,
    });
    let wounded = ServerMessage::DoFx(ObjectEvent {
        sender: player_stamp(p),
        action: auberean_protocol::physics::Fx {
            fx: look::WOUNDED,
            scalar: 1.0,
        },
    });
    to_all_seeing(s, net, me, &dead);
    crate::fellowship::died_told_itself(s, net, me);
    to_all_seeing(s, net, me, &wounded);
    crate::fellowship::died_told_others(s, net, me);
    let name = killer_name(s, killer);
    let said = session::call(
        player_fn::DEATH_MESSAGE,
        &[crate::chat::text_arg(name.clone())],
    )
    .expect("packs");
    progress::private(net, world, &said);
    // After the message (2017: first in 114 of 115 deaths that end an attack), a follow ends
    // ("Stopped following.", 8 of 8), a skill's use under way is cut short as interrupted (the
    // use over, then why, 46 of 57), and a run of basic attacks ends: failed as interrupted, then
    // not attacking (79 of 85).
    crate::follow::died(s, net, world);
    // A use held for the special goes with it.
    crate::skill_use::held_use_dropped(s, world);
    crate::skill_use::interrupt(s, net, world, crate::skill_use::refusal::INTERRUPTED, clock);
    if s.players
        .get_mut(&world)
        .and_then(|p| p.attacking.take())
        .is_some()
    {
        progress::private(
            net,
            world,
            &crate::combat::failed(crate::combat::error::INTERRUPTED),
        );
        progress::private(net, world, &crate::combat::attack_state(false));
    }
    // So is an item's use.
    crate::item_use::cut_short(s, net, world);
    #[allow(clippy::cast_precision_loss)]
    let pose = s.rng.below(6) as f32;
    s.next_context = s.next_context.wrapping_add(1);
    let context = s.next_context;
    let vitae_kept = vitae_kept_by_effects(s, world);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    crate::pvp::died(p);
    p.dying = Some(Dying {
        killer,
        pose,
        corpse: None,
        vitae_kept,
    });
    let id = p.character;
    let who = ServerMessage::VisualObjectCall(ObjectCall {
        object: player_stamp(p),
        call: ClientCall {
            function: FunctionId(player_fn::WHO_KILLED),
            args: Some(
                ScriptArgs::from_values(&[
                    crate::chat::text_arg(name),
                    Arg::LongInt(killer.unwrap_or(0)),
                ])
                .expect("packs"),
            ),
        },
    });
    let unselectable = ServerMessage::UpdateBoolVisual(VisualQuality {
        object: player_stamp(p),
        quality: q::SELECTABLE,
        value: 0,
    });
    // A movement order still holding (closing in on what it attacked, turning to it) is stopped
    // where it fell, under that order's stamp.
    let stop = p.move_in_force.then(|| crate::places::stop_order(p));
    let tick = [who, unselectable]
        .into_iter()
        .chain(stop)
        .chain(posed_dead(p, pose, context));
    for m in tick {
        to_all_seeing(s, net, id, &m);
    }
    // Its pets die with it, in its death tick.
    crate::pets::owner_dies(s, net, id, clock);
    // A creature that killed it may play its victory over it.
    if let Some(k) = killer {
        crate::ai::victory(s, net, k, clock);
    }
    s.after(clock, PLAYER_CORPSE_AFTER, Timer::PlayerCorpse { world });
}

/// A player's death pose and its death behavior, into its dead mode.
fn posed_dead(p: &mut Player, pose: f32, context: u32) -> [ServerMessage; 2] {
    let slide = ServerMessage::MoveSlider(ObjectEvent {
        sender: player_stamp(p),
        action: Slide {
            slider: look::POSE,
            value: pose,
            time: 0.0,
        },
    });
    let mut b = BehaviorParams {
        bits: BehaviorParams::BEHAVIOR
            | BehaviorParams::MODE
            | player_look::DEATH_FLAGS
            | BehaviorParams::CONTEXT,
        behavior: look::DEATH,
        mode: look::DEAD_MODE,
        context,
        ..BehaviorParams::default()
    };
    // The words of flags 0x80, 0x40 and 0x4_0000.
    b.words[2] = 1;
    b.words[3] = 1;
    b.words[4] = 1;
    let behave = ServerMessage::PlayBehavior(ObjectEvent {
        sender: player_stamp(p),
        action: b,
    });
    [slide, behave]
}

/// Ten seconds after a player's death: frozen, its vigor gone, dead as far as its client knows
/// (which may now ask to be resurrected), and its corpse made where it fell: an empty corpse that
/// looks like the player, named for it, which rots a minute later.
pub fn player_corpse<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    clock: Clock,
) {
    told_dead(s, net, world, clock, false);
}

/// [`player_corpse`]; `again`, for a character dead again as it enters, takes the corpse of its
/// death still lying where it is as its corpse rather than making one.
fn told_dead<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    clock: Clock,
    again: bool,
) {
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let Some(d) = p.dying.filter(|d| d.corpse.is_none()) else {
        return;
    };
    progress::private(net, world, &session::movement_frozen(true));
    quals::set_int(&mut p.qualities, crate::player::quality::VIGOR, 0);
    progress::send_int(net, world, crate::player::quality::VIGOR, 0);
    progress::private(
        net,
        world,
        &session::call(player_fn::DEATH_STATE, &[Arg::Int(1)]).expect("packs"),
    );
    let (character, at, look, name, sex) = (
        p.character,
        p.position,
        p.look.clone(),
        p.name.clone(),
        p.sex,
    );
    let lying = again
        .then(|| {
            s.things.placed().find(|t| {
                t.at == Some(at) && t.corpse.as_ref().is_some_and(|c| c.originator == character)
            })
        })
        .flatten()
        .map(|t| t.id);
    if let Some(id) = lying {
        if let Some(p) = s.players.get_mut(&world) {
            p.dying = Some(Dying {
                corpse: Some(id),
                ..d
            });
        }
        s.after(
            clock,
            SENT_BACK_AFTER,
            Timer::SentBack { world, corpse: id },
        );
        return;
    }
    // A player's corpse is the corpse template's object drawn as the player.
    let corpse_t =
        s.catalog
            .get(CORPSE_TEMPLATE)
            .cloned()
            .unwrap_or_else(|| yalain_content::Template {
                id: CORPSE_TEMPLATE,
                description: yalain_content::Description {
                    name_text: None,
                    package: CORPSE_PACKAGE,
                    look: 0,
                    enter_fx: 0,
                    scale: Some(1.0),
                    name: Some(CORPSE_NAME),
                    numbers: CORPSE_NUMBERS,
                    source: "the corpse template".into(),
                },
                facts: yalain_content::Facts::default(),
                props: yalain_content::Props::default(),
            });
    let id = s.things.new_id();
    let mut corpse = Thing::of(id, &corpse_t, Kind::Corpse);
    corpse.description.package = CORPSE_PACKAGE;
    corpse.at = Some(at);
    corpse.instance = 0;
    corpse.visual = 10;
    corpse.corpse = Some(Corpse {
        killer: d.killer.unwrap_or(0),
        originator: character,
        contents: Vec::new(),
        expires: clock.local.0 + yalain_content::CorpseRot::PLAYER.untouched,
        rot: yalain_content::CorpseRot::PLAYER,
        creature: 0,
        butchered: false,
        killer_level: 0,
        killed_by: Some(killer_name(s, d.killer)),
        ..Corpse::default()
    });
    // Drawn as the player, "Corpse of" the character's name as the world shows it.
    corpse.drawn_as = Some(look);
    corpse.pose = Some(d.pose);
    let mut named = corpse_name(None);
    named.variable_count = 1;
    named.variables = vec![Variable {
        id: CORPSE_OF,
        kind: 9,
        value: VariableValue::Nested(Box::new(StringInfo {
            has_literal: 1,
            literal: Some(auberean_protocol::text::WideString(
                crate::player::world_name(&name, sex)
                    .encode_utf16()
                    .collect(),
            )),
            ..StringInfo::default()
        })),
    }];
    corpse.named = Some(named);
    let create = corpse_create(&corpse);
    s.things.insert(corpse);
    if let Some(p) = s.players.get_mut(&world) {
        p.dying = Some(Dying {
            corpse: Some(id),
            ..d
        });
    }
    let m = ServerMessage::CreateObject(create);
    let viewers: Vec<_> = s
        .players
        .iter()
        .filter(|(_, q)| crate::presence::in_sight(s.ground.as_deref(), q, at.cell, at.origin))
        .map(|(c, _)| *c)
        .collect();
    for c in viewers {
        net.send(c, queue::EVENT, BlobKind::UNORDERED, m.encode());
        if let Some(q) = s.players.get_mut(&c) {
            q.known.insert(
                id,
                crate::presence::Seen {
                    position_stream: net.new_stream(c).unwrap_or(0),
                    head_stream: net.new_stream(c).unwrap_or(0),
                },
            );
        }
    }
    let block = s.things.get(id).map(corpse_block).unwrap_or_default();
    for m in block {
        to_all_seeing(s, net, id, &m);
    }
    s.after(
        clock,
        SENT_BACK_AFTER,
        Timer::SentBack { world, corpse: id },
    );
}

/// Ten minutes after a player's client was told it was dead: still dead of the same death, it is
/// resurrected as if it had asked.
pub fn sent_back<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    corpse: u64,
    clock: Clock,
) {
    let waiting = s
        .players
        .get(&world)
        .is_some_and(|p| p.trip.is_none() && p.dying.is_some_and(|d| d.corpse == Some(corpse)));
    if waiting {
        // Sent back to its lifestone: an offer it left unanswered is not taken up for it.
        crate::resurrections::declined(s, world);
        resurrect(s, net, world, clock);
    }
}

/// A dead player's client asks to be resurrected (only once its corpse is made): for everyone who
/// sees it, set standing at peace at once (2017: the mode set 223 of 227 resurrections, played 0);
/// what its death ended taken off, each appearance stopped with its record; the protection's glow,
/// then the protection (see `effects`), then, into portal space, the arrival's effect (2017, by
/// send order: the mode before the first removal 182 of 182 that set it, the stops before the
/// protection's add 206 of 206, the last stop followed by the glow, the add and the arrival's
/// effect 201 of 206); a second and a half later it is back at the lifestone it is bound to (or,
/// never bound, the nearest lifestone the world has, else its start point, else where it fell;
/// [`crate::places::resurrection_place`]), with 5 vitae less and
/// three quarters of its health and vigor, and free to move again a moment later
/// ([`moves_again`]).
pub fn resurrect<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, clock: Clock) {
    let Some(p) = s.players.get(&world) else {
        return;
    };
    if !p.dying.is_some_and(|d| d.corpse.is_some()) || p.trip.is_some() {
        s.unhandled
            .note("a resurrection asked for by a player not dead");
        return;
    }
    if let Some(offer) = s.players.get_mut(&world).and_then(|p| p.offer.take()) {
        crate::resurrections::rises(s, net, world, offer, clock);
        return;
    }
    let to = crate::places::resurrection_place(s, world);
    // Standing first, then what a death ends goes, then it glows and is protected for three
    // minutes, before portal space.
    stands_at_peace(s, net, world);
    crate::effects::resurrected(s, net, world);
    glows(s, net, world);
    crate::effects::protect(s, net, world, clock);
    crate::places::resurrection_trip(s, net, world, to, clock);
}

/// Back at its lifestone a moment ago, a player may move again: the freeze its death put on is
/// lifted, whatever has happened since, so that each freeze it was given is lifted once.
pub fn moves_again<S: Store>(s: &Server<S>, net: &mut ServerNet, world: ConnId) {
    if s.players.contains_key(&world) {
        progress::private(net, world, &session::movement_frozen(false));
    }
}

/// For everyone who sees it, a player coming back is set standing at peace.
pub(crate) fn stands_at_peace<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let id = p.character;
    let peace = ServerMessage::SetMode(ObjectEvent {
        sender: player_stamp(p),
        action: auberean_protocol::physics::Word(crate::combat::mode::PEACE),
    });
    to_all_seeing(s, net, id, &peace);
}

/// For everyone who sees it, a player coming back glows: the lifestone protection's appearance,
/// which stays until the protection ends.
fn glows<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    let Some(glow) = crate::effects::lifestone_protection(&s.effect_table).map(|k| k.fx) else {
        return;
    };
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let id = p.character;
    let fx = ServerMessage::DoFx(ObjectEvent {
        sender: player_stamp(p),
        action: auberean_protocol::physics::Fx {
            fx: glow,
            scalar: 1.0,
        },
    });
    to_all_seeing(s, net, id, &fx);
}

/// A character that left the world dead, entered where it returns to (its lifestone, else its
/// start point) and at no health, comes back where it stands: what its death ends taken off, protected, its vitae, health and
/// vigor, alive as far as its client knows, standing, glowing, playing its return. Its client was
/// never told it was dead, so no box is up and it asks for nothing. Our choice, on one recording:
/// the one such entry of 434, of a character that died during its own log-off, 1.43 s after its
/// description and at the place of its two resurrections before. Logging off with the box up, a
/// client gone while dead and a restart while dead are unrecorded, and take the same way. It is
/// kept at once, so a server that stops now does not take its vitae again. One with nowhere to
/// return to is dead again instead ([`still_dead_after_entry`]).
pub fn back_after_entry<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    clock: Clock,
) {
    // Its effects as it enters stand for those it died with, read before what a death ends goes.
    let vitae_kept = vitae_kept_by_effects(s, world);
    crate::effects::resurrected(s, net, world);
    crate::effects::protect(s, net, world, clock);
    returns_sparing(s, net, world, 0.0, vitae_kept);
    stands_at_peace(s, net, world);
    glows(s, net, world);
    returned(s, net, world);
    crate::world::keep_player(s, world);
}

/// A character that left the world dead with nowhere to return to (never bound, no lifestone near
/// where it fell, and no start point for its race in this world), entered where it fell and at no
/// health, is dead there again: for everyone who sees it, dead, unselectable, posed and playing its
/// death; then at once what ten seconds after a death brings, its client told it is dead (its box
/// up), frozen, its vigor gone, and an empty corpse made where it lies, unless that of its death
/// still lies there. It still owes its resurrection: asked for, offered by another player, or ten
/// minutes on, as after any death. Logging off never brings it back by itself where it fell. Our
/// choice: 2017 shows no death of a character never bound.
pub fn still_dead_after_entry<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    clock: Clock,
) {
    if !s
        .players
        .get(&world)
        .is_some_and(|p| p.dying.is_none() && crate::combat::is_dead(p))
    {
        return;
    }
    #[allow(clippy::cast_precision_loss)]
    let pose = s.rng.below(6) as f32;
    s.next_context = s.next_context.wrapping_add(1);
    let context = s.next_context;
    let vitae_kept = vitae_kept_by_effects(s, world);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    p.dying = Some(Dying {
        killer: None,
        pose,
        corpse: None,
        vitae_kept,
    });
    let id = p.character;
    let dead = ServerMessage::UpdateBoolVisual(VisualQuality {
        object: player_stamp(p),
        quality: q::DEAD,
        value: 1,
    });
    let unselectable = ServerMessage::UpdateBoolVisual(VisualQuality {
        object: player_stamp(p),
        quality: q::SELECTABLE,
        value: 0,
    });
    let tick = [dead, unselectable]
        .into_iter()
        .chain(posed_dead(p, pose, context));
    for m in tick {
        to_all_seeing(s, net, id, &m);
    }
    told_dead(s, net, world, clock, true);
}

/// A share of a player's vitae is taken (a person's tap of it): its vitae is what is left of it,
/// and the experience still to earn to raise it worked out again, both told (2017: 81 to 72.9 by a
/// tap of a tenth, with 80,660 to earn, 1 of 1); health and vigor above the greatest the vitae left
/// makes are lowered to it.
pub fn tap_vitae<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId, share: f32) {
    let costs = s.vitae_costs.clone();
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let level = crate::examine::level_of(&p.qualities);
    let was = quals::float(&p.qualities, vitae_q::VITAE).unwrap_or(100.0);
    let vitae = was * (1.0 - share);
    quals::set_float(&mut p.qualities, vitae_q::VITAE, vitae);
    progress::send_float(net, world, vitae_q::VITAE, vitae);
    if let Some(x) = xp_to_raise(&costs, level, vitae) {
        quals::set_long(&mut p.qualities, vitae_q::XP_TO_RAISE, x);
        progress::send_long(net, world, vitae_q::XP_TO_RAISE, x);
    }
    crate::effects::vitals_within_their_greatest(s, net, world);
    crate::world::keep_player(s, world);
}

/// Points of vitae are given back to a player, never above full: its vitae and the experience still
/// to earn to raise it worked out again, both told (none to earn at full, as a rise earned to full
/// leaves it). Returns whether its vitae rose: a player at full has nothing from it.
pub fn restore_vitae<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    points: f32,
) -> bool {
    let costs = s.vitae_costs.clone();
    let Some(p) = s.players.get_mut(&world) else {
        return false;
    };
    let was = quals::float(&p.qualities, vitae_q::VITAE).unwrap_or(100.0);
    if was >= 100.0 {
        return false;
    }
    let level = crate::examine::level_of(&p.qualities);
    let vitae = (was + points).min(100.0);
    quals::set_float(&mut p.qualities, vitae_q::VITAE, vitae);
    progress::send_float(net, world, vitae_q::VITAE, vitae);
    match xp_to_raise(&costs, level, vitae) {
        Some(x) => {
            quals::set_long(&mut p.qualities, vitae_q::XP_TO_RAISE, x);
            progress::send_long(net, world, vitae_q::XP_TO_RAISE, x);
        }
        None => quals::set_long(&mut p.qualities, vitae_q::XP_TO_RAISE, 0),
    }
    crate::world::keep_player(s, world);
    true
}

/// Out of portal space after a resurrection, before the player is placed: its vitae, health and
/// vigor, and alive as far as its client knows.
pub fn returns<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    returns_keeping(s, net, world, 0.0);
}

/// As [`returns`], keeping this share of its greatest focus above what it would come back with.
pub(crate) fn returns_keeping<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    kept_focus: f32,
) {
    let vitae_kept = s
        .players
        .get(&world)
        .and_then(|p| p.dying)
        .map_or(0.0, |d| d.vitae_kept);
    returns_sparing(s, net, world, kept_focus, vitae_kept);
}

/// As [`returns_keeping`], its effects as it died having added `vitae_kept` to the chance that the
/// death takes no vitae.
fn returns_sparing<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    kept_focus: f32,
    vitae_kept: f32,
) {
    let costs = s.vitae_costs.clone();
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let most_focus = crate::focus::back_with(crate::focus::greatest(s, p), kept_focus);
    // Death Hardiness gives its chance that the death takes no vitae, and the effects it died with
    // add theirs.
    let hardy = {
        let starting = s.start.skills.get(&p.race).cloned().unwrap_or_default();
        let held = crate::skills::held(&starting, &p.play.skills);
        crate::skills::perk_value(
            &s.skill_table,
            &held,
            crate::skills::perk_kind::DEATH_HARDINESS,
        )
    };
    #[allow(clippy::cast_possible_truncation)]
    let chance = match hardy {
        Some(c) => Some(c as f32 + vitae_kept),
        None => (vitae_kept > 0.0).then_some(vitae_kept),
    };
    let spared = chance.is_some_and(|c| c >= 1.0 || s.rng.chance(c));
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    let level = crate::examine::level_of(&p.qualities);
    let was = quals::float(&p.qualities, vitae_q::VITAE).unwrap_or(100.0);
    let lost = if spared { 0.0 } else { VITAE_LOST };
    let vitae = (was - lost).max(min_vitae(level)).min(100.0);
    if (vitae - was).abs() > f32::EPSILON {
        quals::set_float(&mut p.qualities, vitae_q::VITAE, vitae);
        progress::send_float(net, world, vitae_q::VITAE, vitae);
        if let Some(x) = xp_to_raise(&costs, level, vitae) {
            quals::set_long(&mut p.qualities, vitae_q::XP_TO_RAISE, x);
            progress::send_long(net, world, vitae_q::XP_TO_RAISE, x);
        }
    }
    // The greatest as the vitae now left makes it.
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let max_health = crate::effects::own_greatest(s, p, crate::player::quality::HEALTH_MAX);
    let max_vigor = crate::effects::own_greatest(s, p, crate::player::quality::VIGOR_MAX);
    #[allow(clippy::cast_precision_loss)]
    let back = |max: i32| dereth_primitives::num::to_i32(max as f32 * RETURNS_WITH);
    let (health, vigor) = (back(max_health), back(max_vigor));
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    quals::set_int(&mut p.qualities, crate::player::quality::HEALTH, health);
    quals::set_int(&mut p.qualities, crate::player::quality::VIGOR, vigor);
    progress::send_int(net, world, crate::player::quality::HEALTH, health);
    progress::send_int(net, world, crate::player::quality::VIGOR, vigor);
    crate::focus::resurrected(p, net, world, most_focus);
    progress::private(
        net,
        world,
        &session::call(player_fn::DEATH_STATE, &[Arg::Int(0)]).expect("packs"),
    );
}

/// Placed after a resurrection: for everyone who sees it, the player is alive, wounded as its
/// health shows, selectable, playing its return.
pub fn returned<S: Store>(s: &mut Server<S>, net: &mut ServerNet, world: ConnId) {
    returned_with(s, net, world, None);
}

/// As [`returned`], with this look just before its return plays.
pub(crate) fn returned_with<S: Store>(
    s: &mut Server<S>,
    net: &mut ServerNet,
    world: ConnId,
    look: Option<u32>,
) {
    s.next_context = s.next_context.wrapping_add(1);
    let context = s.next_context;
    let Some(p) = s.players.get(&world) else {
        return;
    };
    let max = crate::effects::own_greatest(s, p, crate::player::quality::HEALTH_MAX).max(1);
    let Some(p) = s.players.get_mut(&world) else {
        return;
    };
    p.dying = None;
    let id = p.character;
    let health = quals::int(&p.qualities, crate::player::quality::HEALTH).unwrap_or(max);
    #[allow(clippy::cast_precision_loss)]
    let hurt = 1.0 - health as f32 / max as f32;
    let alive = ServerMessage::UpdateBoolVisual(VisualQuality {
        object: player_stamp(p),
        quality: q::DEAD,
        value: 0,
    });
    let wounded = ServerMessage::DoFx(ObjectEvent {
        sender: player_stamp(p),
        action: auberean_protocol::physics::Fx {
            fx: look::WOUNDED,
            scalar: hurt,
        },
    });
    let selectable = ServerMessage::UpdateBoolVisual(VisualQuality {
        object: player_stamp(p),
        quality: q::SELECTABLE,
        value: 1,
    });
    let mut b = BehaviorParams {
        bits: BehaviorParams::BEHAVIOR | player_look::REVIVE_FLAG | BehaviorParams::CONTEXT,
        behavior: player_look::REVIVE,
        context,
        ..BehaviorParams::default()
    };
    b.words[5] = 1;
    let revive = ServerMessage::PlayBehavior(ObjectEvent {
        sender: player_stamp(p),
        action: b,
    });
    for m in [alive, wounded, selectable] {
        to_all_seeing(s, net, id, &m);
    }
    if let (Some(fx), Some(p)) = (look, s.players.get_mut(&world)) {
        let m = ServerMessage::DoFx(ObjectEvent {
            sender: player_stamp(p),
            action: auberean_protocol::physics::Fx { fx, scalar: 1.0 },
        });
        to_all_seeing(s, net, id, &m);
    }
    to_all_seeing(s, net, id, &revive);
}
