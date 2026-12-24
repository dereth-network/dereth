//! A world's changes to saved training. Each is optional and goes with the
//! layer that changes the corresponding rule.

use empyrean_content::world_migrations::{Held, Migration};
use empyrean_entity::enums::ext::skill_extensions::RETIRED_WEAPONS;
use empyrean_entity::enums::{
    HeritageGroup, PropertyBool, PropertyInt, Skill, SkillAdvancementClass as Sac,
};
use empyrean_entity::models::PropertiesSkill;
use empyrean_entity::ObjectGuid;

use super::{character, obj, obj_mut, Done, World, WorldObject};
use crate::factories::player_factory::get_masteries;
use crate::world_objects::heritage_skills::{second_set, Origin};
use crate::world_objects::player_skills::{calc_skill_rank, has_augmentation_for, AUG_SPEC_SKILLS};

/// Whether the consolidation of the weapon skills retires `skill`: each weapon skill before it, and
/// Gearcraft.
#[must_use]
pub fn consolidation_retires(skill: Skill) -> bool {
    RETIRED_WEAPONS.contains(&skill) || skill == Skill::Gearcraft
}

pub(crate) fn retired(w: &World, skill: Skill) -> bool {
    w.era.features.consolidated_weapon_skills
        && consolidation_retires(skill)
        && w.content
            .get_world_migrations()
            .iter()
            .any(|l| l.consolidates_skills())
}

#[derive(Default)]
struct Refund {
    credits: i32,
    xp: i64,
    learned: Vec<String>,
}

fn set(o: &mut WorldObject, skill: Skill, value: PropertiesSkill) {
    let record = o.get_creature_skill(skill, true).expect("skill added");
    record.set_advancement_class(o, value.sac);
    record.set_experience_spent(o, value.pp);
    record.set_ranks(o, value.level_from_pp);
    record.set_init_level(o, value.init_level);
}

fn reset(o: &mut WorldObject, skill: Skill, next: Sac) {
    set(
        o,
        skill,
        PropertiesSkill {
            sac: next,
            ..Default::default()
        },
    );
}

// Appraisal and Tinkering share four slots. These are the former prices
// for training and for specialization including training.
fn appraisals(o: &mut WorldObject, reason: &str) -> Option<Done> {
    let mut refund = Refund::default();
    let mut changed = false;
    for (id, trained, specialized) in [
        (Skill::ItemTinkering, 2, 4),
        (Skill::WeaponTinkering, 4, 6),
        (Skill::ArmorTinkering, 4, 6),
        (Skill::MagicItemTinkering, 4, 8),
    ] {
        let free = id == Skill::ItemTinkering && o.heritage_group() == HeritageGroup::Gharundim;
        if let Some(old) = o.biota.get_skill(id).filter(|s| s.sac >= Sac::Trained) {
            let price = if old.sac == Sac::Specialized {
                specialized
            } else {
                trained
            };
            refund.credits += price - if free { trained } else { 0 };
            refund.xp += i64::from(old.pp);
        } else if !free {
            continue;
        }
        reset(o, id, if free { Sac::Trained } else { Sac::Untrained });
        changed = true;
    }
    changed.then(|| refund.grant(o, reason))
}

fn specialization(w: &mut World, this: ObjectGuid, reason: &str) -> Option<Done> {
    let mut changed = false;
    for &id in Skill::ALL {
        let Some(mut skill) = obj(w, this)
            .biota
            .get_skill(id)
            .filter(|s| s.sac == Sac::Specialized && s.init_level == 0)
            .cloned()
        else {
            continue;
        };
        // The old 671 points were a gift. Leave all earned XP in the skill
        // and calculate the ranks it buys on the current curve.
        skill.pp = skill.pp.saturating_sub(671);
        skill.init_level = 10;
        skill.level_from_pp = u16::try_from(calc_skill_rank(w, Sac::Specialized, skill.pp))
            .expect("a rank fits the skill record");
        set(obj_mut(w, this), id, skill);
        changed = true;
    }
    changed.then(|| Done {
        told: reason.to_owned(),
        refund: 0,
    })
}

// The later table no longer has the old prices. Training and upgrading each
// cost this many credits. Heritage training waived the first payment.
fn weapon_cost(skill: Skill) -> i32 {
    match skill {
        Skill::Bow | Skill::Sword => 8,
        Skill::Axe | Skill::Crossbow | Skill::Mace | Skill::ThrownWeapon | Skill::UnarmedCombat => {
            6
        }
        Skill::Dagger | Skill::Spear | Skill::Staff => 4,
        _ => 0,
    }
}

fn free_weapon(heritage: HeritageGroup, skill: Skill) -> bool {
    matches!(
        (heritage, skill),
        (HeritageGroup::Aluvian, Skill::Dagger)
            | (HeritageGroup::Gharundim, Skill::Staff)
            | (HeritageGroup::Sho, Skill::UnarmedCombat)
            | (HeritageGroup::Gearknight, Skill::Mace)
    )
}

/// The skill a weapon skill the consolidation retires becomes.
#[must_use]
pub fn replacement(skill: Skill) -> Skill {
    match skill {
        Skill::Sword => Skill::HeavyWeapons,
        Skill::Dagger => Skill::FinesseWeapons,
        Skill::Bow | Skill::Crossbow | Skill::ThrownWeapon => Skill::MissileWeapons,
        _ => Skill::LightWeapons,
    }
}

/// The free skills of a character on its heritage's second set, each with what a paid
/// specialization of it had cost. `None` for one on its first set, whose free skills are named here.
type Second = Option<Vec<(Skill, i32)>>;

// DIVERGE: V-second-heritage-skills. The world's rows still say what the second set gave.
fn second_free(w: &World, this: ObjectGuid) -> Second {
    let who = Origin::from(obj(w, this));
    if !who.second {
        return None;
    }
    let set = second_set(w, who.heritage)?;
    Some(
        set.iter()
            .filter(|(_, trained, _)| *trained < 1)
            .map(|&(id, _, specialized)| {
                let skill = Skill(i32::try_from(id).expect("a skill's number"));
                // The tables price a specialization only an augmentation gives out of reach.
                let upgrade = if AUG_SPEC_SKILLS.contains(&skill) {
                    2
                } else {
                    specialized
                };
                (skill, upgrade)
            })
            .collect(),
    )
}

fn weapons(o: &mut WorldObject, second: &Second, refund: &mut Refund) {
    // One melee skill in Heavy, Finesse, Light order, plus Missile. Within a
    // group keep the higher advancement class, then the larger XP investment.
    let mut choices = Vec::new();
    for &id in RETIRED_WEAPONS {
        let Some(old) = o.biota.get_skill(id).cloned() else {
            continue;
        };
        reset(o, id, Sac::Inactive);
        if old.sac < Sac::Trained {
            continue;
        }
        refund.xp += i64::from(old.pp);
        let price = weapon_cost(id);
        if old.sac == Sac::Specialized {
            refund.credits += price;
        }
        let free = match second {
            Some(set) => set.iter().any(|(skill, _)| *skill == id),
            None => free_weapon(o.heritage_group(), id),
        };
        if price > 0 && !free {
            refund.credits += price;
            choices.push((replacement(id), old));
        }
    }
    let mut melee = false;
    for (id, price) in [
        (Skill::HeavyWeapons, 6),
        (Skill::FinesseWeapons, 4),
        (Skill::LightWeapons, 4),
        (Skill::MissileWeapons, 6),
    ] {
        if melee && id != Skill::MissileWeapons {
            continue;
        }
        let Some((_, kept)) = choices
            .iter()
            .filter(|(target, _)| *target == id)
            .max_by_key(|(_, old)| (old.sac, old.pp))
        else {
            continue;
        };
        refund.xp -= i64::from(kept.pp);
        refund.credits -= if kept.sac == Sac::Specialized {
            2 * price
        } else {
            price
        };
        set(o, id, kept.clone());
        refund.learned.push(id.to_sentence());
        melee = id != Skill::MissileWeapons;
    }
}

fn other_skills(o: &mut WorldObject, second: &Second, refund: &mut Refund) {
    let heritage = o.heritage_group();
    // Gearcraft specialization came from an augmentation. Its cost was
    // separate from skill XP and survives resetting the skill.
    if o.get_property(PropertyInt::AugmentationSpecializeGearcraft)
        .is_some_and(|v| v > 0)
    {
        o.remove_property(PropertyInt::AugmentationSpecializeGearcraft);
        refund.xp += 1_000_000_000;
    }
    if let Some(old) = o.biota.get_skill(Skill::Gearcraft) {
        if old.sac >= Sac::Trained {
            refund.credits += 2;
            refund.xp += i64::from(old.pp);
        }
        reset(o, Skill::Gearcraft, Sac::Inactive);
    }

    // The other free heritage skills leave too. Only a paid specialization
    // returns credits. Loyalty stays trained for everyone.
    let first = match heritage {
        HeritageGroup::Aluvian => &[(Skill::AssessPerson, 2)][..],
        HeritageGroup::Gharundim => &[(Skill::ItemTinkering, 2)],
        HeritageGroup::Viamontian => &[(Skill::ArmorTinkering, 2), (Skill::Loyalty, 0)],
        HeritageGroup::Lugian => &[(Skill::Deception, 2)],
        HeritageGroup::Shadowbound | HeritageGroup::Penumbraen => &[(Skill::Deception, 0)],
        HeritageGroup::Tumerok => &[(Skill::AssessCreature, 0)],
        HeritageGroup::Undead => &[(Skill::Alchemy, 6)],
        _ => &[],
    };
    for &(id, upgrade) in second.as_deref().unwrap_or(first) {
        // The weapons are done, and Arcane Lore is next.
        if RETIRED_WEAPONS.contains(&id) || id == Skill::ArcaneLore {
            continue;
        }
        if let Some(old) = o.biota.get_skill(id).filter(|s| s.sac >= Sac::Trained) {
            if old.sac == Sac::Specialized && !has_augmentation_for(o, id) {
                refund.credits += upgrade;
            }
            refund.xp += i64::from(old.pp);
            reset(
                o,
                id,
                if id == Skill::Loyalty {
                    Sac::Trained
                } else {
                    Sac::Untrained
                },
            );
        }
    }

    // Trained Arcane Lore is now free. A paid specialization keeps its
    // remaining two credits invested. The Empyrean specialization was free.
    let free_lore = match second {
        Some(set) => set.iter().any(|(skill, _)| *skill == Skill::ArcaneLore),
        None => heritage == HeritageGroup::Empyrean,
    };
    match o
        .biota
        .get_skill(Skill::ArcaneLore)
        .filter(|s| s.sac >= Sac::Trained)
    {
        Some(old) if free_lore => {
            refund.xp += i64::from(old.pp);
            reset(o, Skill::ArcaneLore, Sac::Trained);
        }
        Some(_) => refund.credits += 4,
        None => reset(o, Skill::ArcaneLore, Sac::Trained),
    }
}

pub(super) fn apply(w: &mut World, this: ObjectGuid, m: &Migration) -> Option<Done> {
    // The login count already includes this visit. New characters start
    // under the new prices. Imported characters may already have masteries.
    if character(w, this).total_logins <= 1 {
        return None;
    }
    let second = second_free(w, this);
    let o = obj_mut(w, this);
    if o.melee_mastery() != 0
        || o.ranged_mastery() != 0
        || matches!(
            o.heritage_group(),
            HeritageGroup::Olthoi | HeritageGroup::OlthoiAcid
        )
        || [
            Skill::HeavyWeapons,
            Skill::FinesseWeapons,
            Skill::LightWeapons,
            Skill::MissileWeapons,
        ]
        .iter()
        .any(|&s| o.biota.get_skill(s).is_some_and(|r| r.sac >= Sac::Trained))
    {
        return None;
    }
    // A player imported with Salvaging already went through the changes
    // to Appraisal and specialization. Do not reset trained Tinkering.
    if m.item != Held::IndividualSkills
        && o.biota
            .get_skill(Skill::Salvaging)
            .is_some_and(|s| s.sac >= Sac::Trained)
    {
        return None;
    }
    match m.item {
        Held::Appraisal => appraisals(o, &m.reason),
        Held::SpecializationXp => specialization(w, this, &m.reason),
        Held::WithoutSalvaging => {
            reset(o, Skill::Salvaging, Sac::Trained);
            Some(Done {
                told: m.reason.clone(),
                refund: 0,
            })
        }
        Held::IndividualSkills => Some(consolidate(o, &second, &m.reason)),
        _ => unreachable!("checked change of skills"),
    }
}

fn consolidate(o: &mut WorldObject, second: &Second, reason: &str) -> Done {
    let mut refund = Refund::default();
    weapons(o, second, &mut refund);
    other_skills(o, second, &mut refund);
    o.remove_property(PropertyInt::AlternateRacialSkills);
    let (melee, ranged) = get_masteries(o.heritage_group());
    o.set_melee_mastery(melee.0);
    o.set_ranged_mastery(ranged.0);
    o.set_property(PropertyBool::FreeSkillResetRenewed, true);
    o.set_property(PropertyBool::FreeAttributeResetRenewed, true);
    o.set_property(PropertyBool::SkillTemplesTimerReset, true);
    let total = o.total_skill_credits().unwrap_or(0).saturating_add(2);
    o.set_total_skill_credits(Some(total));
    refund.credits += 2;
    let mut done = refund.grant(o, reason);
    done.told.push_str(" Arcane Lore is free.");
    if !refund.learned.is_empty() {
        done.told.push_str(&format!(
            " Your weapon training carries over to {}.",
            refund.learned.join(" and ")
        ));
    }
    done
}

impl Refund {
    fn grant(&self, o: &mut WorldObject, reason: &str) -> Done {
        let available = o
            .available_skill_credits()
            .unwrap_or(0)
            .saturating_add(self.credits);
        o.set_available_skill_credits(Some(available));
        o.set_available_experience(Some(
            o.available_experience()
                .unwrap_or(0)
                .saturating_add(self.xp),
        ));
        let told = format!(
            "{reason} You received {} skill credits and {} experience.",
            self.credits, self.xp
        );
        Done { told, refund: 0 }
    }
}
