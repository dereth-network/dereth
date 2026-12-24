//! Divergence: V-second-heritage-skills
//! A character swaps between its heritage's two sets of free skills, and everything that asks
//! which skills its heritage gave it follows the set it has.
//! Fixture: shared virtual-time server state, with the skill prices of October 2010.

use std::sync::{Arc, OnceLock};

use empyrean_common::era::{EraExt as _, EraId};
use empyrean_content::world_tables::TableRows;
use empyrean_dat::fake::sample;
use empyrean_entity::enums::{EmoteType, SkillAdvancementClass as Sac};
use empyrean_entity::models::{PropertiesEmote, PropertiesEmoteAction};
use empyrean_world::world_objects::managers::emote_manager;
use empyrean_world::world_objects::{augmentation_device, heritage_skills, player_skills};

use crate::support::creature_and_item_world::*;

/// Each skill the sets name, with its price to train and to train and specialize.
const PRICES: [(Skill, &str, i32, i32); 15] = [
    (Skill::Dagger, "Dagger", 4, 8),
    (Skill::AssessPerson, "Assess Person", 2, 4),
    (Skill::AssessCreature, "Assess Creature", 4, 6),
    (Skill::UnarmedCombat, "Unarmed Combat", 6, 12),
    (Skill::Deception, "Deception", 4, 6),
    (Skill::Staff, "Staff", 4, 8),
    (Skill::ItemTinkering, "Item Tinkering", 2, 1001),
    (Skill::ThrownWeapon, "Thrown Weapons", 6, 12),
    (Skill::ArmorTinkering, "Armor Tinkering", 4, 1003),
    (Skill::Loyalty, "Loyalty", 0, 2),
    (Skill::Mace, "Mace", 6, 12),
    (Skill::Alchemy, "Alchemy", 6, 12),
    (Skill::ArcaneLore, "Arcane Lore", 4, 6),
    (Skill::Spear, "Spear", 4, 8),
    (Skill::Gearcraft, "Gearcraft", 2, 1001),
];

type Set = &'static [(Skill, i32)];

/// A set's skills, each with what specializing it costs: none, and it starts specialized.
const DAGGER: Set = &[(Skill::Dagger, 4), (Skill::AssessPerson, 2)];
const CREATURE: Set = &[(Skill::AssessCreature, 0)];
const MACE: Set = &[(Skill::Mace, 6)];
const ARMOR: Set = &[(Skill::ArmorTinkering, 999), (Skill::Loyalty, 0)];
const LORE: Set = &[(Skill::ArcaneLore, 0)];
const ALCHEMY: Set = &[(Skill::Alchemy, 6)];

/// Each heritage's two sets in one direction or the other; a sister heritage has them reversed.
const PAIRS: [(Set, Set); 8] = [
    (DAGGER, CREATURE),
    (CREATURE, &[(Skill::Spear, 4), (Skill::AssessPerson, 2)]),
    (&[(Skill::UnarmedCombat, 6)], &[(Skill::Deception, 0)]),
    (&[(Skill::Deception, 0)], &[(Skill::UnarmedCombat, 6)]),
    (
        &[(Skill::ItemTinkering, 999), (Skill::Staff, 4)],
        &[(Skill::ThrownWeapon, 6)],
    ),
    (ARMOR, MACE),
    (MACE, ARMOR),
    (LORE, ALCHEMY),
];

fn price(skill: Skill) -> (&'static str, i32, i32) {
    let p = PRICES.iter().find(|p| p.0 == skill).expect("a price");
    (p.1, p.2, p.3)
}

/// A new character of a heritage with the sets `first` and `second`, with 10 credits and 5
/// experience to spend, in a world before the weapon skills were consolidated.
fn character(first: Set, second: Option<Set>) -> TestServer {
    let (mut ts, _) = server();
    let mut table = sample::skill_table();
    let mut cg = sample::char_gen();
    for (skill, name, trained, specialized) in PRICES {
        let mut row = table.skills[&6].clone();
        row.name = name.into();
        (row.trained_cost, row.specialized_cost) = (trained, specialized);
        table.skills.insert(skill.0.cast_unsigned(), row);
    }
    cg.heritage_groups.get_mut(&1).unwrap().skills = first
        .iter()
        .map(|(skill, specialized)| (skill.0.cast_unsigned(), 0, *specialized))
        .collect();
    let w = &mut ts.world;
    w.dats = dats::with_stat_tables(FakeDats::new())
        .with_char_gen(cg)
        .with_skill_table(table)
        .with_xp_table(sample::xp_table())
        .build()
        .unwrap();
    w.era = EraId::Infiltration.rules();
    let mut content = content();
    if let Some(second) = second {
        let rows = second
            .iter()
            .map(|(skill, specialized)| {
                format!(
                    "[[heritage-skill]]\nheritage = \"Aluvian\"\nskill = \"{}\"\ntrained_cost = 0\n\
                     specialized_cost = {specialized}\nsecond = true\n",
                    price(*skill).0
                )
            })
            .collect();
        content = content.table_rows(TableRows {
            layer: "2010-09-plans-within-plans".into(),
            file: "heritages.toml".into(),
            rows,
        });
    }
    w.content = Arc::new(content);
    w.second_heritage_skills = OnceLock::new();
    let o = w.objects.get_mut(PLAYER).unwrap();
    o.set_available_skill_credits(Some(10));
    o.set_available_experience(Some(5));
    for (skill, _, trained, _) in PRICES {
        let class = match first.iter().find(|f| f.0 == skill) {
            Some((_, 0)) => Sac::Specialized,
            Some(_) => Sac::Trained,
            None if trained == 0 => Sac::Trained,
            None => Sac::Untrained,
        };
        let cs = o.get_creature_skill(skill, true).unwrap();
        cs.set_advancement_class(o, class);
        cs.set_init_level(o, if class == Sac::Specialized { 10 } else { 0 });
    }
    ts
}

fn invest(ts: &mut TestServer, skill: Skill, class: Sac, spent: u32) {
    let o = ts.world.objects.get_mut(PLAYER).unwrap();
    let cs = o.get_creature_skill(skill, true).unwrap();
    cs.set_advancement_class(o, class);
    cs.set_experience_spent(o, spent);
    cs.set_ranks(o, 5);
}

/// Every priced skill's class, experience, ranks and starting points.
fn skills(ts: &TestServer) -> Vec<(Skill, Sac, u32, u16, u32)> {
    let o = obj(ts, PLAYER);
    PRICES
        .iter()
        .map(|(skill, ..)| {
            let s = o.biota.get_skill(*skill).unwrap();
            (*skill, s.sac, s.pp, s.level_from_pp, s.init_level)
        })
        .collect()
}

fn class(ts: &TestServer, skill: Skill) -> Sac {
    obj(ts, PLAYER).biota.get_skill(skill).unwrap().sac
}

/// The credits and the experience left to spend.
fn unspent(ts: &TestServer) -> (Option<i32>, Option<i64>) {
    let o = obj(ts, PLAYER);
    (o.available_skill_credits(), o.available_experience())
}

/// The swap as an NPC's emote does it.
fn swap(ts: &mut TestServer) {
    let emote = PropertiesEmoteAction {
        r#type: EmoteType::SetAltRacialSkills.0.cast_unsigned(),
        ..Default::default()
    };
    emote_manager::execute_emote(
        &mut ts.world,
        MONSTER,
        &Arc::new(PropertiesEmote::default()),
        &emote,
        Some(PLAYER),
    );
}

#[test]
fn a_swap_gives_the_second_set_and_a_swap_back_leaves_everything_as_it_was() {
    for (first, second) in PAIRS {
        let mut ts = character(first, Some(second));
        let before = skills(&ts);
        swap(&mut ts);
        for (skill, _, trained, _) in PRICES {
            let want = match second.iter().find(|s| s.0 == skill) {
                Some((_, 0)) => Sac::Specialized,
                Some(_) => Sac::Trained,
                None if trained == 0 => Sac::Trained,
                None => Sac::Untrained,
            };
            assert_eq!(
                class(&ts, skill),
                want,
                "{first:?} to {second:?}: {skill:?}"
            );
        }
        assert_eq!(unspent(&ts), (Some(10), Some(5)));
        assert_eq!(
            obj(&ts, PLAYER).get_property(PropertyInt::AlternateRacialSkills),
            Some(1)
        );
        swap(&mut ts);
        assert_eq!(skills(&ts), before, "{first:?} to {second:?} and back");
        assert_eq!(unspent(&ts), (Some(10), Some(5)));
        assert_eq!(
            obj(&ts, PLAYER).get_property(PropertyInt::AlternateRacialSkills),
            Some(0)
        );
    }
}

#[test]
fn a_swap_returns_what_was_spent_on_the_skills_of_either_set_and_on_no_other() {
    // (skill, class, credits it had cost beyond the heritage's gift)
    for (skill, level, paid) in [
        (Skill::AssessCreature, Sac::Trained, 4),
        (Skill::AssessCreature, Sac::Specialized, 6),
        (Skill::Dagger, Sac::Trained, 0),
        (Skill::Dagger, Sac::Specialized, 4),
        (Skill::AssessPerson, Sac::Specialized, 2),
    ] {
        let mut ts = character(DAGGER, Some(CREATURE));
        invest(&mut ts, skill, level, 526);
        invest(&mut ts, Skill::Mace, Sac::Specialized, 100);
        swap(&mut ts);
        assert_eq!(
            unspent(&ts),
            (Some(10 + paid), Some(531)),
            "{skill:?} {level:?}"
        );
        assert_eq!(class(&ts, Skill::AssessCreature), Sac::Specialized);
        assert_eq!(class(&ts, Skill::Dagger), Sac::Untrained);
        assert_eq!(class(&ts, Skill::Mace), Sac::Specialized);
        swap(&mut ts);
        assert_eq!(unspent(&ts), (Some(10 + paid), Some(531)));
        assert_eq!(class(&ts, Skill::Dagger), Sac::Trained);
        assert_eq!(class(&ts, Skill::AssessCreature), Sac::Untrained);
        let mace = obj(&ts, PLAYER).biota.get_skill(Skill::Mace).unwrap();
        assert_eq!((mace.sac, mace.pp), (Sac::Specialized, 100));
    }
}

#[test]
fn a_tinkering_augmentation_outlasts_the_swaps() {
    let mut ts = character(ARMOR, Some(MACE));
    let o = ts.world.objects.get_mut(PLAYER).unwrap();
    o.set_property(PropertyInt::AugmentationSpecializeArmorTinkering, 1);
    invest(&mut ts, Skill::ArmorTinkering, Sac::Specialized, 100);
    swap(&mut ts);
    assert_eq!(class(&ts, Skill::ArmorTinkering), Sac::Untrained);
    assert_eq!(unspent(&ts), (Some(10), Some(105)));
    swap(&mut ts);
    assert_eq!(class(&ts, Skill::ArmorTinkering), Sac::Specialized);
    assert_eq!(unspent(&ts), (Some(10), Some(105)));
}

#[test]
fn a_reset_after_a_swap_keeps_the_second_sets_skills_and_lowers_the_first_sets() {
    let mut ts = character(DAGGER, Some(CREATURE));
    swap(&mut ts);
    // Bought back at the full price.
    invest(&mut ts, Skill::Dagger, Sac::Trained, 50);
    invest(&mut ts, Skill::AssessCreature, Sac::Specialized, 70);
    let w = &mut ts.world;
    assert!(player_skills::reset_skill(w, PLAYER, Skill::Dagger, true));
    assert!(player_skills::reset_skill(
        w,
        PLAYER,
        Skill::AssessCreature,
        true
    ));
    assert_eq!(class(&ts, Skill::Dagger), Sac::Untrained);
    assert_eq!(class(&ts, Skill::AssessCreature), Sac::Specialized);
    assert_eq!(unspent(&ts), (Some(14), Some(125)));
    // Enlightenment resets them all: the credits are the heritage's again, the set stays.
    enlightenment::remove_skills(&mut ts.world, PLAYER);
    assert_eq!(class(&ts, Skill::AssessCreature), Sac::Specialized);
    assert_eq!(class(&ts, Skill::Dagger), Sac::Untrained);
    assert_eq!(unspent(&ts), (Some(50), Some(0)));
    swap(&mut ts);
    assert_eq!(class(&ts, Skill::Dagger), Sac::Trained);
    assert_eq!(unspent(&ts), (Some(50), Some(0)));
}

#[test]
fn a_world_without_second_sets_or_with_consolidated_weapon_skills_swaps_nothing() {
    for (second, era) in [
        (None, EraId::Infiltration),
        (Some(CREATURE), EraId::Eor),
        (None, EraId::Eor),
    ] {
        let mut ts = character(DAGGER, second);
        ts.world.era = era.rules();
        let before = skills(&ts);
        assert!(!heritage_skills::swap(&mut ts.world, PLAYER));
        swap(&mut ts);
        assert_eq!(skills(&ts), before, "{second:?} {era:?}");
        assert_eq!(unspent(&ts), (Some(10), Some(5)));
        assert_eq!(
            obj(&ts, PLAYER).get_property(PropertyInt::AlternateRacialSkills),
            None
        );
    }
}

/// Divergence: V-gearcraft-augmentation
#[test]
fn the_gearcraft_gem_specializes_a_trained_gearcraft_once() {
    use empyrean_entity::enums::ext::aug_type_helper::GEARCRAFT;
    let mut ts = character(DAGGER, None);
    let mut rules = empyrean_common::world_rules::WorldRules::default();
    rules.features.insert("augmentations".into(), true);
    ts.world.era = rules.apply(ts.world.era).expect("a feature");
    let gem = in_pack(&mut ts, GEM_WCID);
    let w = &mut ts.world;
    let g = w.objects.get_mut(gem).unwrap();
    g.set_augmentation_stat(Some(GEARCRAFT.0));
    g.set_property(PropertyInt64::AugmentationCost, 1000);
    let o = w.objects.get_mut(PLAYER).unwrap();
    o.set_available_experience(Some(2500));
    assert!(
        !augmentation_device::verify_requirements(w, gem, PLAYER),
        "Gearcraft isn't trained"
    );
    invest(&mut ts, Skill::Gearcraft, Sac::Trained, 0);
    assert!(augmentation_device::verify_requirements(
        &mut ts.world,
        gem,
        PLAYER
    ));
    augmentation_device::do_augmentation(&mut ts.world, gem, PLAYER);
    assert_eq!(class(&ts, Skill::Gearcraft), Sac::Specialized);
    assert_eq!(unspent(&ts), (Some(10), Some(1500)));
    let o = obj(&ts, PLAYER);
    assert_eq!(
        o.get_property(PropertyInt::AugmentationSpecializeGearcraft),
        Some(1)
    );
    // Trained again, as a reset leaves it, a second gem is still refused.
    let gem = in_pack(&mut ts, GEM_WCID);
    let g = ts.world.objects.get_mut(gem).unwrap();
    g.set_augmentation_stat(Some(GEARCRAFT.0));
    g.set_property(PropertyInt64::AugmentationCost, 1000);
    invest(&mut ts, Skill::Gearcraft, Sac::Trained, 0);
    assert!(!augmentation_device::verify_requirements(
        &mut ts.world,
        gem,
        PLAYER
    ));
}
