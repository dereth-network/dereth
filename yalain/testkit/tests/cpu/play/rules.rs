//! The rules of a fight and of experience, as numbers.

use yalain_testkit::invariants::newer;
use yalain_world::rules::{self, Kind, Ratings};
use yalain_world::xp::kill_award;

/// A solo kill by a killer under level 50 pays the creature's death experience in full from ten
/// levels below the killer to nine above, 15% less a level further below (at least 1%), 20% less a
/// level further above, rounded down.
/// Behaviour: server.experience.solo-kill-award
#[test]
fn a_solo_kill_pays_the_death_experience_weighed_by_the_level_difference() {
    let at = |creature: i32, killer: i32| kill_award(100, creature, killer);
    assert_eq!(at(20, 20), 100);
    assert_eq!(at(10, 20), 100, "ten below: in full");
    assert_eq!(at(29, 20), 100, "nine above: in full");
    assert_eq!(at(9, 20), 85);
    assert_eq!(at(4, 20), 10);
    assert_eq!(at(3, 20), 1, "never under 1%");
    assert_eq!(at(1, 60), 1);
    assert_eq!(at(30, 20), 80);
    assert_eq!(at(31, 20), 60);
    assert_eq!(kill_award(11, 2, 1), 11);
    assert_eq!(kill_award(7, 1, 30), 0, "1% of 7 rounds down to nothing");
}

/// From level 50 what is below a killer pays in full only to four levels below it, then 20% less
/// a level (at least 1%); at level 49 it still pays in full to ten below.
/// Behaviour: server.experience.from-level-50-the-fall-comes-sooner
#[test]
fn from_level_50_a_kill_pays_in_full_only_to_four_levels_below_the_killer() {
    let at = |creature: i32, killer: i32| kill_award(100, creature, killer);
    assert_eq!(at(46, 50), 100, "four below: in full");
    assert_eq!(at(45, 50), 80);
    assert_eq!(at(44, 50), 60);
    assert_eq!(at(43, 50), 40);
    assert_eq!(at(42, 50), 20);
    assert_eq!(at(41, 50), 1, "nine below: never under 1%");
    assert_eq!(at(49, 57), 20, "the same at a higher level");
    assert_eq!(at(41, 49), 100, "at level 49, eight below: in full");
    assert_eq!(at(39, 49), 100, "at level 49, ten below: in full");
    assert_eq!(at(38, 49), 85, "at level 49, eleven below: as before");
}

/// From level 50 what is above a killer falls a level sooner: in full to eight above it, then 20%
/// less a level (at least 1%); at level 49 it still pays in full to nine above.
/// Behaviour: server.experience.from-level-50-the-upper-side-falls-a-level-sooner
#[test]
fn from_level_50_what_is_above_a_killer_falls_a_level_sooner() {
    let at = |creature: i32, killer: i32| kill_award(100, creature, killer);
    assert_eq!(at(58, 50), 100, "eight above: in full");
    assert_eq!(at(59, 50), 80, "nine above");
    assert_eq!(at(60, 50), 60, "ten above");
    assert_eq!(at(63, 50), 1, "thirteen above: never under 1%");
    assert_eq!(at(67, 57), 60, "the same at a higher level");
    assert_eq!(at(58, 49), 100, "at level 49, nine above: in full");
    assert_eq!(at(59, 49), 80, "at level 49, ten above: 80");
}

/// An attack lands half the time when its accuracy and its target's evasion are equal, whatever
/// they are.
/// Behaviour: server.combat.landing-chance
#[test]
fn an_attack_lands_half_the_time_at_equal_accuracy_and_evasion() {
    for r in [0.0, 8.0, 400.0, 1_234.5] {
        let p = rules::landing_chance(Ratings {
            accuracy: r,
            evasion: r,
            luck: 0.0,
        });
        assert!((p - 0.5).abs() < 1e-12, "at {r}: {p}");
    }
}

/// Near the middle, ten points of accuracy over evasion move the chance's log-odds by 0.043 (a
/// little over a point of chance), and the same ten points of evasion take as much away.
/// Behaviour: server.combat.landing-chance
#[test]
fn ten_points_of_accuracy_over_evasion_move_the_log_odds_by_0_043() {
    let logit = |p: f64| dereth_primitives::num::math::log(p / (1.0 - p));
    for base in [-60.0, 0.0, 60.0] {
        let at = |d: f64| {
            rules::landing_chance(Ratings {
                accuracy: 500.0 + base + d,
                evasion: 500.0,
                luck: 0.0,
            })
        };
        let step = logit(at(10.0)) - logit(at(0.0));
        assert!((0.042..=0.044).contains(&step), "from {base}: {step}");
        let less = logit(at(0.0))
            - logit(rules::landing_chance(Ratings {
                accuracy: 500.0 + base,
                evasion: 510.0,
                luck: 0.0,
            }));
        assert!((less - step).abs() < 1e-9, "evasion mirrors accuracy");
    }
    let middle = rules::landing_chance(Ratings {
        accuracy: 10.0,
        evasion: 0.0,
        luck: 0.0,
    }) - 0.5;
    assert!((0.0105..0.011).contains(&middle), "{middle}");
}

/// However far apart the ratings are, an attack lands at least one time in twenty and at most
/// nineteen in twenty.
/// Behaviour: server.combat.landing-chance
#[test]
fn an_attacks_chance_to_land_is_kept_within_5_and_95_percent() {
    let at = |accuracy: f64, evasion: f64| {
        rules::landing_chance(Ratings {
            accuracy,
            evasion,
            luck: 0.0,
        })
    };
    assert!((at(2_000.0, 0.0) - 0.95).abs() < 1e-12);
    assert!((at(0.0, 2_000.0) - 0.05).abs() < 1e-12);
    // Inside the limits the curve is its own: 600 points over is 0.93, 700 is held at 0.95.
    assert!((at(600.0, 0.0) - 0.9296).abs() < 1e-3, "{}", at(600.0, 0.0));
    assert!((at(700.0, 0.0) - 0.95).abs() < 1e-12);
    assert!((at(0.0, 600.0) - 0.0704).abs() < 1e-3);
    assert!((at(0.0, 700.0) - 0.05).abs() < 1e-12);
    let rule = rules::LANDING;
    assert!((rule.slope, rule.least, rule.most) == (0.0043, 0.05, 0.95));
}

/// An attacker's luck adds a thousandth of a chance a point to its chance to land, on top of what
/// its ratings give and before the chance is kept within its limits: 300 against 100 lands 0.703 of
/// the time, two hundredths more with 20 luck and a tenth more with 100; even ratings land 0.515 with
/// 15. An attacker far behind whose ratings alone give it under 5% lands at those and its luck
/// together, not at 5% and its luck.
/// Behaviour: server.combat.luck-adds-to-the-landing-chance
#[test]
fn an_attackers_luck_adds_a_thousandth_a_point_to_its_chance_to_land() {
    assert!((rules::LUCK_LANDING - 0.001).abs() < f64::EPSILON);
    let at = |accuracy: f64, evasion: f64, luck: f64| {
        rules::landing_chance(Ratings {
            accuracy,
            evasion,
            luck,
        })
    };
    let plain = at(300.0, 100.0, 0.0);
    assert!((plain - 0.7027).abs() < 1e-4, "{plain}");
    assert!((at(300.0, 100.0, 20.0) - (plain + 0.02)).abs() < 1e-12);
    assert!((at(300.0, 100.0, 100.0) - (plain + 0.1)).abs() < 1e-12);
    assert!((at(400.0, 400.0, 15.0) - 0.515).abs() < 1e-12);
    // Far behind: under 5% by the ratings, a tenth more with 100 luck.
    let behind = 1.0 / (1.0 + dereth_primitives::num::math::exp(rules::LANDING.slope * 2_000.0));
    assert!(behind < 0.001);
    assert!((at(0.0, 2_000.0, 100.0) - (behind + 0.1)).abs() < 1e-12);
}

/// Luck never takes an attack past its limits: however lucky, an attacker lands at most nineteen
/// times in twenty, ahead or hopelessly behind; a hopeless one with a little luck still lands one
/// time in twenty; and luck below nothing takes away, never under one time in twenty.
/// Behaviour: server.combat.luck-adds-to-the-landing-chance
#[test]
fn luck_keeps_an_attacks_chance_to_land_within_5_and_95_percent() {
    let at = |accuracy: f64, evasion: f64, luck: f64| {
        rules::landing_chance(Ratings {
            accuracy,
            evasion,
            luck,
        })
    };
    for (accuracy, evasion) in [(0.0, 0.0), (2_000.0, 0.0), (0.0, 2_000.0)] {
        assert!((at(accuracy, evasion, 100_000.0) - 0.95).abs() < 1e-12);
        assert!((at(accuracy, evasion, -100_000.0) - 0.05).abs() < 1e-12);
    }
    assert!(
        (at(0.0, 2_000.0, 10.0) - 0.05).abs() < 1e-12,
        "a hopeless attacker"
    );
    assert!(
        (at(0.0, 0.0, 500.0) - 0.95).abs() < 1e-12,
        "the Gearknight's most"
    );
    assert!(
        (at(0.0, 0.0, -100.0) - 0.4).abs() < 1e-12,
        "less than no luck"
    );
    assert!((at(0.0, 600.0, -100.0) - 0.05).abs() < 1e-12);
}

/// Over many swings a lucky attacker lands that much more often, and nothing else about its attacks
/// moves: at even ratings a basic melee swing lands about half the time, with 50 luck about 0.55,
/// and the share of those that land that are critical stays the measured one.
/// Behaviour: server.combat.luck-adds-to-the-landing-chance
#[test]
fn a_lucky_attacker_lands_that_much_more_often_over_many_swings() {
    let swings = |luck: f64| {
        let mut rng = yalain_world::rng::Rng::new(1458);
        let ratings = Ratings {
            accuracy: 250.0,
            evasion: 250.0,
            luck,
        };
        let (mut landed, mut critical) = (0u32, 0u32);
        let n = 200_000u32;
        for _ in 0..n {
            let o = rules::roll_basic(&mut rng, Kind::Melee, ratings, 0.0);
            landed += u32::from(o.landed());
            critical += u32::from(o == rules::Outcome::Critical);
        }
        (
            f64::from(landed) / f64::from(n),
            f64::from(critical) / f64::from(landed),
        )
    };
    let (plain, plain_critical) = swings(0.0);
    let (lucky, lucky_critical) = swings(50.0);
    assert!((plain - 0.5).abs() < 0.005, "{plain}");
    assert!((lucky - 0.55).abs() < 0.005, "{lucky}");
    assert!((lucky - plain - 0.05).abs() < 0.007, "{plain} to {lucky}");
    let measured = rules::fit(rules::Direction::PlayerOnCreature, Kind::Melee).critical;
    for share in [plain_critical, lucky_critical] {
        assert!(
            (share - measured).abs() < 0.004,
            "{share} against {measured}"
        );
    }
}

/// A creature's hit on a player at level 1 or 2 does its natural damage in full (2017's had no
/// armor yet), and on anything else the measured share armor lets through by the level it hits.
/// Behaviour: server.combat.creature-damage-through-armor
#[test]
fn a_creatures_hit_does_its_natural_damage_in_full_to_a_player_of_level_one_or_two() {
    assert!((rules::armor_lets_through(1) - 1.0).abs() < f32::EPSILON);
    assert!((rules::armor_lets_through(2) - 1.0).abs() < f32::EPSILON);
    assert!((rules::armor_lets_through(4) - 0.42).abs() < f32::EPSILON);
    assert!((rules::armor_lets_through(8) - 0.26).abs() < f32::EPSILON);
    let mut rng = yalain_world::rng::Rng::new(7);
    let hits: Vec<i32> = (0..200)
        .map(|_| rules::creature_damage(&mut rng, Kind::Melee, 5.0, 0.5, 1, false))
        .collect();
    assert!(hits.iter().all(|d| (3..=8).contains(d)), "{hits:?}");
    assert!(hits.iter().any(|d| *d >= 6), "a digger's 5 x U(0.5, 1.5)");
}

/// A skill's kind of attack is its name's family: a bow's strikes up close are missile attacks, a
/// stave's are magic.
/// Behaviour: server.combat.landing-chance
#[test]
fn an_attack_skills_kind_is_its_names_family() {
    assert_eq!(rules::kind_of_name("Hum_Me_AutoAttack1"), Some(Kind::Melee));
    assert_eq!(
        rules::kind_of_name("Hum_Mi_AutoAttackMelee1"),
        Some(Kind::Missile)
    );
    assert_eq!(rules::kind_of_name("Hum_Ma_AutoAttack1"), Some(Kind::Magic));
    assert_eq!(rules::kind_of_name("Mn_Mi_Strong"), Some(Kind::Missile));
    assert_eq!(rules::kind_of_name("Lifestone_Recall"), None);
}

/// What a creature's skill adds goes into its hit before the player's armor: a level 1 player
/// (no armor) takes a digger's natural 5 plus `Strong`'s 3 in full.
/// Behaviour: server.creatures.skills-add-damage
#[test]
fn a_creatures_skill_adds_its_damage_before_the_players_armor() {
    let mut rng = yalain_world::rng::Rng::new(3);
    let n = rules::Natural {
        damage: 5.0,
        variance: 0.0,
        added: 3.0,
        factor: 1.0,
        threshold: rules::ARMOR_FLOOR.1,
        critical: rules::CRITICAL_BEFORE_ARMOR,
    };
    assert_eq!(rules::creature_hit(&mut rng, Kind::Melee, n, 1, false), 8);
    assert_eq!(
        rules::creature_hit(&mut rng, Kind::Melee, n, 4, false),
        3,
        "8 x 0.42 at level 4"
    );
    assert_eq!(rules::creature_hit(&mut rng, Kind::Melee, n, 1, true), 10);
}

/// A creature's critical on a player of level 1 or 2, whose armor takes nothing, is its skill's
/// class's size more, as on any player: a digger's 8 with `Strong` stays 8 at a class's 1, comes to
/// 10 at 1.2 and 12 at a boss's 1.5.
/// Behaviour: server.combat.creature-critical-size-by-skill
#[test]
fn a_creatures_critical_on_the_lowest_levels_is_its_skills_class_size() {
    let mut rng = yalain_world::rng::Rng::new(3);
    for (size, want) in [(1.0, 8), (rules::CRITICAL_BEFORE_ARMOR, 10), (1.5, 12)] {
        let n = rules::Natural {
            damage: 5.0,
            variance: 0.0,
            added: 3.0,
            factor: 1.0,
            threshold: rules::ARMOR_FLOOR.1,
            critical: size,
        };
        for level in [1, 2] {
            assert_eq!(
                rules::creature_hit_on_player(&mut rng, Kind::Melee, n, level, 0.0, true),
                want,
                "{size} at level {level}"
            );
        }
    }
}

/// What a weapon adds to the chance of a critical goes on top of the measured one, in the share of
/// the attacks that land: nothing else about the attack moves.
/// Behaviour: server.combat.critical-by-weapon
#[test]
fn a_weapons_critical_bonus_adds_to_the_chance_among_hits_that_land() {
    let mut rng = yalain_world::rng::Rng::new(5);
    let base = rules::fit(rules::Direction::PlayerOnCreature, rules::Kind::Melee).critical;
    let mut share = |bonus: f64| {
        let (mut landed, mut critical) = (0.0, 0.0);
        for _ in 0..80_000 {
            let o = rules::roll_basic(&mut rng, rules::Kind::Melee, Ratings::default(), bonus);
            landed += f64::from(u8::from(o.landed()));
            critical += f64::from(u8::from(o == rules::Outcome::Critical));
        }
        (critical / landed, landed)
    };
    let (plain, n0) = share(0.0);
    let (with, n1) = share(0.08);
    assert!((plain - base).abs() < 0.006, "{plain}");
    assert!((with - base - 0.08).abs() < 0.006, "{with}");
    assert!((n0 - n1).abs() / n0 < 0.02, "{n0} {n1}");
}

/// A creature's skill is critical at what its class's threshold falls short of 2: none at 2 or more,
/// a fortieth at 1.975, a twentieth at 1.95, all at 1 or less; a creature's missile comes out
/// critical at the chance given among those that land, whatever its kind's measured share.
/// Behaviour: server.combat.creature-critical-by-skill
#[test]
fn a_creatures_critical_chance_is_what_its_skills_threshold_falls_short_of_two() {
    for (threshold, chance) in [
        (2.0, 0.0),
        (2.5, 0.0),
        (1.975, 0.025),
        (1.95, 0.05),
        (1.8, 0.2),
        (1.0, 1.0),
        (-1.0, 1.0),
    ] {
        let got = rules::skill_critical(threshold);
        assert!((got - chance).abs() < 1e-6, "{threshold}: {got}");
    }
    let mut rng = yalain_world::rng::Rng::new(13);
    let mut share = |critical: f64| {
        let (mut landed, mut crits) = (0, 0);
        for _ in 0..4_000 {
            let o = rules::roll_missile(&mut rng, Ratings::default(), false, critical);
            landed += u32::from(o.landed());
            crits += u32::from(o == rules::Outcome::Critical);
        }
        assert!(landed > 1_000, "{landed}");
        (crits, landed)
    };
    assert_eq!(share(0.0).0, 0, "a skill that sets none");
    let (crits, landed) = share(1.0);
    assert_eq!(crits, landed, "a skill that sets all of it");
}

/// A creature's missile misses outright by whether its target moved more than a meter since it was
/// loosed, at 2017's shares: 794 of 10,349 on a player that stood, 2,157 of 8,358 on one that moved.
/// Behaviour: server.creatures.missile-misses-by-moved
#[test]
fn a_creatures_missile_misses_by_whether_its_target_moved_at_2017s_shares() {
    let mut rng = yalain_world::rng::Rng::new(21);
    for (moved, expected) in [(false, 794.0 / 10_349.0), (true, 2_157.0 / 8_358.0)] {
        let n = 40_000;
        let missed = (0..n)
            .filter(|_| {
                rules::roll_missile(&mut rng, Ratings::default(), moved, 0.0)
                    == rules::Outcome::Miss
            })
            .count();
        #[allow(clippy::cast_precision_loss)]
        let share = missed as f64 / f64::from(n);
        assert!(
            (share - expected).abs() < 0.01,
            "moved {moved}: {share:.3} against {expected:.3}"
        );
    }
}

/// A player's arrows and bolts, rolled as they are thrown and missed as they arrive by whether
/// their target moved, come out as 2017's did over its mix of still and moving targets: arrows
/// landed 9,542, evaded 1,984 and missed 807 of 12,333 (2,332 on targets that moved); bolts 2,826,
/// 942 and 100 of 3,868 (817 moved).
/// Behaviour: server.combat.thrown-misses-by-moved
#[test]
fn a_players_arrows_and_bolts_come_out_as_2017s_over_its_still_and_moving_targets() {
    let mut rng = yalain_world::rng::Rng::new(5);
    for (bolt, landed_still, moved_share, table) in [
        (
            false,
            8_208.0 / 10_001.0,
            2_332.0 / 12_333.0,
            [9_542.0, 1_984.0, 807.0],
        ),
        (
            true,
            2_302.0 / 3_051.0,
            817.0 / 3_868.0,
            [2_826.0, 942.0, 100.0],
        ),
    ] {
        let p: f64 = landed_still;
        let ratings = Ratings {
            accuracy: dereth_primitives::num::math::log(p / (1.0 - p)) / rules::LANDING.slope,
            evasion: 0.0,
            luck: 0.0,
        };
        let n = 100_000;
        let mut got = [0.0f64; 3];
        for _ in 0..n {
            let moved = f64::from(rng.unit()) < moved_share;
            let mut o = rules::roll_thrown(&mut rng, ratings, 0.0, bolt);
            if o.landed() && moved && rules::misses_the_moved(&mut rng, bolt) {
                o = rules::Outcome::Miss;
            }
            let i = match o {
                rules::Outcome::Hit | rules::Outcome::Critical => 0,
                rules::Outcome::Evade => 1,
                rules::Outcome::Miss => 2,
            };
            got[i] += 1.0;
        }
        let total: f64 = table.iter().sum();
        for (i, margin) in [(0, 0.02), (1, 0.02), (2, 0.006)] {
            let share = got[i] / f64::from(n);
            let want = table[i] / total;
            assert!(
                (share - want).abs() < margin,
                "bolt {bolt}, outcome {i}: {share:.4} against {want:.4}"
            );
        }
    }
}

/// A special's roll is critical at the chance it is given, its skill's with what its weapon adds:
/// never at none, and at that share of those that land otherwise.
/// Behaviour: server.specials.critical-by-skill-and-weapon
#[test]
fn a_special_is_critical_at_the_chance_its_skill_and_weapon_give() {
    let mut rng = yalain_world::rng::Rng::new(9);
    let mut share = |bonus: f64| {
        let (mut landed, mut critical) = (0.0, 0.0);
        for _ in 0..80_000 {
            let o = rules::roll_special(&mut rng, Kind::Missile, Ratings::default(), bonus);
            landed += f64::from(u8::from(o.landed()));
            critical += f64::from(u8::from(o == rules::Outcome::Critical));
        }
        assert!(landed > 10_000.0, "{landed}");
        critical / landed
    };
    assert!(share(0.0).abs() < f64::EPSILON);
    assert!((share(0.03) - 0.03).abs() < 0.006);
    assert!((share(0.2) - 0.2).abs() < 0.01, "a class that sets 1.8");
}

/// A player's hit with a weapon is a whole number drawn evenly across the weapon's damage (the
/// starting drum's 9 at a variance of a third: 6 to 9), with what its effects add, less the creature's
/// armor level, at least 1; a critical doubles it.
/// Behaviour: server.combat.player-hits-by-weapon
#[test]
fn a_players_hit_is_its_weapons_damage_less_the_creatures_armor() {
    let mut rng = yalain_world::rng::Rng::new(11);
    let drum = rules::WeaponDamage {
        most: 9,
        variance: 0.34,
    };
    assert_eq!(drum.least(), 5, "9 less 0.34 of it, rounded down");
    let sword = rules::WeaponDamage {
        most: 167,
        variance: 0.25,
    };
    assert_eq!(sword.least(), 125);
    let me = |added: i32| rules::Hitter {
        level: 1,
        weapon: Some(rules::WeaponDamage {
            most: 9,
            variance: 0.33,
        }),
        added,
        critical: 0.0,
        pool: 0,
    };
    let rolls: Vec<i32> = (0..2000)
        .map(|_| rules::player_hit(&mut rng, me(0), 0, false))
        .collect();
    for d in 6..=9 {
        assert!(rolls.contains(&d), "{d} rolled");
    }
    assert!(rolls.iter().all(|d| (6..=9).contains(d)));
    for _ in 0..200 {
        let d = rules::player_hit(&mut rng, me(5), 2, false);
        assert!(
            (9..=12).contains(&d),
            "+5 from an effect, 2 armor levels: {d}"
        );
        let c = rules::player_hit(&mut rng, me(0), 2, true);
        assert!(
            (8..=14).contains(&c) && c % 2 == 0,
            "doubled after armor: {c}"
        );
        assert_eq!(
            rules::player_hit(&mut rng, me(0), 40, false),
            1,
            "at least 1"
        );
    }
}

/// A damage pool's points join a hit's damage before its roll, the roll's share applying to them
/// too: the drum's 9 at a variance of a third with 10 points rolls 12 to 19, without a weapon the
/// base's roll takes them likewise. A landed blow takes the pool at its chance, all of it, and an
/// attack's later blows take none once one has; an empty pool draws nothing.
/// Behaviour: server.combat.damage-pool
#[test]
fn a_damage_pool_joins_a_hit_before_its_roll_and_is_taken_once_at_its_chance() {
    let mut rng = yalain_world::rng::Rng::new(5);
    let drum = |pool: i32| rules::Hitter {
        level: 1,
        weapon: Some(rules::WeaponDamage {
            most: 9,
            variance: 0.33,
        }),
        added: 0,
        critical: 0.0,
        pool,
    };
    let rolls: Vec<i32> = (0..2000)
        .map(|_| rules::player_hit(&mut rng, drum(10), 0, false))
        .collect();
    assert!(rolls.iter().all(|d| (12..=19).contains(d)), "{rolls:?}");
    assert!(rolls.contains(&12) && rolls.contains(&19));
    // Without a weapon: the base at level 1 is 6, rolled 0.7 to 1.3.
    let bare = rules::Hitter {
        weapon: None,
        ..drum(10)
    };
    for _ in 0..500 {
        let d = rules::player_hit(&mut rng, bare, 0, false);
        assert!((11..=21).contains(&d), "{d}");
    }
    // Taken at its chance, once.
    let mut taken = 0;
    let tries = 20_000;
    for _ in 0..tries {
        let mut pool = rules::DamagePool {
            points: 40,
            chance: 0.25,
        };
        let first = pool.take(&mut rng);
        assert!(first == 0 || first == 40);
        if first == 40 {
            taken += 1;
            assert_eq!(pool.take(&mut rng), 0, "once an attack");
            assert_eq!(pool.points, 0);
        }
    }
    let share = f64::from(taken) / f64::from(tries);
    assert!((share - 0.25).abs() < 0.015, "{share}");
    let mut sure = rules::DamagePool {
        points: 40,
        chance: 1.0,
    };
    assert_eq!((sure.take(&mut rng), sure.take(&mut rng)), (40, 0));
    // An empty pool, or one no blow may take, leaves the draws as they were.
    let (mut a, mut b) = (rng.clone(), rng.clone());
    for mut pool in [
        rules::DamagePool::default(),
        rules::DamagePool {
            points: 40,
            chance: 0.0,
        },
    ] {
        assert_eq!(pool.take(&mut a), 0);
    }
    assert_eq!(a.unit().to_bits(), b.unit().to_bits());
}

/// The invariant checker orders stamps as the client does: the larger of two is newer while they are
/// less than half the circle apart and the smaller from there on, exactly half included.
/// Behaviour: server.replay.the-checker-orders-stamps-as-the-client-does
#[test]
fn the_checker_orders_stamps_as_the_client_does() {
    assert!(newer(8, 7));
    assert!(!newer(7, 7));
    assert!(newer(0, 0xFFFF), "across the wrap");
    assert!(!newer(0xFFFF, 0));
    assert!(newer(0x7FFF, 0), "one short of half");
    assert!(newer(0, 0x8001), "one past half");
    assert!(newer(0, 0x8000), "exactly half: the smaller");
    assert!(!newer(0x8000, 0));
    assert!(newer(0x1234, 0x9234));
    assert!(!newer(0x9234, 0x1234));
}

/// The invariant checker takes messages about objects as the client does: one about an object not
/// yet made waits for its making, and is dropped (a breach) once 25 s pass after the last such
/// message with none; a forgotten object is still there for what comes in the same instant, and
/// gone in the next.
/// Behaviour: server.replay.the-checker-takes-objects-as-the-client-does
#[test]
fn the_checker_takes_messages_about_objects_as_the_client_does() {
    use auberean_protocol::physics::{CreateObject, Fx, Leave, ObjectEvent, ObjectOnly};
    use auberean_protocol::types::ObjectStamp;
    use auberean_protocol::ServerMessage;
    use yalain_testkit::invariants::Checker;

    let at = |id: u64| ObjectStamp {
        id,
        instance_stamp: 0,
        other_stamp: 1,
    };
    let fx = |id: u64| {
        ServerMessage::DoFx(ObjectEvent {
            sender: at(id),
            action: Fx { fx: 1, scalar: 1.0 },
        })
    };
    let made = |id: u64| {
        ServerMessage::CreateObject(CreateObject {
            id,
            ..CreateObject::default()
        })
    };
    let forget = |id: u64| ServerMessage::ForgetObject(ObjectOnly(at(id)));
    let leave = |id: u64| {
        ServerMessage::ObjectLeaves(ObjectEvent {
            sender: at(id),
            action: Leave { stamp: 2 },
        })
    };
    let breaches = |seen: &[(f64, ServerMessage)]| {
        let mut c = Checker::new();
        for (t, m) in seen {
            c.see(*t, m);
        }
        c.finish();
        c.breach_count()
    };
    assert_eq!(
        breaches(&[(1.0, fx(1)), (1.0, made(1))]),
        0,
        "made in the same instant"
    );
    assert_eq!(
        breaches(&[(1.0, fx(1)), (20.0, fx(1)), (44.0, made(1))]),
        0,
        "a later message waits on"
    );
    assert_eq!(
        breaches(&[(1.0, fx(1)), (27.0, made(1))]),
        1,
        "dropped after 25 s"
    );
    assert_eq!(breaches(&[(1.0, fx(1)), (1.0, fx(1))]), 2, "never made");
    let forgot = |then: f64| breaches(&[(0.0, made(1)), (5.0, forget(1)), (then, leave(1))]);
    assert_eq!(forgot(5.0), 0, "left in the instant it was forgotten");
    assert_eq!(forgot(5.05), 1, "left after it was forgotten");
}
