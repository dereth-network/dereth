//! Accuracy and evasion: the two ratings that decide whether an attack lands
//! ([`crate::rules::landing_chance`]).
//!
//! An attack's skill names what its user's accuracy and its target's evasion are made of
//! ([`crate::skills::rating_parts`]): each part a weight times a rating in a skill (an attack or
//! defense attribute, a mastery, a class's adept skill), or times the level part. So a point of an
//! attribute is a point of rating, and whatever changes a skill's rating (an effect, jewelry, a
//! debuff) changes the rating with it.
//!
//! - **A player's** rating in a skill is its rating with its effects
//!   ([`crate::skill_use::effective_rating`]; a skill it does not hold rates nothing). Its level
//!   part is [`LEVEL_POINTS`] a level up to [`LEVEL_POINTS_UP_TO`], plus its Heroic Mastery
//!   attribute.
//! - **A creature's** rating in a skill is its template's level in it, with its effects; its level
//!   part is nothing.
//! - **A player's perks** add to either ([`crate::combat_perks`]): its accuracy by the time of day
//!   and against a creature's category, its evasion indoors or outdoors and against one.
//!
//! Beside them goes the attacker's luck ([`luck`]), which adds to the chance itself
//! ([`crate::rules::LUCK_LANDING`]).

use yalain_net::ConnId;
use yalain_store::Store;

use crate::rules::Ratings;
use crate::skills::{Rated, RatingPart};
use crate::Server;

/// The points of the level part a player's level gives, a level, and the level they stop at.
pub const LEVEL_POINTS: f64 = 8.0;
pub const LEVEL_POINTS_UP_TO: i32 = 50;
/// The attribute category whose value adds to a player's level part (Heroic Mastery).
pub const HEROIC_MASTERY_CATEGORY: u32 = 6;

/// Who an attack's rating is of: a player, by its world connection, a thing in the world (a
/// creature, a pet), or a creature not in the world as its template makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rater {
    Player(ConnId),
    Thing(u64),
    Template(u32),
}

/// The ratings of an attack with a skill: its user's accuracy against its target's evasion, each
/// by the parts the skill names, and its user's luck. A skill the server does not know rates both
/// sides at nothing; its user's luck counts all the same.
#[must_use]
pub fn of<S: Store>(s: &Server<S>, skill: u32, attacker: Rater, defender: Rater) -> Ratings {
    let luck = luck(s, attacker);
    let Some(d) = s.skill_table.skills.get(&skill) else {
        return Ratings {
            luck,
            ..Ratings::default()
        };
    };
    let perks = |who: Rater, other: Rater, accuracy: bool| match who {
        Rater::Player(world) => s.players.get(&world).map_or(0.0, |p| {
            if accuracy {
                crate::combat_perks::accuracy(s, p, other)
            } else {
                crate::combat_perks::evasion(s, p, other)
            }
        }),
        _ => 0.0,
    };
    Ratings {
        accuracy: sum(s, attacker, &d.accuracy) + perks(attacker, defender, true),
        evasion: sum(s, defender, &d.evasion) + perks(defender, attacker, false),
        luck,
    }
}

/// The luck of an attack's user as it is now: a player's own luck quality with what its effects
/// make of it, a creature's what its effects add (no template sets one), a creature not in the world
/// none.
#[must_use]
pub fn luck<S: Store>(s: &Server<S>, who: Rater) -> f64 {
    let (own, (add, mult)) = match who {
        Rater::Player(world) => {
            let Some(p) = s.players.get(&world) else {
                return 0.0;
            };
            let own = crate::quals::int(&p.qualities, crate::player::quality::LUCK).unwrap_or(0);
            (
                own,
                crate::effects::modifier(&s.effect_table, &p.play.effects, crate::effects::LUCK),
            )
        }
        Rater::Thing(id) => (
            0,
            crate::effects::creature_modifier(s, id, crate::effects::LUCK),
        ),
        Rater::Template(_) => return 0.0,
    };
    (f64::from(own) + f64::from(add)) * f64::from(mult)
}

/// A side's rating by a list of parts.
#[must_use]
pub fn sum<S: Store>(s: &Server<S>, who: Rater, parts: &[RatingPart]) -> f64 {
    if parts.is_empty() {
        return 0.0;
    }
    match who {
        Rater::Player(world) => {
            let Some(p) = s.players.get(&world) else {
                return 0.0;
            };
            let held = crate::skill_use::rated_skills(s, p);
            let level = crate::examine::level_of(&p.qualities);
            parts
                .iter()
                .map(|part| {
                    let v = match part.of {
                        Rated::Level => {
                            LEVEL_POINTS * f64::from(level.clamp(0, LEVEL_POINTS_UP_TO))
                                + f64::from(crate::effects::attribute(
                                    s,
                                    p,
                                    &held,
                                    HEROIC_MASTERY_CATEGORY,
                                ))
                        }
                        Rated::Skill(k) => {
                            f64::from(crate::skill_use::effective_rating(s, p, &held, k))
                        }
                    };
                    f64::from(part.weight) * v
                })
                .sum()
        }
        Rater::Thing(id) => {
            let Some(c) = s.things.get(id).and_then(|t| t.creature.as_ref()) else {
                return 0.0;
            };
            let records = crate::effects::records_of(s, crate::effects::On::Creature(id));
            parts
                .iter()
                .map(|part| match part.of {
                    Rated::Level => 0.0,
                    Rated::Skill(k) => {
                        let own = c
                            .stats
                            .skills
                            .iter()
                            .find(|(sk, _)| *sk == k)
                            .map_or(0, |(_, r)| u32::try_from(*r).unwrap_or(0));
                        let rating = crate::effects::skill_rating(&s.effect_table, records, k, own);
                        f64::from(part.weight) * f64::from(rating)
                    }
                })
                .sum()
        }
        Rater::Template(template) => {
            let Some(stats) = s
                .catalog
                .get(template)
                .and_then(|t| yalain_content::CreatureStats::from_props(&t.props))
            else {
                return 0.0;
            };
            parts
                .iter()
                .map(|part| match part.of {
                    Rated::Level => 0.0,
                    Rated::Skill(k) => {
                        let own = stats
                            .skills
                            .iter()
                            .find(|(sk, _)| *sk == k)
                            .map_or(0, |x| x.1);
                        #[allow(clippy::cast_precision_loss)]
                        let own = own.max(0) as f64;
                        f64::from(part.weight) * own
                    }
                })
                .sum()
        }
    }
}
