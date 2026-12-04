//! The skills' definitions as the server reads them from the September 2013 data: how each used
//! skill is used.

use std::collections::BTreeSet;

use yalain_content::Props;
use yalain_testkit::authored::Portal;
use yalain_world::missiles::attack_skill;
use yalain_world::rules::Kind;

/// The starting skills of a human read with their reach, waits, vigor, implements and hooks as the
/// data holds them: Deadeye shoots a missile from 2 to 80 meters with a bow, every 2 seconds, for
/// 32 vigor; Mind Lash and Riposte strike within a meter; Lifestone Recall powers up for 10
/// seconds and waits 30 to be used again.
/// Behaviour: server.skills.used-skills-read-from-their-definitions
#[test]
fn the_starting_skills_read_with_how_they_are_used() {
    let t = Portal::open().skills();
    let used = t.skills.values().filter(|d| d.usage.is_some()).count();
    assert!(used > 1_000, "most skills are used ones: {used}");

    let deadeye = t.skills[&207].usage.clone().expect("Deadeye is used");
    assert_eq!((deadeye.min_range, deadeye.max_range), (2.0, 80.0));
    assert_eq!(deadeye.recovery, 2.0);
    assert_eq!(deadeye.vigor_add, -32.0);
    assert_eq!(deadeye.implements_right, 4, "a bow");
    let shot = deadeye
        .hooks
        .iter()
        .find(|h| h.missile != 0)
        .expect("its missile");
    assert_eq!((shot.missile, shot.missile_speed), (0x4700_00BE, 35.0));
    assert_eq!((shot.add, shot.mult), (5.0, 1.0));
    assert_eq!(deadeye.target_effects, vec![0x7000_0725]);

    let lash = t.skills[&96].usage.clone().expect("Mind Lash is used");
    assert_eq!((lash.max_range, lash.recovery), (1.0, 5.0));
    let riposte = t.skills[&176].usage.clone().expect("Riposte is used");
    assert_eq!((riposte.max_range, riposte.recovery), (1.0, 1.0));

    let recall = t.skills[&835].usage.clone().expect("the recall is used");
    assert_eq!((recall.powerup, recall.reset), (10.0, 30.0));
    assert_eq!(recall.valid_targets, 1, "only its user");
}

/// A creature's attacks are its skills' definitions: `Strong` strikes with its own behavior and
/// adds 3 damage at rating 1 to 75 at 1,000 (`Stronger` 7), and its use bars it for a while; the
/// harming missile throws a missile, the plain bolt of magic is a magic attack that throws one; a
/// heal a creature uses on itself is no attack, nor is a rating.
/// Behaviour: server.creatures.attacks-from-skill-definitions
#[test]
fn creatures_attacks_read_from_their_skills_definitions() {
    let t = Portal::open().skills();
    let strong = attack_skill(&t, 1846, 1).expect("Strong is an attack");
    assert_eq!(strong.behavior, 0x4100_0077);
    assert_eq!(strong.kind, Kind::Melee);
    assert!(!strong.missile);
    assert!((strong.added - 3.0).abs() < 1e-3, "{}", strong.added);
    assert!(strong.barred_after);
    let top = attack_skill(&t, 1846, 1000).expect("Strong").added;
    assert!((top - 75.0).abs() < 1e-3, "{top}");
    let stronger = attack_skill(&t, 1847, 1).expect("Stronger").added;
    assert!((stronger - 7.0).abs() < 1e-3, "{stronger}");
    let harm = attack_skill(&t, 1860, 5).expect("the harming missile");
    assert!(harm.missile);
    assert_eq!(harm.kind, Kind::Missile);
    let bolt = attack_skill(&t, 1840, 1).expect("the plain bolt");
    assert!(bolt.missile);
    assert_eq!(bolt.kind, Kind::Magic);
    assert!(attack_skill(&t, 1818, 50).is_none(), "a heal on itself");
    assert!(attack_skill(&t, 2, 0).is_none(), "a rating");
}

/// A creature's attack is critical at the chance its skill's class sets, read from the class's code:
/// the plain attacks of each kind never, `Strong` a fortieth of the time, `Stronger` and the harming
/// missile a twentieth; a player's Critical Shot sets a fifth.
/// Behaviour: server.combat.creature-critical-by-skill
#[test]
fn creatures_attacks_are_critical_at_the_chance_their_skills_class_sets() {
    let t = Portal::open().skills();
    for (skill, chance) in [
        (1845, 0.0),
        (1861, 0.0),
        (1840, 0.0),
        (1846, 0.025),
        (1865, 0.025),
        (1841, 0.025),
        (1847, 0.05),
        (1866, 0.05),
        (1842, 0.05),
        (1860, 0.05),
    ] {
        let a = attack_skill(&t, skill, 1).expect("an attack");
        assert!(
            (a.critical - chance).abs() < 1e-6,
            "{skill}: {}",
            a.critical
        );
    }
    assert_eq!(
        t.skills[&205].critical_threshold,
        Some(1.8),
        "Critical Shot"
    );
    let set = t
        .skills
        .values()
        .filter(|d| d.usage.is_some() && d.critical_threshold.is_some())
        .count();
    assert!(set > 1_500, "most used skills set one: {set}");
}

/// How much more a special's critical does is what its skill's class sets, read from the class's
/// code with its bases': Nettle, Critical Shot and Death Blow, which set a threshold of 1.8, set 2,
/// as every class at 1.8 does; Double Shot sets 1.2; the creatures' plain melee attack takes 1 from
/// its base.
/// Behaviour: server.specials.critical-modifier-read
#[test]
fn a_skills_critical_modifier_is_what_its_class_sets() {
    let t = Portal::open().skills();
    for (skill, modifier) in [(137, 2.0), (205, 2.0), (1900, 2.0), (209, 1.2), (493, 1.0)] {
        assert_eq!(
            t.skills[&skill].critical_modifier,
            Some(modifier),
            "{skill}"
        );
    }
    let critical_kind: Vec<_> = t
        .skills
        .values()
        .filter(|d| d.critical_threshold == Some(1.8))
        .map(|d| (d.id, d.critical_modifier))
        .collect();
    assert!(critical_kind.len() >= 13, "{critical_kind:?}");
    assert!(
        critical_kind.iter().all(|(_, m)| *m == Some(2.0)),
        "{critical_kind:?}"
    );
    let set = t
        .skills
        .values()
        .filter(|d| d.usage.is_some() && d.critical_modifier.is_some())
        .count();
    assert!(set > 1_500, "most used skills set one: {set}");
}

/// A creature's attack carries the critical size its skill's class sets: the plain melee attack's
/// 1.2, the Burun combo's 1, the Gigurath's Ground Tremor 1.5 and the Wharu's Circle of Pain 1.25.
/// Behaviour: server.combat.creature-critical-size-by-skill
#[test]
fn a_creatures_attack_carries_the_critical_size_its_skills_class_sets() {
    let t = Portal::open().skills();
    for (skill, size) in [(1845, 1.2), (456, 1.0), (1426, 1.5), (1432, 1.25)] {
        let a = attack_skill(&t, skill, 1).expect("an attack");
        assert!(
            (a.critical_size - size).abs() < 1e-6,
            "{skill}: {}",
            a.critical_size
        );
    }
}

/// A skill's definition says whether a use whose effect fails leaves it unused: the turret
/// casing's, the Shreth summoning's and Allegiance Recall's do; the others start the recovery all
/// the same, as Summon Portal's and Deadeye's do.
/// Behaviour: server.skills.unused-on-failure-read
#[test]
fn a_skills_definition_says_whether_a_use_whose_effect_fails_leaves_it_unused() {
    let t = Portal::open().skills();
    for skill in [444, 706, 999] {
        assert!(t.skills[&skill].unused_on_failure, "{skill}");
    }
    for skill in [871, 207] {
        assert!(!t.skills[&skill].unused_on_failure, "{skill}");
    }
    let n = t.skills.values().filter(|d| d.unused_on_failure).count();
    assert!((45..=52).contains(&n), "{n}");
}

/// The two summoning skills are used as the recall is, at half the user's vigor: Summon Lifestone
/// and Summon Portal power up for 10 seconds, only on their user, and name the effects that open
/// their portals; the portal's template is one that is not walked into.
/// Behaviour: server.skills.summoning-skills-read
#[test]
fn the_summoning_skills_read_as_recalls_at_half_vigor() {
    let p = Portal::open();
    let t = p.skills();
    for (skill, effect) in [(871, 0x7000_0728), (872, 0x7000_0729)] {
        let u = t.skills[&skill].usage.clone().expect("a summoning is used");
        assert_eq!(u.powerup, 10.0, "{skill}");
        assert_eq!(u.powerup_behavior, 0x4100_00BF, "{skill}");
        assert_eq!(u.vigor_mult, 0.5, "{skill}");
        assert_eq!(u.valid_targets, 1, "{skill}: only its user");
        assert_eq!(u.target_effects, vec![effect], "{skill}");
    }
    let portal = p.template(yalain_world::usable::portals::TEMPLATE);
    assert_eq!(portal.description.package, 0xF12);
}

/// Portal Recall, the cities' recalls and Allegiance Recall are used as the lifestone's recall is
/// (a 10 s power-up, only on their user, the whole of its vigor, the wait every skill shares of
/// 30 s): Portal Recall names its recall as the effect on its target, the others put theirs on
/// their user, the cities' with their protection.
/// Behaviour: server.skills.recall-skills-read
#[test]
fn the_recall_skills_read_as_the_lifestones() {
    let p = Portal::open();
    let t = p.skills();
    for (skill, target, user) in [
        (870, vec![0x7000_0727], vec![]),
        (925, vec![], vec![0x7000_1FC0, 0x7000_2014]),
        (926, vec![], vec![0x7000_1FC1, 0x7000_2014]),
        (927, vec![], vec![0x7000_1FC2, 0x7000_2014]),
        (1045, vec![], vec![0x6F00_0222, 0x7000_2014]),
        (999, vec![], vec![0x7000_1EC5]),
    ] {
        let u = t.skills[&skill].usage.clone().expect("a recall is used");
        assert_eq!(
            (
                u.powerup,
                u.powerup_behavior,
                u.vigor_mult,
                u.valid_targets,
                u.reset
            ),
            (10.0, 0x4100_00BF, 1.0, 1, 30.0),
            "{skill}"
        );
        assert_eq!(
            (u.target_effects, u.user_effects),
            (target, user),
            "{skill}"
        );
    }
}

/// What a landed special's effect takes from a creature's armor counts in the next hit, on the whole
/// server with the install's own skills: Rend Armor at rating 50 takes 150, and Expose at rating 40
/// then does the weapon's roll plus its 60, less the 173 of armor and with the 150 back, within 269
/// to 347 for a weapon of 232 to 310; 119 to 197 with no Rend Armor before it (2017, that weapon and
/// armor with one such effect held: a median 288).
/// Behaviour: server.creatures.armor-debuff-in-a-special
#[test]
fn a_special_after_rend_armor_does_what_it_took_from_the_creature() {
    use auberean_protocol::{queue, ServerMessage};
    use auberean_script::args::Arg;
    use yalain_content::{Prop, Props};
    use yalain_testkit::play::server_call;
    use yalain_testkit::{Harness, TEST_CREATURE};
    use yalain_world::skill_use::function;
    use yalain_world::state::SkillState;
    const REND_ARMOR: u32 = 766;
    const EXPOSE: u32 = 757;
    const WEAPON: u32 = 0x4700_07A3;
    let portal = Portal::open();
    let skills = portal.skills();
    let mut states: Vec<u32> = [REND_ARMOR, EXPOSE]
        .iter()
        .flat_map(|k| {
            skills.skills[k]
                .usage
                .as_ref()
                .expect("used")
                .target_effects
                .clone()
        })
        .collect();
    states.sort_unstable();
    let effects = portal.effects(&states);
    let fights = |rend_first: bool| -> Vec<i32> {
        let mut out = Vec::new();
        for seed in 1..40u64 {
            let mut h = Harness::new();
            h.add_creatures(1);
            h.server.skill_table = skills.clone();
            h.server.effect_table = effects.clone();
            h.server.rng = yalain_world::rng::Rng::new(seed);
            let (b, me) = h.player_in_world("one", "Elara");
            h.bots[b].send(
                true,
                queue::WEENIE,
                &auberean_protocol::ClientMessage::SceneRenderingComplete(
                    auberean_protocol::login::Empty,
                ),
            );
            h.run(5);
            let mut p = Props::default();
            p.set("Weapon_Damage", Prop::Int(310))
                .set("Weapon_Variance", Prop::Float(0.25));
            h.server
                .catalog
                .insert(yalain_testkit::test_template(WEAPON, 0x1067, p));
            h.server
                .catalog
                .implements
                .insert(WEAPON, yalain_world::skill_use::implement::BOW);
            h.arm(b, me, WEAPON);
            for (skill, rating) in [(REND_ARMOR, 50), (EXPOSE, 40)] {
                let d = h
                    .server
                    .skill_table
                    .skills
                    .get_mut(&skill)
                    .expect("a skill");
                d.parents.clear();
                d.prereqs.clear();
                let u = d.usage.as_mut().expect("used");
                u.implements_right = -1;
                u.implements_left = -1;
                u.vigor_add = 0.0;
                u.vigor_mult = 0.0;
                u.min_vigor = 0.0;
                u.min_range = -1.0;
                u.max_range = 1000.0;
                u.ui_flags &= !yalain_world::skill_use::ui_flag::MOVE_TO;
                let p = h.server.players.values_mut().next().expect("in the world");
                p.play.skills.push(SkillState {
                    skill,
                    // Its experience's level, none reaching 1, comes on top.
                    granted: rating - 1,
                    mask: 1,
                    cost: 0,
                    children: 0,
                    dependents: 0,
                    spent: 0,
                });
            }
            let foe = h
                .world_messages(b, 0)
                .iter()
                .find_map(|m| match m {
                    ServerMessage::CreateObject(o) if o.weenie.entity_did == TEST_CREATURE => {
                        Some(o.id)
                    }
                    _ => None,
                })
                .expect("the camp's creature");
            {
                let t = h.server.things.get_mut(foe).expect("the creature");
                t.max_health = 10_000_000;
                t.health = 10_000_000;
                let c = t.creature.as_mut().expect("a creature");
                c.stats.armor = 173;
                c.stats.fights = false;
            }
            let hit = |h: &mut Harness, id: u32, skill: u32| -> Option<i32> {
                let from = h.bots[b].inbox.len();
                h.bots[b].send(
                    true,
                    queue::WEENIE,
                    &server_call(
                        function::USE,
                        &[Arg::Int(id), Arg::Int(skill), Arg::LongInt(foe)],
                    ),
                );
                h.run(240);
                h.world_messages(b, from).iter().find_map(|m| {
                    let ServerMessage::DoStory(e) = m else {
                        return None;
                    };
                    e.action.hooks.iter().find_map(|k| {
                        (e.action.skill == skill && k.numbers[0] == 0x4000_0008 && k.numbers[3] < 0)
                            .then_some(-k.numbers[3])
                    })
                })
            };
            if rend_first {
                let mut landed = false;
                for id in 10..30 {
                    if hit(&mut h, id, REND_ARMOR).is_some() {
                        landed = true;
                        break;
                    }
                }
                assert!(landed, "Rend Armor landed");
                assert_eq!(yalain_world::combat::armor_taken(&h.server, foe), 150);
            } else {
                assert_eq!(yalain_world::combat::armor_taken(&h.server, foe), 0);
            }
            if let Some(d) = hit(&mut h, 40, EXPOSE) {
                out.push(d);
            }
        }
        out
    };
    let after = fights(true);
    let alone = fights(false);
    assert!(
        after.len() >= 10 && alone.len() >= 10,
        "{} {}",
        after.len(),
        alone.len()
    );
    assert!(after.iter().all(|d| (269..=347).contains(d)), "{after:?}");
    assert!(alone.iter().all(|d| (119..=197).contains(d)), "{alone:?}");
}

/// The items whose classes name a quest for taking them read with it: a piece of the Broth, for its
/// own quest at the step it asks; a relic through its class's base; a heart whose class sets only the
/// status for using it, with no status for taking; a thing with no such quest reads none.
/// Behaviour: server.content.take-gates-of-classes
#[test]
fn an_item_whose_class_names_a_quest_for_taking_reads_with_it() {
    let p = Portal::open();
    let t = p.template(0x4700_0609);
    assert_eq!(
        t.props.word("Usage_RequiredQuest_ForTaking"),
        Some(0x4000_0024)
    );
    assert_eq!(
        t.props.word("Usage_RequiredQuestStatus_ForTaking"),
        Some(0x1000_0002)
    );
    let relic = p.template(0x4700_11C7);
    assert_eq!(
        (
            relic.props.word("Usage_RequiredQuest_ForTaking"),
            relic.props.word("Usage_RequiredQuestStatus_ForTaking")
        ),
        (Some(0x4000_006D), Some(0x1000_0004))
    );
    let heart = p.template(0x4700_080B);
    assert_eq!(
        (
            heart.props.word("Usage_RequiredQuest_ForTaking"),
            heart.props.word("Usage_RequiredQuestStatus_ForTaking")
        ),
        (Some(0x4000_005A), None)
    );
    let medallion = p.template(0x4700_08CF);
    assert_eq!(medallion.props.word("Usage_RequiredQuest_ForTaking"), None);
}

/// The quests taking items ask, as the install's classes name them: every template whose class or
/// one of its bases sets a quest for taking it, read by the quest's name, at the status for taking
/// its class sets (none where it sets only the status for using it).
fn quests_for_taking() -> std::collections::BTreeMap<u32, (u32, Option<u32>)> {
    use yalain_content::props::{TAKING_QUEST, TAKING_STATUS};
    use yalain_content::Props;
    let p = Portal::open();
    let lib = p.library();
    let quest = |name: &str| p.quest_ids().get(name).copied();
    let entity = |id: u32| auberean_assets::decode(id, &p.dat.read(id).ok()?, &p.ctx).ok();
    let mut by_class = std::collections::HashMap::new();
    let ids: Vec<u32> = p
        .dat
        .entries_in(0x4700_0000, 0x47FF_FFFF)
        .map(|e| e.id)
        .collect();
    let mut read = std::collections::BTreeMap::new();
    for t in ids {
        let Some(class) = Props::class_of(t, &entity) else {
            continue;
        };
        let said = by_class
            .entry(class)
            .or_insert_with(|| yalain_world_db::install::class_properties(&lib, class));
        let props = Props::default().with_class(said).with_quest_named(&quest);
        if let Some(q) = props.word(TAKING_QUEST) {
            read.insert(t, (q, props.word(TAKING_STATUS)));
        }
    }
    read
}

/// The install's classes keep 93 templates from those who may not take them: 87 at the status for
/// taking their classes set, among them the Ancients' and Sun Blaze relics by their Golden Age
/// bases; and 6 under way at any phase, since their classes set only the status for using them.
/// Behaviour: server.content.take-gates-of-classes
#[test]
fn the_quests_taking_items_ask_read_from_their_classes_code() {
    let read = quests_for_taking();
    assert_eq!(read.len(), 93);
    let relics = read
        .values()
        .filter(|g| **g == (0x4000_006D, Some(0x1000_0004)))
        .count();
    assert_eq!(relics, 57, "the Golden Age relics and their kin");
    for t in [0x4700_11C7, 0x4700_14E3, 0x4700_2058, 0x4700_186E] {
        assert_eq!(
            read.get(&t),
            Some(&(0x4000_006D, Some(0x1000_0004))),
            "{t:#x}"
        );
    }
    for (t, quest) in [
        (0x4700_080B, 0x4000_005A),
        (0x4700_08D1, 0x4000_006D),
        (0x4700_1463, 0x4000_007E),
        (0x4700_1464, 0x4000_007E),
        (0x4700_1465, 0x4000_007E),
        (0x4700_1867, 0x4000_006D),
    ] {
        assert_eq!(read.get(&t), Some(&(quest, None)), "{t:#x}");
    }
    assert_eq!(read.values().filter(|g| g.1.is_none()).count(), 6);
}

/// The table a generator once made of the quests taking items ask, against the install's classes:
/// 49 of its 55 rows are what the classes say; its other 6 hold the status for using the item the
/// classes set, not one for taking it; and the classes gate 38 more, through their bases.
/// Behaviour: server.content.take-gates-of-classes
#[test]
fn the_generated_take_gates_differ_from_the_classes_in_six_statuses_and_38_relics() {
    const GENERATED: [(u32, u32, u32); 55] = [
        (0x47000605, 0x4000005C, 0x10000000),
        (0x47000608, 0x40000023, 0x10000002),
        (0x47000609, 0x40000024, 0x10000002),
        (0x4700060A, 0x40000025, 0x10000002),
        (0x4700060B, 0x40000026, 0x10000002),
        (0x4700060C, 0x40000027, 0x10000002),
        (0x4700060D, 0x4000002C, 0x30000000),
        (0x47000675, 0x40000010, 0x10000002),
        (0x4700080B, 0x4000005A, 0x30000000),
        (0x470008D0, 0x4000006D, 0x10000000),
        (0x470008D1, 0x4000006D, 0x10000003),
        (0x47000AEA, 0x4000005A, 0x10000000),
        (0x47000AEB, 0x4000005A, 0x10000000),
        (0x47000AEC, 0x4000005A, 0x10000000),
        (0x47000AED, 0x4000005A, 0x10000000),
        (0x47000AEE, 0x4000005A, 0x10000000),
        (0x47001330, 0x40000069, 0x10000003),
        (0x47001331, 0x4000006B, 0x10000002),
        (0x47001332, 0x4000006A, 0x10000002),
        (0x47001333, 0x4000006C, 0x10000002),
        (0x47001346, 0x40000084, 0x10000002),
        (0x47001463, 0x4000007E, 0x10000002),
        (0x47001464, 0x4000007E, 0x10000002),
        (0x47001465, 0x4000007E, 0x10000002),
        (0x47001469, 0x4000007E, 0x10000002),
        (0x4700146A, 0x4000007E, 0x10000002),
        (0x4700146B, 0x4000007E, 0x10000002),
        (0x4700146C, 0x4000007E, 0x10000002),
        (0x470014D8, 0x40000079, 0x10000002),
        (0x470016C0, 0x40000076, 0x10000001),
        (0x470016C1, 0x40000077, 0x10000001),
        (0x470016C2, 0x40000078, 0x10000001),
        (0x47001864, 0x4000006D, 0x10000004),
        (0x47001865, 0x4000006D, 0x10000004),
        (0x47001866, 0x4000006D, 0x10000004),
        (0x47001867, 0x4000006D, 0x10000001),
        (0x47001868, 0x4000006D, 0x10000004),
        (0x47001869, 0x4000006D, 0x10000004),
        (0x4700186A, 0x4000006D, 0x10000004),
        (0x4700186B, 0x4000006D, 0x10000004),
        (0x4700186C, 0x4000006D, 0x10000004),
        (0x4700186E, 0x4000006D, 0x10000004),
        (0x47001870, 0x4000006D, 0x10000004),
        (0x47001871, 0x4000006D, 0x10000004),
        (0x47001872, 0x4000006D, 0x10000004),
        (0x47001873, 0x4000006D, 0x10000004),
        (0x47001874, 0x4000006D, 0x10000004),
        (0x47001875, 0x4000006D, 0x10000004),
        (0x47001876, 0x4000006D, 0x10000004),
        (0x47001877, 0x4000006D, 0x10000004),
        (0x47001878, 0x4000006D, 0x10000004),
        (0x47001AEC, 0x40000088, 0x10000005),
        (0x47001AED, 0x40000088, 0x10000005),
        (0x47001AF1, 0x40000088, 0x10000003),
        (0x47002057, 0x4000006D, 0x10000004),
    ];
    let read = quests_for_taking();
    let mut same = 0;
    let mut use_status = Vec::new();
    for (t, quest, status) in GENERATED {
        match read.get(&t) {
            Some(&(q, Some(s))) if (q, s) == (quest, status) => same += 1,
            Some(&(q, None)) if q == quest => use_status.push(t),
            other => panic!("{t:#x}: {other:?}"),
        }
    }
    assert_eq!(same, 49);
    assert_eq!(
        use_status,
        [
            0x4700_080B,
            0x4700_08D1,
            0x4700_1463,
            0x4700_1464,
            0x4700_1465,
            0x4700_1867
        ]
    );
    let more: Vec<u32> = read
        .keys()
        .copied()
        .filter(|t| !GENERATED.iter().any(|g| g.0 == *t))
        .collect();
    assert_eq!(more.len(), 38, "{more:x?}");
}

/// Three skills' definitions say how much faster they go: Sinew Snap 1.6, the two drudges' 1.4; no
/// other's does.
/// Behaviour: server.specials.combat-speed-read
#[test]
fn only_three_skills_say_they_go_faster() {
    let portal = Portal::open();
    let skills = portal.skills();
    let mut said: Vec<(u32, f32)> = skills
        .skills
        .values()
        .filter_map(|d| Some((d.id, d.usage.as_ref()?.combat_speed?)))
        .collect();
    said.sort_by_key(|x| x.0);
    assert_eq!(said, [(994, 1.6), (2088, 1.4), (2113, 1.4)]);
}

/// An alchemist's basic attacks are told apart by what they name: its plain ones bar the dark side
/// and Immolation, its melee ones require the first and bar the second, and each has a fiery kind
/// that requires Immolation; all name Fire Breath to be trained.
/// Behaviour: server.weapons.basic-attacks-read-what-they-want
#[test]
fn an_alchemists_basic_attacks_name_what_they_want_and_what_bars_them() {
    const DARK_SIDE: u32 = 0x7000_1F43;
    const IMMOLATION: u32 = 0x7000_1F51;
    const FIRE_BREATH: u32 = 189;
    let skills = Portal::open().skills();
    let usage = |k: u32| skills.skills[&k].usage.as_ref().expect("used");
    for plain in [804, 805, 806] {
        let u = usage(plain);
        assert!(u.required_effects.is_empty());
        assert!(u.barring_effects.contains(&DARK_SIDE) && u.barring_effects.contains(&IMMOLATION));
        assert_eq!(u.use_prereqs, [(FIRE_BREATH, 0)]);
    }
    for melee in [953, 954, 955] {
        let u = usage(melee);
        assert_eq!(u.required_effects, [DARK_SIDE]);
        assert!(u.barring_effects.contains(&IMMOLATION));
    }
    for fiery in [1371, 1372, 1373] {
        let u = usage(fiery);
        assert_eq!(u.required_effects, [IMMOLATION]);
        assert!(u.barring_effects.contains(&DARK_SIDE));
    }
    for fiery_melee in [1374, 1375, 1376] {
        assert_eq!(usage(fiery_melee).required_effects, [DARK_SIDE, IMMOLATION]);
    }
}

/// A fresh character of any race holds basic attacks it may swing, wanting no effect and no skill it
/// lacks; a fresh human, some for each of its starting weapons.
/// Behaviour: server.weapons.basic-attacks-read-what-they-want
#[test]
fn a_new_characters_basic_attacks_want_nothing_it_lacks() {
    use auberean_assets::script::ScriptState;
    use auberean_script::graph::Graph;
    let p = Portal::open();
    let lib = p.library();
    let skills = p.skills();
    let bytes = p.dat.read(0x7000_0390).expect("character generation data");
    let st: ScriptState = auberean_assets::decode(0x7000_0390, &bytes, &p.ctx).expect("reads");
    let g = Graph::decode(&st.graph, &lib).expect("its graph reads");
    let rules = yalain_world::start::StartRules::from_matrix(&lib, &g).expect("the rules read");
    assert!(rules.skills.len() >= 3);
    for (race, list) in &rules.skills {
        let held: Vec<u32> = list.iter().map(|x| x.0).collect();
        let usable: Vec<u32> = held
            .iter()
            .copied()
            .filter(|k| {
                let Some(d) = skills.skills.get(k) else {
                    return false;
                };
                let Some(u) = d.usage.as_ref() else {
                    return false;
                };
                d.auto_attack
                    && u.required_effects.is_empty()
                    && u.use_prereqs.iter().all(|(n, _)| held.contains(n))
            })
            .collect();
        assert!(
            !usable.is_empty(),
            "race {race} starts with nothing to swing"
        );
        if *race == 1 {
            use yalain_world::skill_use::implement as im;
            for weapon in [im::SWORD, im::BOW, im::STAVE] {
                assert!(
                    usable.iter().any(|k| {
                        let u = skills.skills[k].usage.as_ref().expect("used");
                        u.implements_right.cast_unsigned() & weapon != 0
                    }),
                    "no human basic attack for {weapon:#x}"
                );
            }
        }
    }
}

/// The skills aimed at items read with what they take: a shield of the user's, a weapon in hand; their
/// effects raise a rating and a damage by the amounts 2017's profiles show (a shield's rating 40 and
/// damage 61 at spellcraft 30, a weapon's rating 67 at 48 and 70 at 51), for half an hour, and a second
/// effect on each attunes the item for as long.
/// Behaviour: server.skills.a-skill-aimed-at-an-item-lands-on-it
#[test]
fn the_skills_aimed_at_items_read_with_what_they_take_and_do() {
    use yalain_world::made::stat;
    use yalain_world::skill_use::{aims_at_item, object_kind, target_bit};
    let portal = Portal::open();
    let t = portal.skills();
    let e = portal.effects(&[
        0x7000_07D3,
        0x7000_1F3A,
        0x7000_1F7C,
        0x7000_1F7D,
        0x6F00_0039,
    ]);
    let at = |state: u32, spellcraft: f32, want: u32| {
        e.get(state)
            .expect("known")
            .changes(spellcraft)
            .iter()
            .filter(|(s, m, _)| *s == want && !*m)
            .map(|(_, _, by)| *by)
            .sum::<f32>()
            .floor()
    };
    let emblem = t.skills[&148].usage.clone().expect("used");
    assert!(aims_at_item(&emblem));
    assert_ne!(emblem.valid_targets & target_bit::OWN_ITEM, 0);
    assert_eq!(emblem.valid_object_kinds, vec![object_kind::SHIELD]);
    assert_eq!(emblem.target_effects, vec![0x7000_07D3, 0x7000_1F3A]);
    assert_eq!(at(0x7000_07D3, 30.0, stat::ARMOR), 40.0);
    assert_eq!(at(0x7000_07D3, 30.0, stat::DAMAGE), 61.0);
    let galvanize = t.skills[&1259].usage.clone().expect("used");
    assert_ne!(galvanize.valid_targets & target_bit::ITEM_IN_HAND, 0);
    assert_eq!(galvanize.valid_object_kinds, vec![object_kind::WEAPON]);
    assert_eq!(galvanize.target_effects, vec![0x7000_1F7C, 0x7000_1F7D]);
    assert_eq!(at(0x7000_1F7C, 48.0, stat::ARMOR), 67.0);
    assert_eq!(at(0x7000_1F7C, 51.0, stat::ARMOR), 70.0);
    let board = t.skills[&2160].usage.clone().expect("used");
    assert_eq!(board.valid_object_kinds, vec![object_kind::WEAPON]);
    assert_eq!(board.target_effects, vec![0x6F00_0039]);
    for state in [0x7000_07D3, 0x7000_1F7C, 0x7000_1F3A, 0x7000_1F7D] {
        assert_eq!(e.get(state).expect("known").duration.at(30.0), Some(1800.0));
    }
    for state in [0x7000_1F3A, 0x7000_1F7D] {
        assert_eq!(e.get(state).expect("known").eq_class, 114);
    }
    // What a skill names a weapon or a shield by is the class what a hand holds is known by.
    let lib = portal.library();
    let of = |class: &str, base: &str| {
        lib.derives_from(
            lib.package_id(class).expect("the class"),
            lib.package_id(base).expect("its base"),
        )
    };
    for (class, kind) in yalain_world::skill_use::IMPLEMENT_CLASSES {
        use yalain_world::skill_use::implement::{NONE, SHIELD};
        assert_eq!(of(class, "Shield"), kind == SHIELD, "{class}");
        // A lute is a weapon by its class that a hand holds as nothing; it alone is told apart.
        if class != "LuteTemplate" {
            assert_eq!(
                of(class, "Weapon"),
                kind != SHIELD && kind != NONE,
                "{class}"
            );
        }
    }
}

/// No skill aimed at a weapon can come to a lute: each asks its user's right hand to hold something,
/// and a lute, which is held as nothing, goes in the right hand and nowhere else.
/// Behaviour: server.skills.a-skill-aimed-at-an-item-refused
#[test]
fn no_skill_aimed_at_a_weapon_can_come_to_a_lute() {
    use yalain_world::skill_use::{implement, object_kind};
    const RIGHT_HAND: u32 = 64;
    let p = Portal::open();
    let aimed: Vec<_> = p
        .skills()
        .skills
        .values()
        .filter_map(|d| d.usage.clone())
        .filter(|u| u.valid_object_kinds.contains(&object_kind::WEAPON))
        .collect();
    assert_eq!(aimed.len(), 2);
    for u in &aimed {
        assert_eq!(u.implements_right.cast_unsigned() & implement::NONE, 0);
    }
    // Each of the kinds of lute and flute 2017 examined.
    for id in [
        0x4700_065B,
        0x4700_065D,
        0x4700_065E,
        0x4700_065F,
        0x4700_0660,
        0x4700_0661,
        0x4700_0662,
        0x4700_0663,
        0x4700_0664,
        0x4700_0673,
        0x4700_0674,
        0x4700_1148,
        0x4700_114B,
        0x4700_1A3A,
    ] {
        assert!(p.derives(id, &["LuteTemplate"]), "{id:#x}");
        assert_eq!(
            p.template(id).props.word("Item_ValidInventoryLocations"),
            Some(RIGHT_HAND),
            "{id:#x}"
        );
    }
}

/// Each contract is a template whose acquiring hires, and its mercenary a template that makes a pet;
/// no pet a skill summons is of a mercenary's class, and what a mercenary tends with heals.
/// Behaviour: server.pets.a-contract-hires-a-mercenary
#[test]
fn the_contracts_and_their_mercenaries_read_from_the_data() {
    use yalain_testkit::mercenary;
    use yalain_world::effect_defs::Kind;
    let portal = Portal::open();
    let kinds = yalain_testkit::test_pet_kinds();
    for contract in [mercenary::CRAFTER, mercenary::KEEPER, mercenary::MEDIC] {
        let t = portal.template(contract);
        assert!(yalain_world::quests::acquiring_does_what_the_world_cannot(
            &t.props
        ));
        let pet = portal.template(
            kinds
                .iter()
                .find(|k| k.effect == contract)
                .expect("a kind")
                .template,
        );
        let stats = yalain_content::CreatureStats::from_props(&pet.props).expect("a pet");
        assert_eq!(stats.max_health, 150);
    }
    let table = portal.skills();
    let summons: Vec<u32> = table
        .skills
        .values()
        .filter_map(|d| d.usage.as_ref())
        .flat_map(|u| u.user_effects.iter().copied())
        .collect();
    let effects = portal.effects(&summons);
    for d in effects.effects.values() {
        if let Kind::Pet { class, .. } = d.kind {
            assert_eq!(class & mercenary::CLASS, 0, "{:08X}", d.state);
        }
    }
    let heal = portal.effects(&[mercenary::TEND_EFFECT]);
    assert!(matches!(
        heal.get(mercenary::TEND_EFFECT).expect("known").kind,
        Kind::InstantVital { .. }
    ));
}

/// The perks read from their definitions: 187 of them; Transmutation Master gives 1.03 to 1.18 times an
/// item's worth, each overriding the one before it by its priority.
/// Behaviour: server.skills.perks-read-from-their-definitions
#[test]
fn perks_read_with_their_kind_value_and_priority() {
    let t = Portal::open().skills();
    let perks = t.skills.values().filter(|d| d.perk.is_some()).count();
    assert_eq!(perks, 187);
    let perk = |id: u32| t.skills[&id].perk.expect("a perk");
    let values: Vec<f64> = (2053..=2058).map(|id| perk(id).value).collect();
    assert_eq!(values, [1.03, 1.06, 1.09, 1.12, 1.15, 1.18]);
    let priorities: Vec<i32> = (2053..=2058).map(|id| perk(id).priority).collect();
    assert_eq!(priorities, [1, 2, 3, 4, 5, 6]);
    assert!((2053..=2058).all(|id| perk(id).kind == 19));
}

/// The install's barring skills: 47 skills name 164 in all. Each playable class's root names its
/// race's other roots, Balance the five other human roots; the three Paragons name each other, Night
/// and Day Stalker each other; Inspiration and Iron Pincers, a Defender's and a Feral Intendant's
/// second root, name the race's other roots and no skill names them. A human holding Balance is
/// refused Quickening, one holding none may train it.
/// Behaviour: server.skills.barring-skills-read
#[test]
fn each_class_root_names_its_races_other_roots_as_barring_it() {
    use yalain_world::skills::{refusal, Credits, Held};
    let t = Portal::open().skills();
    let barring: Vec<_> = t
        .skills
        .values()
        .filter(|d| !d.barring.is_empty())
        .collect();
    assert_eq!(barring.len(), 47);
    assert_eq!(barring.iter().map(|d| d.barring.len()).sum::<usize>(), 164);
    let bars = |id: u32| {
        t.skills[&id]
            .barring
            .iter()
            .copied()
            .collect::<BTreeSet<u32>>()
    };
    assert_eq!(bars(68), BTreeSet::from([116, 132, 148, 189, 235]));
    assert_eq!(bars(150), BTreeSet::from([68, 116, 132, 189, 235]));
    assert_eq!(bars(695), BTreeSet::from([642, 654, 731, 763, 769]));
    assert_eq!(bars(1544), BTreeSet::from([1868, 1929]));
    for (paragon, others) in [(5, [11, 16]), (11, [5, 16]), (16, [5, 11])] {
        assert_eq!(bars(paragon), BTreeSet::from(others));
    }
    assert_eq!(bars(2028), BTreeSet::from([1958]));
    assert_eq!(bars(1958), BTreeSet::from([2028]));
    let named: BTreeSet<u32> = barring
        .iter()
        .flat_map(|d| d.barring.iter().copied())
        .collect();
    assert!(!named.contains(&150) && !named.contains(&695));

    let balance = Held {
        skill: 68,
        granted: 0,
        xp: 0,
        mask: 0x3,
        cost: 5,
        children: 0,
        dependents: 0,
    };
    let credits = Credits {
        skill: 20,
        hero: None,
    };
    assert_eq!(
        t.train_refusal(&[balance], 116, 15, 1, credits),
        Some(refusal::BARRED)
    );
    assert_eq!(t.train_refusal(&[], 116, 15, 1, credits), None);
}

/// The install's six Mining Master perks read as more units on each use of a summoned node: 2, 4,
/// 6, 9, 14 and 20, each overriding the one before it.
/// Behaviour: server.craft.mining-units-by-tool-and-perk
#[test]
fn the_mining_master_perks_read_as_units_on_each_use() {
    use yalain_world::skills::perk_kind::MINED_UNITS;
    let t = Portal::open().skills();
    let perk = |id: u32| t.skills[&id].perk.expect("a perk");
    let values: Vec<f64> = (2022..=2027).map(|id| perk(id).value).collect();
    assert_eq!(values, [2.0, 4.0, 6.0, 9.0, 14.0, 20.0]);
    let priorities: Vec<i32> = (2022..=2027).map(|id| perk(id).priority).collect();
    assert_eq!(priorities, [1, 2, 3, 4, 5, 6]);
    assert!((2022..=2027).all(|id| perk(id).kind == MINED_UNITS));
    let kinds = t
        .skills
        .values()
        .filter_map(|d| d.perk)
        .filter(|p| p.kind == MINED_UNITS)
        .count();
    assert_eq!(kinds, 6, "no other perk is of the kind");
}

/// A hero trains the install's first Transmutation Master for its 100 hero credits and the money bag
/// pays it 1.03 times the install's values, as it paid in 2017: 4,000 brought 4,120 and five of
/// 1,000 brought 5,150. Without the perk those pay their value.
/// Behaviour: server.inventory.money-bag-pays-a-perk
#[test]
fn a_hero_with_the_first_transmutation_master_is_paid_as_in_2017() {
    use auberean_script::args::Arg;
    use yalain_world::pack::function::TO_MONEY_BAG;
    const FOUR_THOUSAND: u32 = 0x4700_1C91;
    const ONE_THOUSAND: u32 = 0x4700_140F;
    let portal = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.skill_table = portal.skills();
    h.server.catalog.insert(portal.template(FOUR_THOUSAND));
    h.server.catalog.insert(portal.template(ONE_THOUSAND));
    let (b, me) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let sell = |h: &mut yalain_testkit::Harness, template: u32, n: u32| {
        yalain_world::inventory::give(&mut h.server, &mut h.net, world, template, n);
        h.run(3);
        yalain_world::quals::set_int(
            &mut h.server.players.get_mut(&world).unwrap().qualities,
            yalain_world::store::MONEY,
            0,
        );
        let item = h.server.players[&world]
            .play
            .items
            .iter()
            .find(|i| i.template == template)
            .expect("in the pack")
            .id;
        h.ask(
            b,
            TO_MONEY_BAG,
            &[
                Arg::LongInt(me),
                Arg::Int(0),
                Arg::Int(n),
                Arg::LongInt(item),
            ],
            5,
        );
        yalain_world::store::money(&h.server.players[&world].qualities)
    };
    assert_eq!(sell(&mut h, FOUR_THOUSAND, 1), 4_000, "no perk");
    assert_eq!(sell(&mut h, ONE_THOUSAND, 5), 5_000, "no perk");
    let p = h.server.players.get_mut(&world).unwrap();
    yalain_world::focus::set_hero_kept(&mut p.qualities, true);
    p.play.hero_credits = 100;
    h.ask(
        b,
        yalain_world::skills::function::TRAIN,
        &[Arg::Int(2053)],
        10,
    );
    assert_eq!(h.server.players[&world].play.hero_credits, 0, "paid for");
    assert_eq!(sell(&mut h, FOUR_THOUSAND, 1), 4_120);
    assert_eq!(sell(&mut h, ONE_THOUSAND, 5), 5_150);
}

/// A player holding a skill, as a saved character's list holds it.
fn holding(h: &mut yalain_testkit::Harness, world: yalain_net::ConnId, skills: &[u32]) {
    let p = h.server.players.get_mut(&world).expect("in the world");
    for skill in skills {
        p.play.skills.push(yalain_world::state::SkillState {
            skill: *skill,
            granted: 0,
            mask: yalain_world::skills::mask::TRAINED,
            cost: 0,
            children: 0,
            dependents: 0,
            spent: 0,
        });
    }
}

/// The perks of a vital's greatest add their value to it, and the repository tells the client
/// which perk gives each kind: Vitality at its second rank, Intelligence and Heroism at their first,
/// 100, 50 and 10; without them the greatest is what the qualities hold. What is kept isn't touched:
/// its own vital stays where it was, and giving the perk up brings a vital above it back within it.
/// Behaviour: server.skills.perks-raise-a-vitals-greatest
#[test]
fn the_perks_of_a_vitals_greatest_raise_it_and_the_repository_says_so() {
    use yalain_world::effects::{max_vital, vitals_within_their_greatest};
    use yalain_world::player::quality;
    let portal = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.skill_table = portal.skills();
    let (_, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let greatest = |h: &yalain_testkit::Harness, q: u32| {
        let p = &h.server.players[&world];
        max_vital(&h.server, p, q)
    };
    let (health, vigor, focus) = (
        greatest(&h, quality::HEALTH_MAX),
        greatest(&h, quality::VIGOR_MAX),
        greatest(&h, quality::FOCUS_MAX),
    );
    let before = yalain_world::quals::int(&h.server.players[&world].qualities, quality::HEALTH);
    holding(&mut h, world, &[2152, 2074, 2141]);
    assert_eq!(greatest(&h, quality::HEALTH_MAX), health + 100);
    assert_eq!(greatest(&h, quality::VIGOR_MAX), vigor + 50);
    assert_eq!(greatest(&h, quality::FOCUS_MAX), focus + 10);
    assert_eq!(
        yalain_world::quals::int(&h.server.players[&world].qualities, quality::HEALTH),
        before,
        "nothing kept moves"
    );
    let p = &h.server.players[&world];
    let starting = h
        .server
        .start
        .skills
        .get(&p.race)
        .cloned()
        .unwrap_or_default();
    let tables = yalain_world::skills::RepositoryTables::of(
        &h.server.skill_table,
        &yalain_world::skills::held(&starting, &p.play.skills),
    );
    assert!(tables.perks.contains(&(40, 2152)));
    assert!(tables.perks.contains(&(39, 2074)));
    assert!(tables.perks.contains(&(41, 2141)));
    let p = h.server.players.get_mut(&world).expect("in the world");
    yalain_world::quals::set_int(&mut p.qualities, quality::HEALTH, health + 100);
    p.play.skills.clear();
    vitals_within_their_greatest(&mut h.server, &mut h.net, world);
    assert_eq!(
        yalain_world::quals::int(&h.server.players[&world].qualities, quality::HEALTH),
        Some(health),
        "given up, within what is left"
    );
}

/// Of a kind's perks the table names the one of the highest priority, whichever came first; the
/// kinds and categories a character doesn't hold stay out; every category it holds is told, the
/// damage pool and Heroic Mastery a client reads into its attacks with the rest.
/// Behaviour: server.skills.repository-tables
#[test]
fn the_repository_tables_name_the_best_perk_of_a_kind_and_each_held_category() {
    use yalain_world::skills::{held, RepositoryTables};
    let t = Portal::open().skills();
    let of = |ids: &[u32]| {
        let kept: Vec<_> = ids
            .iter()
            .map(|skill| yalain_world::state::SkillState {
                skill: *skill,
                granted: 0,
                mask: yalain_world::skills::mask::TRAINED,
                cost: 0,
                children: 0,
                dependents: 0,
                spent: 0,
            })
            .collect();
        RepositoryTables::of(&t, &held(&[], &kept))
    };
    assert_eq!(of(&[2152, 2150]).perks, vec![(40, 2152)]);
    assert_eq!(of(&[2150, 2152]).perks, vec![(40, 2152)]);
    assert_eq!(of(&[]), RepositoryTables::default());
    let by_category = |c: u32| {
        t.skills
            .iter()
            .find(|(_, d)| d.category == c && d.perk.is_none())
            .map(|(id, _)| *id)
            .expect("a skill of the category")
    };
    assert_eq!(of(&[by_category(5)]).categories, vec![(5, by_category(5))]);
    for c in [3, 6] {
        assert_eq!(
            of(&[by_category(c)]).categories,
            vec![(c, by_category(c))],
            "{c}"
        );
    }
}

/// Nocturnal Blood adds to the vigor rates by night and Diurnal Blood by day, 0.3 each, and neither
/// to health's.
/// Behaviour: server.skills.blood-perks-raise-vigor-by-the-hour
#[test]
fn the_blood_perks_raise_the_vigor_rates_at_their_own_hour() {
    use yalain_world::regen::{rate, rate_of};
    let portal = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.skill_table = portal.skills();
    let (_, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    holding(&mut h, world, &[2031]);
    let p = &h.server.players[&world];
    let at = |which: u32, night: bool| rate_of(&h.server, p, which, night);
    assert!((at(rate::PEACE_VIGOR, true) - at(rate::PEACE_VIGOR, false) - 0.3).abs() < 1e-5);
    assert!((at(rate::COMBAT_VIGOR, true) - at(rate::COMBAT_VIGOR, false) - 0.3).abs() < 1e-5);
    assert!((at(rate::PEACE_HEALTH, true) - at(rate::PEACE_HEALTH, false)).abs() < 1e-5);
    h.server
        .players
        .get_mut(&world)
        .unwrap()
        .play
        .skills
        .clear();
    holding(&mut h, world, &[1979]);
    let p = &h.server.players[&world];
    let at = |which: u32, night: bool| rate_of(&h.server, p, which, night);
    assert!((at(rate::PEACE_VIGOR, false) - at(rate::PEACE_VIGOR, true) - 0.3).abs() < 1e-5);
}

/// Fast Learner pays a kill's experience times its value, floored; without it, the same.
/// Behaviour: server.skills.fast-learner
#[test]
fn fast_learner_raises_what_a_kill_pays_floored() {
    let portal = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.skill_table = portal.skills();
    let (_, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let pay = |h: &yalain_testkit::Harness, xp| {
        yalain_world::skills::with_fast_learner(&h.server, world, xp)
    };
    assert_eq!(pay(&h, 1_000), 1_000);
    holding(&mut h, world, &[1983]);
    assert_eq!(pay(&h, 1_000), 1_010);
    assert_eq!(pay(&h, 150), 151);
}

/// A session start tells the perks its character holds, as the updates after it do.
/// Behaviour: server.skills.session-start-tells-its-perks
#[test]
fn a_session_start_and_an_update_tell_the_perks_a_character_holds() {
    const WORDS: [u8; 12] = [0, 1, 0, 0x44, 0, 0, 0, 0, 1, 0, 0xFF, 0xFF];
    let portal = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.skill_table = portal.skills();
    h.server.start.skills.insert(1, vec![(2150, 0)]);
    h.server.start.skills.insert(2, vec![(2150, 0)]);
    h.server.start.skills.insert(4, vec![(2150, 0)]);
    let (b, _) = h.player_in_world("one", "Elara");
    let holds_perk = |raw: &[u8]| {
        let at = raw
            .windows(WORDS.len())
            .position(|w| w == WORDS)
            .expect("a table");
        let n = u16::from_le_bytes([raw[at + 12], raw[at + 13]]);
        n == 1
            && u32::from_le_bytes(raw[at + 16..at + 20].try_into().unwrap()) == 40
            && u32::from_le_bytes(raw[at + 20..at + 24].try_into().unwrap()) == 2150
    };
    let start = h
        .world_messages(b, 0)
        .into_iter()
        .find(|m| {
            matches!(m, auberean_protocol::ServerMessage::PlayerCall(c) if c.function.0 == yalain_world::session::function::SESSION_START)
        })
        .expect("a session start");
    assert!(holds_perk(&start.encode()), "the session start");
    let world = *h.server.players.keys().next().expect("in the world");
    let p = &h.server.players[&world];
    let update = yalain_world::skills::repository_of(&h.server, p);
    assert!(holds_perk(&update.encode()), "an update");
}

/// A new character of each of the five races, either sex, holds the items its data names: the
/// weapons (and a Drudge's robe) in its pack, the clothes it is to wear worn where they go. It is
/// made wearing them, each in the color its physique chose, and is drawn so at its entry and again
/// at the next.
/// Behaviour: server.characters.starting-pack-from-the-install
#[test]
fn a_new_character_of_each_race_holds_its_weapons_and_wears_its_clothes() {
    use auberean_protocol::login::{CharacterCreated, CharacterRef, CreateCharacter};
    use auberean_protocol::table::{Table, SMALL};
    use auberean_protocol::text::{NarrowString, WideString};
    use auberean_protocol::{queue, ClientMessage, ServerMessage};
    use yalain_world::chargen::{FEMALE, MALE};
    let p = Portal::open();
    let rules = p.start_rules();
    let lib = p.library();
    let mut catalog = yalain_content::Catalog::default();
    for t in rules.items.values().flatten() {
        catalog.insert(p.template(t.template));
    }
    catalog.implements =
        yalain_world::skill_use::implements_of_catalog(&catalog, |package, class| {
            lib.package_id(class)
                .is_some_and(|c| lib.derives_from(package, c))
        });
    for (race, pack, worn) in [
        (
            1,
            vec![0x4700_051B, 0x4700_051C, 0x4700_051D],
            vec![(0x4700_051E, 2), (0x4700_051F, 16), (0x4700_0520, 8)],
        ),
        (
            2,
            vec![0x4700_0515, 0x4700_0516, 0x4700_0517],
            vec![(0x4700_0518, 2), (0x4700_0519, 8), (0x4700_051A, 16)],
        ),
        (
            4,
            vec![0x4700_0521, 0x4700_0522, 0x4700_0523],
            vec![(0x4700_0524, 2), (0x4700_0525, 8)],
        ),
        (8, vec![0x4700_052C, 0x4700_052D, 0x4700_052E], vec![]),
        (
            16,
            vec![0x4700_0526, 0x4700_0527, 0x4700_0528],
            vec![(0x4700_0529, 2), (0x4700_052A, 16), (0x4700_052B, 8)],
        ),
    ] {
        for sex in [MALE, FEMALE] {
            let mut h = yalain_testkit::Harness::new();
            let areas = h.server.start.by_race.clone();
            h.server.start = rules.clone();
            h.server.start.by_race = areas;
            h.server.start.areas = yalain_testkit::test_start().areas;
            h.server.catalog = catalog.clone();
            let account = format!("race{race}sex{sex:x}");
            let b = h.at_character_list(&account);
            let before = h.bots[b].inbox.len();
            let m = ClientMessage::CreateCharacter(CreateCharacter {
                account: NarrowString::from(account.as_str()),
                name: WideString::from("Newcomer"),
                entity_did: 0x4700_110F,
                start_area: 0x4000_0001,
                race,
                sex,
                class: 2,
                implement: 1,
                physique: Table::from_inserted(
                    SMALL,
                    [
                        (1, 1.0),
                        (2, 1.0),
                        (0x100, 0.25),
                        (0x200, 0.5),
                        (0x400, 0.75),
                    ],
                ),
            });
            h.bots[b].send(false, queue::LOGON, &m);
            assert!(h.run_until(1000, |h| h.bots[b].inbox.len() > before));
            let Some(ServerMessage::CharacterCreated(CharacterCreated { identity, .. })) =
                h.bots[b].inbox[before].message()
            else {
                panic!("race {race} is not answered with a character");
            };
            let me = identity.id;
            assert_ne!(me, 0, "race {race} makes a character");
            let made = identity.visual.clone();
            // Each garment gives what its physique type names, but a human woman's boots: their
            // class names the men's for both.
            let garments = h.server.start.garments(&h.server.catalog, race, sex);
            assert_eq!(
                garments.len(),
                worn.len(),
                "race {race}: every garment drawn"
            );
            for (color, file) in &garments {
                let named = h.server.rules.physique[&(race, sex)]
                    .iter()
                    .find(|e| e.physique_type == *color && e.modifier == 2)
                    .map(|e| e.appearance);
                let want = if (race, sex, *color) == (1, FEMALE, 0x400) {
                    Some(0x2000_0019)
                } else {
                    named
                };
                assert_eq!(Some(*file), want, "race {race} sex {sex:#x}: {color:#x}");
            }
            for (color, file) in garments {
                let want = [0.25, 0.5, 0.75][(color.trailing_zeros() - 8) as usize];
                assert_eq!(
                    made.global.appearance.get(file).map(|t| t.entries.clone()),
                    Some(vec![(2, want), (0x10, 1.0)]),
                    "race {race} sex {sex:#x}: made wearing {file:#x}"
                );
            }
            let drawn = |h: &yalain_testkit::Harness, from: usize| {
                h.world_messages(b, from)
                    .iter()
                    .find_map(|m| match m {
                        ServerMessage::CreateObject(o) if o.id == me => Some(o.visual.clone()),
                        _ => None,
                    })
                    .expect("the player made")
            };
            let from = h.bots[b].inbox.len();
            h.enter_world(b, &account, me);
            assert_eq!(drawn(&h, from), made, "race {race}: drawn as made");
            let held = |h: &yalain_testkit::Harness, worn: bool| -> Vec<(u32, u32)> {
                h.server
                    .players
                    .values()
                    .find(|p| p.character == me)
                    .expect("in the world")
                    .play
                    .items
                    .iter()
                    .filter(|i| (i.location != 0) == worn)
                    .map(|i| (i.template, i.location))
                    .collect()
            };
            let in_pack: Vec<u32> = held(&h, false).iter().map(|x| x.0).collect();
            assert_eq!(in_pack, pack, "race {race}: the pack");
            assert_eq!(held(&h, true), worn, "race {race}: worn");
            // Each garment's color lies on its own pile appearance, else a starting garment's.
            for (template, _) in &worn {
                let id = h
                    .server
                    .players
                    .values()
                    .find(|p| p.character == me)
                    .expect("in")
                    .play
                    .items
                    .iter()
                    .find(|i| i.template == *template)
                    .expect("held")
                    .id;
                let table = h
                    .server
                    .catalog
                    .get(*template)
                    .expect("known")
                    .props
                    .word("Item_PileAppearance")
                    .unwrap_or(yalain_world::start::CLOTHES_COLORS);
                let o = h
                    .world_messages(b, from)
                    .iter()
                    .find_map(|m| match m {
                        ServerMessage::CreateObject(o) if o.id == id => Some(o.visual.clone()),
                        _ => None,
                    })
                    .expect("the garment made");
                assert_eq!(
                    o.global.appearance.get(table).map(|t| t.entries.len()),
                    Some(1),
                    "race {race}: {template:#x} colored on {table:#x}"
                );
            }

            let gone = h.bots[b].inbox.len();
            h.bots[b].send(
                false,
                queue::LOGON,
                &ClientMessage::LogOff(CharacterRef { character: me }),
            );
            assert!(h.run_until(400, |h| h.bots[b].inbox[gone..]
                .iter()
                .any(|r| matches!(r.message(), Some(ServerMessage::CharacterList(_))))));
            let from = h.bots[b].inbox.len();
            h.enter_world(b, &account, me);
            assert_eq!(drawn(&h, from), made, "race {race}: drawn as made again");
            assert_eq!(held(&h, true), worn, "race {race}: nothing more made");
            let in_pack: Vec<u32> = held(&h, false).iter().map(|x| x.0).collect();
            assert_eq!(in_pack, pack, "race {race}: the same pack");
        }
    }
}

/// Each kingdom's shrine grants fifteen skills, read from the install's changes of kingdom: from
/// 1,000 points to 6,000, rising, each a kingdom skill no player may train itself; the summoning
/// skills come at 2,800 and 4,500 points. The neutral kingdom's grants none.
/// Behaviour: server.kingdoms.kingdom-skills-read
#[test]
fn each_kingdoms_shrine_grants_fifteen_skills_read_from_the_install() {
    use yalain_world::kingdoms::kingdom;
    let p = Portal::open();
    let skills = p.skills();
    let t = p.kingdom_skills();
    assert_eq!(
        t.by_kingdom.keys().copied().collect::<Vec<_>>(),
        [kingdom::SHADOW, kingdom::ORDER, kingdom::DOMINION],
        "the three kingdoms, the neutral one granting none"
    );
    let mut all = std::collections::BTreeSet::new();
    for (k, table) in &t.by_kingdom {
        assert_eq!(table.len(), 15, "{k}: {table:?}");
        let least: Vec<u32> = table.iter().map(|(l, _)| *l).collect();
        assert_eq!(
            least,
            [
                1000, 1200, 1400, 1600, 1800, 2000, 2400, 2800, 3200, 3600, 4000, 4500, 5000, 5500,
                6000
            ],
            "{k}"
        );
        for (_, skill) in table {
            assert!((17..=61).contains(skill), "{k}: a kingdom skill, {skill}");
            let d = &skills.skills[skill];
            assert_ne!(
                d.flags & yalain_world::skills::flag::NOT_BY_PLAYER,
                0,
                "{skill}"
            );
            all.insert(*skill);
        }
    }
    assert_eq!(all.len(), 45, "no skill granted by two kingdoms");
    assert_eq!(t.earned(kingdom::ORDER, 2_799).len(), 7);
    assert_eq!(
        t.earned(kingdom::ORDER, 2_800)[7],
        39,
        "the Order's Envoy at 2,800"
    );
    assert_eq!(
        t.earned(kingdom::DOMINION, 4_500)[11],
        30,
        "the Dominion's Summit at 4,500"
    );
    assert_eq!(t.earned(kingdom::SHADOW, 6_000).len(), 15);
    assert!(t.earned(kingdom::SHADOW, 500).is_empty(), "nothing at 500");
}

/// The character generation data's physique table gives, per race and sex, the appearance each
/// physique type changes and its modifier: 67 types of ten races and sexes, build and height
/// naming none, in the order of the types; the test rules hold the same, row for row.
/// Behaviour: server.characters.physique-from-the-install
#[test]
fn the_install_names_the_appearance_each_physique_type_changes() {
    let read = Portal::open().physique();
    assert_eq!(read.len(), 10);
    assert_eq!(read.values().map(Vec::len).sum::<usize>(), 67);
    assert_eq!(read, yalain_testkit::test_physique());
}

/// The character generation data's race and sex table names each race and sex's body entity: ten,
/// the drudges' one for both sexes; the test rules hold the same, and so did the table the server
/// once kept, entry for entry.
/// Behaviour: server.characters.body-entities-from-the-install
#[test]
fn the_install_names_each_race_and_sexs_body_entity() {
    use yalain_world::chargen::{FEMALE, MALE};
    const KEPT: [(u32, u32, u32); 10] = [
        (1, MALE, 0x4700_00CD),
        (1, FEMALE, 0x4700_00CE),
        (2, MALE, 0x4700_00CF),
        (2, FEMALE, 0x4700_00D1),
        (4, MALE, 0x4700_00D0),
        (4, FEMALE, 0x4700_00D2),
        (8, MALE, 0x4700_0514),
        (8, FEMALE, 0x4700_0514),
        (16, MALE, 0x4700_0512),
        (16, FEMALE, 0x4700_0513),
    ];
    let read = Portal::open().body_entities();
    let kept: std::collections::BTreeMap<(u32, u32), u32> =
        KEPT.iter().map(|(r, s, e)| ((*r, *s), *e)).collect();
    assert_eq!(read, kept);
    let test: std::collections::BTreeMap<(u32, u32), u32> = yalain_testkit::BODY_ENTITIES
        .iter()
        .map(|(r, s, e)| ((*r, *s), *e))
        .collect();
    assert_eq!(read, test);
}

/// The knives are the install's templates of the butchery tools' class: the hunting knife and the
/// crude one, each butchering with the behavior the server plays.
/// Behaviour: server.craft.butchery-knives-from-the-install
#[test]
fn the_knives_are_the_butchery_tools_class_hunting_and_crude() {
    let p = Portal::open();
    let knives = p.templates_of_class(yalain_world::butchery::TOOL_CLASS);
    assert_eq!(knives, [0x4700_0CBB, 0x4700_0CBD]);
    for k in knives {
        assert_eq!(
            p.template(k).props.word("Usage_UserAnimation"),
            Some(yalain_world::butchery::BEHAVIOR)
        );
    }
}

/// Every attribute skill reads its measure of its attribute as the data holds it: health 5 a point
/// (3 for a few), vigor 3 (6 for one), focus 20, Arcane Lore and Heroic Mastery 1, the damage
/// attribute 1 or a two-hundredth; none reads nothing or a number out of all measure.
/// Behaviour: server.skills.attribute-measure-read
#[test]
fn every_attribute_skill_reads_its_measure() {
    let t = Portal::open().skills();
    let attributes: Vec<_> = t.skills.values().filter(|d| d.category != 0).collect();
    assert_eq!(attributes.len(), 131, "the attribute skills");
    for (skill, category, measure) in [
        (1099, 1, 5.0),
        (1117, 1, 3.0),
        (1106, 2, 3.0),
        (1158, 2, 6.0),
        (1114, 3, 0.005),
        (1154, 3, 0.005),
        (1184, 4, 20.0),
        (1109, 5, 1.0),
        (2128, 6, 1.0),
    ] {
        let d = &t.skills[&skill];
        assert_eq!(d.category, category, "{skill}");
        assert!(
            (d.attribute_mod - measure).abs() < 1e-6,
            "{skill}: {}",
            d.attribute_mod
        );
    }
    for d in attributes {
        assert!(
            d.attribute_mod > 0.0 && d.attribute_mod <= 20.0,
            "{}: {}",
            d.id,
            d.attribute_mod
        );
    }
}

/// A hero's attribute skills raise what they rate by their rating times their measure: ten points of
/// a health attribute raise its greatest health by 50, ten of vigor its greatest vigor by 30, four
/// of focus its greatest focus by 80, and seventeen of Arcane Lore its Lore to 17.
/// Behaviour: server.skills.attribute-skills-raise-their-attribute
#[test]
fn a_heros_attribute_skills_raise_their_vitals_and_lore() {
    use yalain_world::effects::own_greatest;
    use yalain_world::player::quality;
    use yalain_world::state::SkillState;
    let mut h = yalain_testkit::Harness::new();
    h.server.skill_table = Portal::open().skills();
    let (_, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let read = |h: &yalain_testkit::Harness| {
        let p = &h.server.players[&world];
        (
            own_greatest(&h.server, p, quality::HEALTH_MAX),
            own_greatest(&h.server, p, quality::VIGOR_MAX),
            own_greatest(&h.server, p, quality::FOCUS_MAX),
            yalain_world::equip::arcane_lore_of(&h.server, p),
        )
    };
    let before = read(&h);
    let p = h.server.players.get_mut(&world).expect("the player");
    for (skill, granted) in [(1099, 10), (1106, 10), (1184, 4), (1109, 17)] {
        p.play.skills.push(SkillState {
            skill,
            granted,
            mask: yalain_world::skills::mask::TRAINED,
            cost: 0,
            children: 0,
            dependents: 0,
            spent: 0,
        });
    }
    let after = read(&h);
    assert_eq!(after.0 - before.0, 50, "health: {before:?} {after:?}");
    assert_eq!(after.1 - before.1, 30, "vigor");
    assert_eq!(after.2 - before.2, 80, "focus");
    assert_eq!((before.3, after.3), (0, 17), "Arcane Lore");
}

/// Every skill the 2017 servers toggled carries the data's toggle flag, Lumbering Might, Brimming
/// Heart and Bolster Metabolism among them with no aura to turn on; Iron Pincers, a skill only used,
/// carries none. Those three's effects file their records as ordinary ones (categories 1, as 2017
/// told them).
/// Behaviour: server.skills.toggle-flag-read
#[test]
fn the_toggle_flag_reads_on_every_skill_retail_toggled_and_not_on_one_only_used() {
    use yalain_world::effect_defs::Kind;
    use yalain_world::skills::flag;
    const TOGGLED: [u32; 26] = [
        68, 77, 78, 86, 99, 103, 105, 107, 114, 145, 157, 235, 289, 290, 291, 341, 357, 363, 640,
        646, 666, 670, 686, 696, 697, 1028,
    ];
    const NO_AURA: [u32; 3] = [341, 697, 1028];
    const IRON_PINCERS: u32 = 695;
    let p = Portal::open();
    let t = p.skills();
    for id in TOGGLED {
        assert_ne!(t.skills[&id].flags & flag::TOGGLE, 0, "{id}");
    }
    assert_eq!(t.skills[&IRON_PINCERS].flags & flag::TOGGLE, 0);
    let user: Vec<u32> = NO_AURA
        .iter()
        .flat_map(|id| t.skills[id].usage.clone().expect("used").user_effects)
        .collect();
    assert_eq!(user.len(), 4);
    let e = p.effects(&user);
    for st in user {
        let d = e.get(st).unwrap_or_else(|| panic!("{st:08X} reads"));
        assert!(!matches!(d.kind, Kind::Aura(_)), "{st:08X}");
        assert_eq!(d.categories(), 1, "{st:08X}");
    }
}

/// Every template of the install with a class, and its properties: its own, then what its class
/// or one of its bases says where its own say nothing.
fn every_item(p: &Portal) -> Vec<(u32, Props, Props)> {
    let lib = p.library();
    let entity = |id: u32| auberean_assets::decode(id, &p.dat.read(id).ok()?, &p.ctx).ok();
    let name = |q: u32| {
        p.ctx
            .properties()
            .and_then(|l| l.names.name(q))
            .map(str::to_string)
    };
    let mut by_class = std::collections::HashMap::new();
    let ids: Vec<u32> = p
        .dat
        .entries_in(0x4700_0000, 0x47FF_FFFF)
        .map(|e| e.id)
        .collect();
    ids.into_iter()
        .filter_map(|t| {
            let class = Props::class_of(t, &entity)?;
            let said = by_class
                .entry(class)
                .or_insert_with(|| yalain_world_db::install::class_properties(&lib, class));
            let own = Props::of(t, &entity, &name);
            let read = own.clone().with_class(said);
            Some((t, own, read))
        })
        .collect()
}

/// Items whose class binds them to whoever holds them read as attunable: a relic through its
/// class's base, a medallion and a glyph by their own classes; a starting sword is not.
/// Behaviour: server.content.attunable-of-classes
#[test]
fn an_item_whose_class_binds_it_reads_attunable() {
    let p = Portal::open();
    for t in [
        0x4700_11C8,
        0x4700_187E,
        0x4700_08CF,
        0x4700_132D,
        0x4700_1AED,
    ] {
        assert!(p.template(t).props.flag("Item_IsAttunable"), "{t:#x}");
    }
    assert!(!p.template(0x4700_051C).props.flag("Item_IsAttunable"));
}

/// The table the server once kept of the templates bound by their classes, against the install:
/// every one of its 118 reads attunable, and of every other template the read binds only the two
/// training halls' glyphs, whose classes bind them too.
/// Behaviour: server.content.attunable-of-classes
#[test]
fn the_kept_attunable_table_is_the_classes_but_for_the_training_halls_glyphs() {
    const KEPT: [u32; 118] = [
        0x4700_0605,
        0x4700_0606,
        0x4700_0608,
        0x4700_0609,
        0x4700_060A,
        0x4700_060B,
        0x4700_060C,
        0x4700_0615,
        0x4700_0616,
        0x4700_0617,
        0x4700_0618,
        0x4700_0619,
        0x4700_061E,
        0x4700_0620,
        0x4700_0621,
        0x4700_0675,
        0x4700_080B,
        0x4700_0895,
        0x4700_0896,
        0x4700_0897,
        0x4700_0898,
        0x4700_08CF,
        0x4700_08D0,
        0x4700_08D1,
        0x4700_0AE9,
        0x4700_0AEA,
        0x4700_0AEB,
        0x4700_0AEC,
        0x4700_0AED,
        0x4700_0AEE,
        0x4700_11C7,
        0x4700_11C8,
        0x4700_11C9,
        0x4700_11CA,
        0x4700_11CB,
        0x4700_11CC,
        0x4700_11CD,
        0x4700_11CE,
        0x4700_11D1,
        0x4700_11D4,
        0x4700_11D5,
        0x4700_11D6,
        0x4700_11D7,
        0x4700_11D8,
        0x4700_11D9,
        0x4700_11DA,
        0x4700_11DB,
        0x4700_11DC,
        0x4700_132D,
        0x4700_1330,
        0x4700_1331,
        0x4700_1332,
        0x4700_1333,
        0x4700_1334,
        0x4700_1335,
        0x4700_1345,
        0x4700_1346,
        0x4700_13F5,
        0x4700_1469,
        0x4700_146A,
        0x4700_146B,
        0x4700_146C,
        0x4700_14CE,
        0x4700_14CF,
        0x4700_14D0,
        0x4700_14D1,
        0x4700_14D2,
        0x4700_14D3,
        0x4700_14D4,
        0x4700_14D5,
        0x4700_14D7,
        0x4700_14D8,
        0x4700_14DB,
        0x4700_14DC,
        0x4700_14DD,
        0x4700_14DE,
        0x4700_14DF,
        0x4700_14E0,
        0x4700_14E1,
        0x4700_14E2,
        0x4700_14E3,
        0x4700_16C0,
        0x4700_16C1,
        0x4700_16C2,
        0x4700_1863,
        0x4700_1864,
        0x4700_1865,
        0x4700_1866,
        0x4700_1868,
        0x4700_1869,
        0x4700_186A,
        0x4700_186B,
        0x4700_186C,
        0x4700_186E,
        0x4700_1870,
        0x4700_1871,
        0x4700_1872,
        0x4700_1873,
        0x4700_1874,
        0x4700_1875,
        0x4700_1876,
        0x4700_1877,
        0x4700_1878,
        0x4700_187B,
        0x4700_187C,
        0x4700_187D,
        0x4700_187E,
        0x4700_188C,
        0x4700_1A53,
        0x4700_1A54,
        0x4700_1A55,
        0x4700_1AF1,
        0x4700_1CE4,
        0x4700_1CE5,
        0x4700_1CE6,
        0x4700_2056,
        0x4700_2057,
        0x4700_2058,
    ];
    let p = Portal::open();
    let items = every_item(&p);
    let mut kept = 0;
    let mut more = BTreeSet::new();
    let mut fewer = BTreeSet::new();
    for (t, own, read) in &items {
        let was = KEPT.contains(t) || own.flag("Item_IsAttunable");
        let is = read.flag("Item_IsAttunable");
        match (was, is) {
            (true, true) if KEPT.contains(t) => kept += 1,
            (false, true) => {
                more.insert(*t);
            }
            (true, false) => {
                fewer.insert(*t);
            }
            _ => {}
        }
    }
    assert!(items.len() > 9_000, "{}", items.len());
    assert_eq!(kept, 118);
    assert_eq!(fewer, BTreeSet::new());
    assert_eq!(more, BTreeSet::from([0x4700_1AEC, 0x4700_1AED]));
}

/// A glyph carries the key its class gives it: Esper's, Gevoth's and Cragstone's the keys of their
/// vaults.
/// Behaviour: server.content.glyph-keys-of-classes
#[test]
fn a_glyph_carries_the_key_its_class_gives_it() {
    let p = Portal::open();
    for (t, key) in [
        (0x4700_10B1, 0x4000_0021),
        (0x4700_10B3, 0x4000_0023),
        (0x4700_10AC, 0x4000_0004),
    ] {
        assert_eq!(p.template(t).props.word("Lock_KeyID"), Some(key), "{t:#x}");
    }
}

/// The table the server once kept of the key each glyph carries, against the install: its 22
/// glyphs carry the keys their classes give them, and no other item carries one of those keys; the
/// training halls' two glyphs carry a key of their own.
/// Behaviour: server.content.glyph-keys-of-classes
#[test]
fn the_kept_glyph_keys_are_the_classes() {
    const KEPT: [(u32, u32); 22] = [
        (0x4700_10AC, 0x4000_0004),
        (0x4700_10AD, 0x4000_002B),
        (0x4700_10AE, 0x4000_002D),
        (0x4700_10AF, 0x4000_0020),
        (0x4700_10B0, 0x4000_001F),
        (0x4700_10B1, 0x4000_0021),
        (0x4700_10B2, 0x4000_001C),
        (0x4700_10B3, 0x4000_0023),
        (0x4700_10B4, 0x4000_0029),
        (0x4700_10B5, 0x4000_002E),
        (0x4700_10B6, 0x4000_002C),
        (0x4700_10B7, 0x4000_0022),
        (0x4700_10B8, 0x4000_0028),
        (0x4700_10B9, 0x4000_001B),
        (0x4700_10BA, 0x4000_0025),
        (0x4700_10BB, 0x4000_001A),
        (0x4700_10BC, 0x4000_001E),
        (0x4700_10BD, 0x4000_0027),
        (0x4700_10BE, 0x4000_0026),
        (0x4700_10BF, 0x4000_001D),
        (0x4700_10C0, 0x4000_002A),
        (0x4700_10C1, 0x4000_0024),
    ];
    let p = Portal::open();
    let items = every_item(&p);
    let key = |t: u32| {
        items
            .iter()
            .find(|(i, _, _)| *i == t)
            .and_then(|(_, _, read)| read.word("Lock_KeyID"))
    };
    for (t, k) in KEPT {
        assert_eq!(key(t), Some(k), "{t:#x}");
    }
    let opening: BTreeSet<u32> = items
        .iter()
        .filter(|(_, _, read)| {
            read.word("Lock_KeyID")
                .is_some_and(|k| KEPT.iter().any(|g| g.1 == k))
        })
        .map(|(t, _, _)| *t)
        .collect();
    assert_eq!(opening, KEPT.iter().map(|g| g.0).collect());
    assert_eq!(key(0x4700_1AEC), Some(0x4000_004A));
    assert_eq!(key(0x4700_1AED), Some(0x4000_004A));
}

/// A vault door's key carries the key its class gives it, and a door asks that of it: Ariaki's,
/// Citadel's and Cobalt's.
/// Behaviour: server.content.vault-keys-of-classes
#[test]
fn a_vault_doors_key_carries_the_key_its_class_gives_it() {
    let p = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    for (t, key) in [
        (0x4700_1126, 0x4000_0032),
        (0x4700_1127, 0x4000_0034),
        (0x4700_1128, 0x4000_0033),
    ] {
        h.server.catalog.insert(p.template(t));
        assert_eq!(
            yalain_world::usable::doors::key_id(&h.server, t),
            Some(key),
            "{t:#x}"
        );
    }
}

/// The band the server once kept of the vault doors' keys, against the install: 16 of its 18 keys
/// carry what their classes give them; Citadel's and Cobalt's classes give each other's, as their
/// doors asked of them in 2017.
/// Behaviour: server.content.vault-keys-of-classes
#[test]
fn the_kept_vault_key_band_is_the_classes_but_for_citadels_and_cobalts() {
    const KEPT: (u32, u32, u32) = (0x4700_1126, 0x4700_1137, 0x4000_0032);
    let p = Portal::open();
    let items = every_item(&p);
    let key = |t: u32| {
        items
            .iter()
            .find(|(i, _, _)| *i == t)
            .and_then(|(_, _, read)| read.word("Lock_KeyID"))
    };
    let mut same = 0;
    let mut swapped = Vec::new();
    for t in KEPT.0..=KEPT.1 {
        let kept = KEPT.2 + (t - KEPT.0);
        match key(t) {
            Some(k) if k == kept => same += 1,
            Some(k) => swapped.push((t, kept, k)),
            None => panic!("{t:#x} carries no key"),
        }
    }
    assert_eq!(same, 16);
    assert_eq!(
        swapped,
        [
            (0x4700_1127, 0x4000_0033, 0x4000_0034),
            (0x4700_1128, 0x4000_0034, 0x4000_0033)
        ]
    );
}

/// The table the server once kept of the classes whose items their use destroys, against the
/// install: of every template, whether its use spends it reads the same from its own data and its
/// class's, but for three keys whose own data says their use doesn't, which the table's kind
/// overrode; the forager's food, which its class destroys on use, wears instead, as the table
/// held.
/// Behaviour: server.content.destroyed-on-use-of-classes
#[test]
fn the_kept_destroyed_on_use_kinds_are_the_classes_but_for_three_keys() {
    const KEPT: [(&str, bool); 15] = [
        ("KeyTemplate", true),
        ("GlyphTemplate", true),
        ("PotionTemplate", true),
        ("PotionTutorialTemplate", true),
        ("SaddleTemplate", true),
        ("Totem", true),
        ("CharmRatSmasher", true),
        ("ElixirBeetleSlayer", true),
        ("ElixirWaspBane", true),
        ("SealAcademy", true),
        ("MedallionOpening", true),
        ("Coin", false),
        ("HeartTyrantLiving", false),
        ("HeroSkillCreditToken", false),
        ("FoodForaged", false),
    ];
    use yalain_testkit::FOOD;
    let rows = yalain_testkit::test_item_rows();
    let spends = |t: u32, p: &yalain_content::Props| yalain_world::item_use::spends(&rows, t, p);
    let p = Portal::open();
    let lib = p.library();
    let entity = |id: u32| auberean_assets::decode(id, &p.dat.read(id).ok()?, &p.ctx).ok();
    let kinds: Vec<(u32, bool)> = KEPT
        .iter()
        .filter_map(|(n, on)| Some((lib.package_id(n)?, *on)))
        .collect();
    assert_eq!(kinds.len(), 15);
    // The nearest of the kinds a class derives from says.
    let by_kind = |class: u32| {
        let of: Vec<(u32, bool)> = kinds
            .iter()
            .copied()
            .filter(|(k, _)| lib.derives_from(class, *k))
            .collect();
        of.iter()
            .find(|(k, _)| of.iter().all(|(o, _)| lib.derives_from(*k, *o)))
            .is_some_and(|(_, on)| *on)
    };
    let items = every_item(&p);
    let mut same = 0;
    let mut differ = BTreeSet::new();
    for (t, own, read) in &items {
        let Some(class) = Props::class_of(*t, &entity) else {
            continue;
        };
        let was = own.flag("Item_IsDestroyOnUse") || by_kind(class);
        if was == spends(*t, read) {
            same += 1;
        } else {
            assert!(was, "{t:#x} spent now, not before");
            differ.insert(*t);
        }
    }
    assert_eq!(same, items.len() - 3);
    assert_eq!(
        differ,
        BTreeSet::from([0x4700_1106, 0x4700_166B, 0x4700_166C])
    );
    // The wear rule changes the food alone: no other template both wears and is destroyed on use.
    let worn: BTreeSet<u32> = items
        .iter()
        .filter(|(t, _, read)| {
            read.flag("Item_IsDestroyOnUse") && yalain_world::item_use::wears(&rows, *t, read)
        })
        .map(|(t, _, _)| *t)
        .collect();
    assert_eq!(worn, BTreeSet::from([FOOD]));
    let food = items.iter().find(|(t, _, _)| *t == FOOD).expect("the food");
    assert!(food.2.flag("Item_IsDestroyOnUse"), "its class destroys it");
    assert!(!spends(FOOD, &food.2), "it wears");
}

/// Three keys whose own data says their use doesn't destroy them read so, over their class, which
/// says it does: the Study Key and the two Skyport keys. No 2017 recording holds one of them.
/// Behaviour: server.content.destroyed-on-use-of-classes
#[test]
fn keys_whose_own_data_keeps_them_are_not_destroyed_on_use() {
    let rows = yalain_testkit::test_item_rows();
    let spends = |t: u32, p: &yalain_content::Props| yalain_world::item_use::spends(&rows, t, p);
    let p = Portal::open();
    for t in [0x4700_1106, 0x4700_166B, 0x4700_166C] {
        let key = p.template(t);
        assert!(!key.props.flag("Item_IsDestroyOnUse"), "{t:#x}");
        assert!(!spends(t, &key.props), "{t:#x}");
    }
    let potion = p.template(0x4700_11B4);
    assert!(spends(0x4700_11B4, &potion.props));
}

/// The Tesserae's class says its use destroys them on both sides and that it doesn't on the
/// server's own: the server's own start-up comes later and stands.
/// Behaviour: server.content.destroyed-on-use-of-classes
#[test]
fn a_classs_own_server_start_up_stands_over_its_shared_one() {
    let p = Portal::open();
    let lib = p.library();
    let class = lib.package_id("HeroSkillCreditToken").expect("the class");
    let said = yalain_world_db::install::class_properties(&lib, class);
    assert_eq!(
        said.iter()
            .find(|(n, _)| *n == "Item_IsDestroyOnUse")
            .map(|(_, v)| v.clone()),
        Some(yalain_content::Prop::Bool(false))
    );
}

/// What an attack's accuracy and its target's evasion are made of is read from its skill's class:
/// a creature's plain melee strike and a player's melee basic attack rate the melee masteries at
/// 2.4, 4.4 and 6.4 a point, the attack attribute and the level part for accuracy, and the masteries
/// at 2, 4 and 6, the defense attribute and the level part for evasion; missile and magic attacks
/// rate their own; a class's own skills add its adept skill at 2 a point on both sides; a class that
/// adds none takes its base class's.
/// Behaviour: server.skills.rating-parts-read
#[test]
fn an_attacks_rating_parts_are_read_from_its_skills_class() {
    use yalain_world::skills::{Rated, RatingPart};
    let t = Portal::open().skills();
    let sorted = |parts: &[RatingPart]| {
        let mut v: Vec<(Rated, f32)> = parts.iter().map(|p| (p.of, p.weight)).collect();
        v.sort_by_key(|(of, _)| match of {
            Rated::Level => 0,
            Rated::Skill(k) => *k,
        });
        v
    };
    let kinds = [
        // Magic: attack 1, defense 2, grandmastery 3, mastery 4, paragon 5.
        (1840, (1, 2, 3, 4, 5)),
        // Melee: attack 7, defense 8, grandmastery 9, mastery 10, paragon 11.
        (1845, (7, 8, 9, 10, 11)),
        (122, (7, 8, 9, 10, 11)),
        // A class that adds none of its own takes its base's.
        (493, (7, 8, 9, 10, 11)),
        // Missile: attack 12, defense 13, grandmastery 14, mastery 15, paragon 16.
        (1861, (12, 13, 14, 15, 16)),
        (207, (12, 13, 14, 15, 16)),
    ];
    for (skill, (attack, defense, grand, master, paragon)) in kinds {
        let d = &t.skills[&skill];
        assert_eq!(
            sorted(&d.accuracy),
            vec![
                (Rated::Level, 1.0),
                (Rated::Skill(attack), 1.0),
                (Rated::Skill(grand), 4.4),
                (Rated::Skill(master), 2.4),
                (Rated::Skill(paragon), 6.4),
            ],
            "{skill}"
        );
        assert_eq!(
            sorted(&d.evasion),
            vec![
                (Rated::Level, 1.0),
                (Rated::Skill(defense), 1.0),
                (Rated::Skill(grand), 4.0),
                (Rated::Skill(master), 2.0),
                (Rated::Skill(paragon), 6.0),
            ],
            "{skill}"
        );
    }
    // A class's own attack: the adept skill on both sides.
    let adept = t
        .skills
        .values()
        .filter(|d| d.usage.is_some())
        .filter(|d| {
            d.accuracy
                .iter()
                .any(|p| matches!(p.of, Rated::Skill(k) if k > 16) && p.weight == 2.0)
        })
        .count();
    assert!(adept > 400, "class attacks with an adept part: {adept}");
    let rated = t
        .skills
        .values()
        .filter(|d| d.usage.is_some() && !d.accuracy.is_empty())
        .count();
    assert!(rated > 1_400, "used skills with accuracy parts: {rated}");
}

/// A hero's Heroic Mastery adds its rating, a point a point, to the level part of its accuracy and
/// evasion, on top of 8 a level up to level 50; raised by experience, its rating is what its
/// advancement table gives.
/// Behaviour: server.combat.ratings-from-skills
#[test]
fn heroic_mastery_adds_its_rating_to_the_level_part() {
    use yalain_world::ratings::{self, Rater};
    use yalain_world::skills::{Rated, RatingPart};
    let mut h = yalain_testkit::Harness::new();
    h.server.skill_table = Portal::open().skills();
    let (_, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let level = [RatingPart {
        of: Rated::Level,
        weight: 1.0,
    }];
    let p = h.server.players.get_mut(&world).expect("the player");
    yalain_world::quals::set_int(&mut p.qualities, yalain_world::examine::LEVEL, 60);
    let without = ratings::sum(&h.server, Rater::Player(world), &level);
    let p = h.server.players.get_mut(&world).expect("the player");
    p.play.skills.push(yalain_world::state::SkillState {
        skill: 2128,
        granted: 9,
        mask: yalain_world::skills::mask::TRAINED,
        cost: 0,
        children: 0,
        dependents: 0,
        spent: 0,
    });
    let with = ratings::sum(&h.server, Rater::Player(world), &level);
    assert!((without - 400.0).abs() < 1e-9, "{without}");
    assert!((with - 409.0).abs() < 1e-9, "{with}");
    // Raised by experience, its rating is the level its advancement table gives: a level 85 hero of
    // 2017 held 135,535,620,313 in it, and its accuracy read 400 points over the level part's 400.
    let p = h.server.players.get_mut(&world).expect("the player");
    p.play.skills.retain(|k| k.skill != 2128);
    p.play.skills.push(yalain_world::state::SkillState {
        skill: 2123,
        granted: 0,
        mask: yalain_world::skills::mask::TRAINED,
        cost: 0,
        children: 0,
        dependents: 0,
        spent: 135_535_620_313,
    });
    yalain_world::quals::set_int(&mut p.qualities, yalain_world::examine::LEVEL, 85);
    let raised = ratings::sum(&h.server, Rater::Player(world), &level);
    assert!((raised - 800.0).abs() < 1e-9, "{raised}");
}

/// Every used skill reads the chance its class sets that a landed blow takes the damage pool, and
/// its measure of the pool: the basic attacks 0.1, the specials 0.4, 0.6 or 0.8 by their strength,
/// the rest 0 (a few basic attacks of a class's own 0.4 or 0.6); every measure 1 but Backstab's half
/// and Nibble's none. A skill not used reads none.
/// Behaviour: server.skills.damage-pool-read
#[test]
fn every_used_skill_reads_its_damage_pool_chance_and_measure() {
    let t = Portal::open().skills();
    let of = |k: u32| {
        let d = &t.skills[&k];
        (d.damage_pool_chance, d.damage_pool_modifier)
    };
    // Hum_Me_AutoAttack1, Hum_Me_FindHole, Hum_Me_Backstab, Mn_Me_Nibble.
    assert_eq!(of(122), (Some(0.1), Some(1.0)));
    assert_eq!(of(171), (Some(0.4), Some(1.0)));
    assert_eq!(of(163), (Some(0.6), Some(0.5)));
    assert_eq!(of(2179), (Some(0.0), Some(0.0)));
    let mut by_chance = std::collections::BTreeMap::new();
    for d in t.skills.values() {
        assert_eq!(d.active, d.damage_pool_chance.is_some(), "{}", d.id);
        assert_eq!(d.active, d.damage_pool_modifier.is_some(), "{}", d.id);
        if let Some(c) = d.damage_pool_chance {
            *by_chance
                .entry(dereth_primitives::num::to_i32((c * 10.0).round()))
                .or_insert(0) += 1;
        }
    }
    let n = |c: i32| by_chance.get(&c).copied().unwrap_or(0);
    assert_eq!(
        (n(1), n(4), n(6), n(8)),
        (166, 245, 143, 91),
        "{by_chance:?}"
    );
    assert_eq!(
        by_chance.keys().copied().collect::<Vec<_>>(),
        [0, 1, 4, 6, 8]
    );
}

/// A hero's damage pool is its damage attribute (the rating of its class's damage attribute skill,
/// raised by experience through that skill's own table, times the skill's measure) times the
/// attack's measure, at the attack's chance: a Berserker of 2017 held 706,840,738,672 in it, a pool
/// of 610 for a basic attack at a tenth and 305 for Backstab; a Templar's skill at the same
/// experience rates 460 by its own table and measures 0.005 a point, 2. A player holding none has
/// none.
/// Behaviour: server.combat.damage-pool
#[test]
fn a_heros_damage_attribute_is_its_damage_pool() {
    use yalain_world::combat::damage_pool;
    use yalain_world::rules::DamagePool;
    let mut h = yalain_testkit::Harness::new();
    h.server.skill_table = Portal::open().skills();
    let (_, _) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    // Hum_Me_AutoAttack1 and Hum_Me_Backstab.
    let (basic, backstab) = (122, 163);
    assert_eq!(damage_pool(&h.server, world, basic).points, 0);
    let hold = |h: &mut yalain_testkit::Harness, skill: u32| {
        let p = h.server.players.get_mut(&world).expect("the player");
        p.play.skills.retain(|k| ![1142, 1516].contains(&k.skill));
        p.play.skills.push(yalain_world::state::SkillState {
            skill,
            granted: 0,
            mask: yalain_world::skills::mask::TRAINED,
            cost: 0,
            children: 0,
            dependents: 0,
            spent: 706_840_738_672,
        });
    };
    // Lug_Me_Berserker_Hero_AttrMajorDamage.
    hold(&mut h, 1142);
    assert_eq!(
        damage_pool(&h.server, world, basic),
        DamagePool {
            points: 610,
            chance: 0.1
        }
    );
    assert_eq!(
        damage_pool(&h.server, world, backstab),
        DamagePool {
            points: 305,
            chance: 0.6
        }
    );
    // Emp_Me_Templar_Hero_AttrDamage.
    hold(&mut h, 1516);
    assert_eq!(damage_pool(&h.server, world, basic).points, 2);
}

/// How long what bodies play takes, as the server reads it: the cycles and story hooks of a swing by
/// race and stance, two blows, a helpful hook, a chest's opening and closing; and what the skills'
/// classes and definitions say beside them.
mod timings {
    use auberean_primitives::DataId;
    use yalain_testkit::authored::Portal;
    use yalain_world::timings::{self, Timeline, Timings};

    /// The six player looks.
    const HUMAN_MALE: u32 = 0x1F00_0023;
    const HUMAN_FEMALE: u32 = 0x1F00_0024;
    const LUGIAN_MALE: u32 = 0x1F00_0025;
    const TUMEROK_MALE: u32 = 0x1F00_0026;
    const EMPYREAN_MALE: u32 = 0x1F00_062C;
    const EMPYREAN_FEMALE: u32 = 0x1F00_0631;

    /// Stances.
    const ONE_HANDED: u32 = 0x4100_000A;
    const HANDBLADE: u32 = 0x4100_000F;
    const POLEARM: u32 = 0x4100_000C;
    const STAVE: u32 = 0x4100_0011;

    /// Behaviors.
    const SWING: u32 = 0x4100_0089;
    const TWO_BLADES: u32 = 0x4100_0077;
    const HEAL: u32 = 0x4100_00C2;
    const ON_ITEM: u32 = 0x4100_009D;

    fn timings() -> Timings {
        let p = Portal::open();
        Timings::new(p.dat, p.ctx)
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    fn played(t: &Timings, look: u32, mode: u32, behavior: u32) -> timings::Timeline {
        let plays = t.plays_of_record(look).expect("the look plays");
        t.timeline(&plays, mode, behavior)
            .expect("the behavior plays there")
    }

    /// A recipe made with the athame, three cycles, is let go and made as the maker's body plays
    /// the athame's clip at peace, not in its weapon's stance: a human's, 2.5 s long with a short
    /// loop late in it, lets go about 2.34 s after the animation begins and makes about 2.56 s
    /// after (2017: 2.314 and 2.689 s, 11 makings); a Lugian's, 1.333 s long, about 1.05 and
    /// 1.36 s after.
    /// Behaviour: server.craft.timed-by-the-hold-loop
    #[test]
    fn a_makings_let_go_and_result_follow_the_makers_body_at_peace() {
        use auberean_protocol::types::VisualDesc;
        use auberean_protocol::{queue, ClientMessage, ServerMessage};
        use auberean_script::args::Arg;
        use auberean_script::library::Elem;
        use auberean_script::native_object::Item;
        use yalain_testkit::play::server_call;
        use yalain_testkit::{Harness, GRANT_MINES_RECIPE, IRON, MINES_RECIPE, MINES_SWORD};
        use yalain_world::craft::function;
        const ATHAME: u32 = 0x4100_0156;
        let p = Portal::open();
        for (look, released, made) in [(HUMAN_MALE, 2.335, 2.556), (LUGIAN_MALE, 1.050, 1.356)] {
            let mut h = Harness::new();
            h.server.timings = Some(Timings::new(p.dat.clone(), p.ctx.clone()));
            for t in [IRON, MINES_SWORD] {
                if h.server.catalog.get(t).is_none() {
                    h.server.catalog.insert(yalain_testkit::test_template(
                        t,
                        0x200,
                        yalain_content::Props::default(),
                    ));
                }
            }
            let recipe = h
                .server
                .crafting
                .recipes
                .get_mut(&MINES_RECIPE)
                .expect("the recipe");
            recipe.animation = ATHAME;
            recipe.cycles = 3;
            let (b, me) = h.player_in_world("one", "Elara");
            h.bots[b].send(
                true,
                queue::WEENIE,
                &ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
            );
            h.run(5);
            let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
            h.server.players.get_mut(&world).expect("in").look = VisualDesc {
                bits: VisualDesc::PARENT,
                parent: look,
                ..VisualDesc::default()
            };
            let clock = h.clock();
            let cast = yalain_world::effects::Cast {
                caster: me,
                spellcraft: 1.0,
                ..yalain_world::effects::Cast::default()
            };
            yalain_world::effects::apply(
                &mut h.server,
                &mut h.net,
                world,
                GRANT_MINES_RECIPE,
                cast,
                clock,
            );
            yalain_world::inventory::give(&mut h.server, &mut h.net, world, IRON, 20);
            h.run(2);
            let iron = h.server.players[&world]
                .play
                .items
                .iter()
                .find(|i| i.template == IRON)
                .map(|i| i.id)
                .expect("the iron");
            let mut g = yalain_world::graph::Builder::new();
            g.native(
                8,
                yalain_world::graph::hash(
                    Elem::Word,
                    Elem::Long,
                    0,
                    &[(Item::Word(1), Item::Long(iron))],
                ),
            );
            let from = h.bots[b].inbox.len();
            h.bots[b].send(
                true,
                queue::WEENIE,
                &server_call(
                    function::EXECUTE,
                    &[
                        Arg::LongInt(0),
                        Arg::Object(g.graph()),
                        Arg::Int(0),
                        Arg::Int(MINES_RECIPE),
                    ],
                ),
            );
            let seen = |h: &Harness, what: &dyn Fn(&ServerMessage) -> bool| {
                h.world_messages(b, from).iter().any(what)
            };
            let plays = |m: &ServerMessage| matches!(m, ServerMessage::PlayBehavior(e) if e.sender.id == me && e.action.behavior == ATHAME);
            let lets_go = |m: &ServerMessage| matches!(m, ServerMessage::LetGoBehavior(e) if e.sender.id == me && e.action.behavior == ATHAME);
            let answers = |m: &ServerMessage| matches!(m, ServerMessage::PlayerCall(c) if c.function.0 == function::EXECUTED);
            let fine = |h: &mut Harness, what: &dyn Fn(&ServerMessage) -> bool| {
                let began = h.now.0;
                while !seen(h, what) && h.now.0 - began < 12.0 {
                    h.step_by(0.005);
                }
                assert!(seen(h, what), "{look:08X}: it came");
                h.now.0
            };
            let began = fine(&mut h, &plays);
            let release = fine(&mut h, &lets_go) - began;
            assert!(
                (release - released).abs() < 0.02,
                "{look:08X}: let go {release:.3} s in"
            );
            let result = fine(&mut h, &answers) - began;
            assert!(
                (result - made).abs() < 0.02,
                "{look:08X}: made {result:.3} s in"
            );
        }
    }

    /// The hold loops the crafts' animations play in, as the install's clips hold them at peace: a
    /// human's athame 2.5 s long with a short loop late in it, a Lugian's 1.333 s, a human's
    /// default craft 2.375 s with its loop from 0.21 to 0.61 of it, a human's armor work nearly all
    /// loop; so an athame recipe of three cycles is let go about 2.3 s in and made about 2.6 s in
    /// (2017: 2.314 and 2.689 s for the human's clip, 11 makings; 1.089 s let go for the Lugian's).
    /// Behaviour: server.craft.timed-by-the-hold-loop
    #[test]
    fn the_crafts_animations_hold_loops_are_the_install_clips() {
        const PEACE: u32 = 0x4000_0001;
        const ATHAME: u32 = 0x4100_0156;
        const DEFAULT: u32 = 0x4100_00A4;
        const ARMOR: u32 = 0x4100_0148;
        let t = timings();
        let held = |look: u32, behavior: u32| {
            let plays = t.plays_of_record(look).expect("the look plays");
            t.hold_loop(&plays, PEACE, behavior)
                .expect("the behavior holds")
        };
        let athame = held(HUMAN_MALE, ATHAME);
        assert!(close(athame.period, 2.5), "{athame:?}");
        assert!(
            close(athame.start, 0.911_5) && close(athame.end, 0.919),
            "{athame:?}"
        );
        assert_eq!(held(HUMAN_FEMALE, ATHAME), athame);
        let lugian = held(LUGIAN_MALE, ATHAME);
        assert!(close(lugian.period, 1.333_33), "{lugian:?}");
        let default = held(HUMAN_MALE, DEFAULT);
        assert!(close(default.period, 2.375), "{default:?}");
        assert!(
            close(default.start, 0.21) && close(default.end, 0.61),
            "{default:?}"
        );
        let armor = held(HUMAN_MALE, ARMOR);
        assert!(
            close(armor.period, 2.0) && armor.length() > 1.97,
            "{armor:?}"
        );
        let (release, made) = yalain_world::craft::timing_of(Some(athame), 3);
        assert!((release - 2.335).abs() < 0.01 && (made - 2.556).abs() < 0.01);
        let (release, _) = yalain_world::craft::timing_of(Some(lugian), 3);
        assert!((release - 1.05).abs() < 0.01, "{release}");
    }

    /// A quest mine's pickaxe, held three cycles, is let go and the use answered as the miner's
    /// body plays the pickaxe's clip: a Tumerok's, 2 s long and nearly all loop, lets go about
    /// 5.91 s after the behavior begins and answers about 7.90 s after (2017: 5.963 and 7.86 s,
    /// the medians of 10 uses by a Tumerok); an Empyrean woman's, 1.6 s long, about 4.77 and
    /// 6.36 s after.
    /// Behaviour: server.craft.quest-mine-let-go
    #[test]
    fn a_quest_mines_let_go_and_answer_follow_the_miners_body() {
        use auberean_protocol::types::VisualDesc;
        use auberean_protocol::{queue, ClientMessage, ServerMessage};
        use yalain_content::{ContentObject, ContentPack, Description, Facts, Kind, Prop, Props};
        use yalain_testkit::play::{server_call, use_of};
        use yalain_testkit::{test_template, Harness};
        const MINE: u32 = 0x4700_18F2;
        const ORE: u32 = 0x4700_06C1;
        const PICKAXE: u32 = 0x4100_014D;
        const QUEST: u32 = 0x8000_02E5;
        const USE: u32 = 0x8216_0016;
        const USE_DONE: u32 = 0x8216_0021;
        let p = Portal::open();
        for (look, let_go, answered) in [
            (TUMEROK_MALE, 5.913, 7.898),
            (EMPYREAN_FEMALE, 4.767, 6.364),
        ] {
            let mut h = Harness::new();
            h.server.timings = Some(Timings::new(p.dat.clone(), p.ctx.clone()));
            h.server.catalog = yalain_testkit::test_catalog();
            let mut props = Props::default();
            props
                .set("Mine_Object", Prop::Word(ORE))
                .set("Mine_ObjectQuantity", Prop::Int(3))
                .set("Usage_RequiredQuest", Prop::Word(QUEST))
                .set("Usage_UserAnimation", Prop::Word(PICKAXE))
                .set("Usage_UserAnimationRepeatCount", Prop::Int(3));
            h.server.catalog.insert(test_template(MINE, 0x3A0, props));
            h.server
                .catalog
                .insert(test_template(ORE, 0x3A1, Props::default()));
            let mine = 0x4002_9900_0000_0091;
            h.server.content = ContentPack {
                objects: vec![ContentObject {
                    object: Some(mine),
                    template: MINE,
                    description: Description {
                        name_text: None,
                        package: 0x3A0,
                        look: 0x1F00_0001,
                        enter_fx: 0,
                        scale: None,
                        name: Some((0x1C06_0003, 0x2500_0003)),
                        numbers: [0; 6],
                        source: "authored for a test".into(),
                    },
                    cell: 0x0299_0109,
                    origin: [61.0, 241.0, -44.6],
                    rotation: [1.0, 0.0, 0.0, 0.0],
                    kind: Kind::Static,
                    label: String::new(),
                    placed: "authored for a test".into(),
                    destination: None,
                    facts: Facts::default(),
                    walks: None,
                    gate: None,
                }],
                ..ContentPack::default()
            };
            let (b, me) = h.player_in_world("one", "Elara");
            h.bots[b].send(
                true,
                queue::WEENIE,
                &ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
            );
            h.run(5);
            let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
            {
                let pl = h.server.players.get_mut(&world).expect("in");
                pl.look = VisualDesc {
                    bits: VisualDesc::PARENT,
                    parent: look,
                    ..VisualDesc::default()
                };
                pl.play.quests.push(yalain_world::state::QuestState {
                    quest: QUEST,
                    status: yalain_world::quests::status::UNDERWAY,
                    phase: 1,
                    started: 0,
                    updated: 0,
                });
            }
            let from = h.bots[b].inbox.len();
            h.bots[b].send(true, queue::WEENIE, &server_call(USE, &[use_of(mine, me)]));
            let seen = |h: &Harness, what: &dyn Fn(&ServerMessage) -> bool| {
                h.world_messages(b, from).iter().any(what)
            };
            let plays = |m: &ServerMessage| matches!(m, ServerMessage::PlayBehavior(e) if e.sender.id == me && e.action.behavior == PICKAXE);
            let lets_go = |m: &ServerMessage| matches!(m, ServerMessage::LetGoBehavior(e) if e.sender.id == me && e.action.behavior == PICKAXE);
            let answers = |m: &ServerMessage| matches!(m, ServerMessage::PlayerCall(c) if c.function.0 == USE_DONE);
            let fine = |h: &mut Harness, what: &dyn Fn(&ServerMessage) -> bool| {
                let began = h.now.0;
                while !seen(h, what) && h.now.0 - began < 12.0 {
                    h.step_by(0.005);
                }
                assert!(seen(h, what), "{look:08X}: it came");
                h.now.0
            };
            let began = fine(&mut h, &plays);
            let released = fine(&mut h, &lets_go) - began;
            assert!(
                (released - let_go).abs() < 0.02,
                "{look:08X}: let go {released:.3} s in"
            );
            let done = fine(&mut h, &answers) - began;
            assert!(
                (done - answered).abs() < 0.02,
                "{look:08X}: answered {done:.3} s in"
            );
        }
    }

    /// A one-handed swing lands at its clip's first story hook, which differs by race: a human's
    /// 0.520 s into its 1.417 s cycle (it has three), a Lugian's 0.670, a Tumerok's 0.704. Its blow is
    /// told 0.041 s after the hook over the time scale (2017: the medians of 6,583 basic swings were
    /// the hook's own plus 0.039 to 0.044 s for each race).
    /// Behaviour: server.timings.blows-land-at-their-clips-hooks
    #[test]
    fn a_swing_lands_at_its_clips_first_hook_by_race() {
        let t = timings();
        let human = played(&t, HUMAN_MALE, ONE_HANDED, SWING);
        assert!(close(human.period, 1.416_67), "{human:?}");
        assert_eq!(human.hooks.len(), 3, "{human:?}");
        assert!(close(human.hook(1), 0.5202), "{human:?}");
        assert_eq!(played(&t, HUMAN_FEMALE, ONE_HANDED, SWING), human);
        let lugian = played(&t, LUGIAN_MALE, ONE_HANDED, SWING);
        assert!(close(lugian.hook(1), 0.6696), "{lugian:?}");
        let tumerok = played(&t, TUMEROK_MALE, ONE_HANDED, SWING);
        assert!(close(tumerok.hook(1), 0.7043), "{tumerok:?}");
        let at = timings::lands(&human, 1, 1.05);
        assert!((at - (0.5202 / 1.05 + 0.041)).abs() < 1e-3, "{at}");
    }

    /// Two blades swing twice in a Tumerok's hands: two hooks, 0.749 and 1.194 s into a 1.875 s
    /// cycle, each blow at its own. A human's clip of the same behavior has one hook, so its second
    /// blow lands at the cycle's end, 2.042 s.
    /// Behaviour: server.timings.blows-land-at-their-clips-hooks
    #[test]
    fn two_blows_land_at_their_own_hooks_or_the_cycles_end() {
        let t = timings();
        let tumerok = played(&t, TUMEROK_MALE, HANDBLADE, TWO_BLADES);
        assert!(close(tumerok.period, 1.875), "{tumerok:?}");
        assert!(close(tumerok.hook(1), 0.7486), "{tumerok:?}");
        assert!(close(tumerok.hook(2), 1.1935), "{tumerok:?}");
        let human = played(&t, HUMAN_MALE, HANDBLADE, TWO_BLADES);
        assert_eq!(human.hooks.len(), 1, "{human:?}");
        assert!(close(human.hook(2), human.period), "{human:?}");
        assert!(close(human.period, 2.041_67), "{human:?}");
    }

    /// A heal's effects come at its hook (a human's 0.651 s into its staff's cycle); an effect on an
    /// item with a polearm in a Lugian's hands waits for 2.261 s of its 3.292 s stance, a human's with
    /// one 0.520 s (2017: 0.667 and 0.722 s for the heal, 2.21 to 2.34 s on polearms, 0.46 to 0.69 s
    /// on shields).
    /// Behaviour: server.timings.blows-land-at-their-clips-hooks
    #[test]
    fn a_helpful_hook_comes_at_its_clips_hook_and_a_polearms_later() {
        let t = timings();
        assert!(close(played(&t, HUMAN_MALE, STAVE, HEAL).hook(1), 0.651));
        let lugian = played(&t, LUGIAN_MALE, POLEARM, ON_ITEM);
        assert!(close(lugian.hook(1), 2.2614), "{lugian:?}");
        assert!(close(lugian.period, 3.291_67), "{lugian:?}");
        assert!(close(
            played(&t, HUMAN_MALE, POLEARM, ON_ITEM).hook(1),
            0.5202
        ));
    }

    /// A player's look as it is sent plays as its parent does; a look that sets its own part groups
    /// and table plays those.
    /// Behaviour: server.timings.blows-land-at-their-clips-hooks
    #[test]
    fn a_sent_look_plays_as_its_parent_or_its_own_groups() {
        use auberean_protocol::types::VisualDesc;
        let t = timings();
        let sent = VisualDesc {
            bits: VisualDesc::PARENT,
            parent: TUMEROK_MALE,
            ..VisualDesc::default()
        };
        let plays = t.plays_of(&sent).expect("it plays");
        assert_eq!(Some(plays.clone()), t.plays_of_record(TUMEROK_MALE));
        assert_eq!(plays.table, DataId(0x4400_0001));
        let swing = t.timeline(&plays, ONE_HANDED, SWING).expect("a swing");
        assert!(close(swing.hook(1), 0.7043));
    }

    /// A recall's power-up and its last stretch follow its user's race, as the install's clips
    /// time them: ten cycles of its body's power-up (a human's 1.292 s, a Lugian's 1.333, a
    /// Tumerok's 1.208, an Empyrean's 0.967), a little short; then portal space at its story's hook
    /// for Lifestone Recall (2.476, 0.636, 0.699 s), at its story's end for a city's (2.667, 1.25,
    /// 1.417 s), over the story's time scale (2017, 744 recalls: power-ups 12.69, 13.07, 11.87 s;
    /// last stretches 2.39, 0.64, 0.70 and 2.62, 1.25, 1.39 s at time scales near 1.05). An
    /// Empyrean's story has no hook, so every recall of theirs leaves at its end, a male's at 0.967
    /// s and a female's at 1.667 (2017, 3 recalls: power-ups 9.57 to 9.60 s; last stretches 0.90 and
    /// 0.93 s for a male at time scales 1.09 and 1.18, 1.58 s for a female at 1.06).
    /// Behaviour: server.timings.a-recall-follows-its-users-race
    #[test]
    fn a_recalls_power_up_and_way_to_portal_space_follow_its_users_race() {
        use auberean_protocol::types::VisualDesc;
        use yalain_world::effect_defs::Recall;
        use yalain_world::skill_use::{
            powerup_length, recall_to_portal, LIFESTONE_RECALL, PORTAL_AFTER_CYCLE,
            PORTAL_AFTER_HOOK, POWERUP_LEAD,
        };
        const RECALL_STORY: u32 = 0x4100_00D5;
        let p = Portal::open();
        let mut h = yalain_testkit::Harness::new();
        h.server.timings = Some(Timings::new(p.dat.clone(), p.ctx.clone()));
        h.server.skill_table = p.skills();
        let usage = h.server.skill_table.skills[&LIFESTONE_RECALL]
            .usage
            .clone()
            .expect("the recall's use");
        let states: Vec<u32> = usage
            .user_effects
            .iter()
            .chain(&usage.target_effects)
            .copied()
            .collect();
        h.server.effect_table = p.effects(&states);
        let (_, me) = h.player_in_world("one", "Elara");
        let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
        let near = |a: f64, b: f64| (a - b).abs() < 0.002;
        for (look, cycle, hook, end) in [
            (HUMAN_MALE, 1.291_667, Some(2.475_835), 2.666_67),
            (HUMAN_FEMALE, 1.291_667, Some(2.475_835), 2.666_67),
            (LUGIAN_MALE, 1.333_333, Some(0.635_594), 1.25),
            (TUMEROK_MALE, 1.208_333, Some(0.698_998), 1.416_67),
            (EMPYREAN_MALE, 0.966_667, None, 0.966_667),
            (EMPYREAN_FEMALE, 0.966_667, None, 1.666_667),
        ] {
            h.server.players.get_mut(&world).expect("in").look = VisualDesc {
                bits: VisualDesc::PARENT,
                parent: look,
                ..VisualDesc::default()
            };
            let up = powerup_length(&h.server, world, LIFESTONE_RECALL, &usage);
            assert!(near(up, 10.0 * cycle - POWERUP_LEAD), "{look:08X}: {up}");
            let link = recall_to_portal(&h.server, world, &Recall::Link(0), RECALL_STORY, 1.05);
            let left = hook.map_or(end / 1.05 + PORTAL_AFTER_CYCLE, |hook| {
                hook / 1.05 + PORTAL_AFTER_HOOK
            });
            assert!(near(link, left), "{look:08X}: {link}");
            let named = Recall::Named {
                names: Vec::new(),
                told: true,
            };
            let city = recall_to_portal(&h.server, world, &named, RECALL_STORY, 1.05);
            assert!(
                near(city, end / 1.05 + PORTAL_AFTER_CYCLE),
                "{look:08X}: {city}"
            );
            let hall = recall_to_portal(&h.server, world, &Recall::Allegiance, RECALL_STORY, 1.05);
            assert!(near(hall, city), "{look:08X}");
        }
    }

    /// A Tumerok's Lifestone Recall, used, tells its story ten of its body's power-up cycles after
    /// it began, less a little (11.85 s, where a human's took 12.69), and enters portal space at its
    /// story's hook over the story's time scale.
    /// Behaviour: server.timings.a-recall-follows-its-users-race
    #[test]
    fn a_tumeroks_lifestone_recall_tells_its_story_and_leaves_by_its_own_clips() {
        use auberean_protocol::types::VisualDesc;
        use auberean_protocol::{queue, ServerMessage};
        use auberean_script::args::Arg;
        use yalain_world::skill_use::{LIFESTONE_RECALL, PORTAL_AFTER_HOOK, POWERUP_LEAD};
        let p = Portal::open();
        let mut h = yalain_testkit::Harness::new();
        h.server.timings = Some(Timings::new(p.dat.clone(), p.ctx.clone()));
        let (b, me) = h.player_in_world("one", "Elara");
        h.run(10);
        h.arm(b, me, 0x4700_051C);
        let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
        {
            let pl = h.server.players.get_mut(&world).expect("in");
            pl.look = VisualDesc {
                bits: VisualDesc::PARENT,
                parent: TUMEROK_MALE,
                ..VisualDesc::default()
            };
            let at = pl.position;
            pl.places.push((yalain_world::places::kind::LIFESTONE, at));
        }
        h.all_hold(LIFESTONE_RECALL);
        h.bots[b].send(
            true,
            queue::WEENIE,
            &yalain_testkit::play::server_call(
                yalain_world::skill_use::function::USE,
                &[Arg::Int(1), Arg::Int(LIFESTONE_RECALL), Arg::LongInt(0)],
            ),
        );
        let began = h.now.0;
        let told = |h: &yalain_testkit::Harness| {
            h.world_messages(b, 0).iter().any(|m| {
                matches!(m, ServerMessage::DoStory(e) if e.sender.id == me && e.action.skill == LIFESTONE_RECALL)
            })
        };
        assert!(h.run_until(2000, |h| told(h)), "its story");
        let story_at = h.now.0;
        let up = story_at - began;
        assert!((up - (10.0 * 1.208_333 - POWERUP_LEAD)).abs() < 0.2, "{up}");
        let ts = h.server.players[&world]
            .using
            .as_ref()
            .map_or(1.0, |x| f64::from(x.time_scale));
        assert!(
            h.run_until(2000, |h| h.server.players[&world].trip.is_some()),
            "portal space"
        );
        let last = h.now.0 - story_at;
        assert!(
            (last - (0.698_998 / ts + PORTAL_AFTER_HOOK)).abs() < 0.1,
            "{last}"
        );
    }

    /// Inner Calm used at rest, by a player of the look given and with its power-up's cycles as
    /// given: the time from its power-up to its story on the server's clock, stepped finely.
    fn inner_calm_powers_up_for(look: u32, cycles: f32) -> f64 {
        use auberean_protocol::types::VisualDesc;
        use auberean_protocol::{queue, ServerMessage};
        use auberean_script::args::Arg;
        use yalain_testkit::INNER_CALM;
        let p = Portal::open();
        let mut h = yalain_testkit::Harness::new();
        h.server.timings = Some(Timings::new(p.dat.clone(), p.ctx.clone()));
        h.server.skill_table = p.skills();
        if let Some(u) = h
            .server
            .skill_table
            .skills
            .get_mut(&INNER_CALM)
            .and_then(|d| d.usage.as_mut())
        {
            u.powerup = cycles;
        }
        let (b, me) = h.player_in_world("one", "Elara");
        h.run(10);
        h.arm(b, me, 0x4700_051C);
        let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
        {
            let pl = h.server.players.get_mut(&world).expect("in");
            pl.look = VisualDesc {
                bits: VisualDesc::PARENT,
                parent: look,
                ..VisualDesc::default()
            };
            yalain_world::quals::set_int(&mut pl.qualities, 259, 400);
            yalain_world::quals::set_int(
                &mut pl.qualities,
                yalain_world::player::quality::VIGOR_MAX,
                400,
            );
        }
        h.all_hold(INNER_CALM);
        h.bots[b].send(
            true,
            queue::WEENIE,
            &yalain_testkit::play::server_call(
                yalain_world::skill_use::function::USE,
                &[Arg::Int(1), Arg::Int(INNER_CALM), Arg::LongInt(me)],
            ),
        );
        // From the power-up's start to the story, as the client gets them (both a step after the
        // server sent them).
        let seen = |h: &yalain_testkit::Harness, story: bool| {
            h.world_messages(b, 0).iter().any(|m| match m {
                ServerMessage::DoStory(e) => {
                    story && e.sender.id == me && e.action.skill == INNER_CALM
                }
                ServerMessage::PlayBehavior(e) => !story && e.sender.id == me,
                _ => false,
            })
        };
        let mut began = None;
        for _ in 0..2000 {
            if began.is_none() && seen(&h, false) {
                began = Some(h.now.0);
            }
            if let Some(t) = began.filter(|_| seen(&h, true)) {
                return h.now.0 - t;
            }
            h.step_by(0.005);
        }
        panic!("no story");
    }

    /// A special's power-up runs as many of its body's cycles of the power-up behavior as its
    /// definition says, less a little: Inner Calm's one cycle 1.292 s for a human, 1.333 for a
    /// Lugian, less 0.04 (2017: medians of 1.248 to 1.308 and 1.348 to 1.357 s by mode); two cycles
    /// of a Lugian's 2.627 (2017: 2.644 to 2.656 s). A portal's summoning powers up as a recall does
    /// (2017: 11.886 and 11.867 s by the same players).
    /// Behaviour: server.timings.a-power-up-follows-its-users-body
    #[test]
    fn a_specials_power_up_runs_its_users_body_cycles_less_a_little() {
        use auberean_protocol::types::VisualDesc;
        use yalain_world::skill_use::{powerup_length, LIFESTONE_RECALL, SPECIAL_POWERUP_LEAD};
        const SUMMON_PORTAL: u32 = 872;
        let p = Portal::open();
        let mut h = yalain_testkit::Harness::new();
        h.server.timings = Some(Timings::new(p.dat.clone(), p.ctx.clone()));
        h.server.skill_table = p.skills();
        let (_, me) = h.player_in_world("one", "Elara");
        let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
        h.server.players.get_mut(&world).expect("in").look = VisualDesc {
            bits: VisualDesc::PARENT,
            parent: TUMEROK_MALE,
            ..VisualDesc::default()
        };
        let length = |h: &yalain_testkit::Harness, skill: u32| {
            let u = h.server.skill_table.skills[&skill]
                .usage
                .clone()
                .expect("used");
            powerup_length(&h.server, world, skill, &u)
        };
        assert!(
            (length(&h, SUMMON_PORTAL) - length(&h, LIFESTONE_RECALL)).abs() < 1e-9,
            "a summoning powers up as a recall"
        );
        for (look, cycles, period) in [
            (HUMAN_MALE, 1.0, 1.291_667),
            (LUGIAN_MALE, 1.0, 1.333_333),
            (LUGIAN_MALE, 2.0, 1.333_333),
        ] {
            let up = inner_calm_powers_up_for(look, cycles);
            let want = f64::from(cycles) * period - SPECIAL_POWERUP_LEAD;
            assert!(
                (up - want).abs() < 0.02,
                "{look:08X} x{cycles}: {up}, not {want}"
            );
        }
    }

    /// A Tumerok's Lifestone Recall asked inside a run of attacks waits for the run's next swing,
    /// then powers up for ten of its body's power-up cycles, less a little, as one asked at rest.
    /// Behaviour: server.timings.a-recall-follows-its-users-race
    #[test]
    fn a_tumeroks_recall_asked_inside_a_run_powers_up_by_its_own_clips() {
        use auberean_protocol::types::VisualDesc;
        use auberean_protocol::{queue, ServerMessage};
        use auberean_script::args::Arg;
        use yalain_world::skill_use::{LIFESTONE_RECALL, POWERUP_LEAD};
        const POWER_UP: u32 = 0x4100_00BF;
        let p = Portal::open();
        let mut h = yalain_testkit::Harness::new();
        h.server.timings = Some(Timings::new(p.dat.clone(), p.ctx.clone()));
        h.add_creatures(1);
        let (b, me) = h.player_in_world("one", "Elara");
        h.bots[b].send(
            true,
            queue::WEENIE,
            &auberean_protocol::ClientMessage::SceneRenderingComplete(
                auberean_protocol::login::Empty,
            ),
        );
        h.run(10);
        h.arm(b, me, 0x4700_051C);
        let beetle = h
            .server
            .things
            .by_id
            .values()
            .find(|t| t.template == yalain_testkit::TEST_CREATURE)
            .map(|t| t.id)
            .expect("the camp's beetle");
        if let Some(t) = h.server.things.get_mut(beetle) {
            t.max_health = 1_000_000;
            t.health = 1_000_000;
        }
        let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
        {
            let pl = h.server.players.get_mut(&world).expect("in");
            pl.look = VisualDesc {
                bits: VisualDesc::PARENT,
                parent: TUMEROK_MALE,
                ..VisualDesc::default()
            };
            let at = pl.position;
            pl.places.push((yalain_world::places::kind::LIFESTONE, at));
        }
        h.bots[b].send(
            true,
            queue::WEENIE,
            &yalain_testkit::play::server_call(0x8204_0008, &[Arg::LongInt(beetle)]),
        );
        let swings = |h: &yalain_testkit::Harness| {
            h.world_messages(b, 0)
                .iter()
                .filter(|m| matches!(m, ServerMessage::DoStory(e) if e.sender.id == me))
                .count()
        };
        assert!(h.run_until(4000, |h| swings(h) >= 2), "the run's swings");
        assert!(h.server.players[&world].attacking.is_some(), "in a run");
        h.all_hold(LIFESTONE_RECALL);
        let from = h.bots[b].inbox.len();
        h.bots[b].send(
            true,
            queue::WEENIE,
            &yalain_testkit::play::server_call(
                yalain_world::skill_use::function::USE,
                &[Arg::Int(13), Arg::Int(LIFESTONE_RECALL), Arg::LongInt(0)],
            ),
        );
        let powers_up = |h: &yalain_testkit::Harness| {
            h.world_messages(b, from).iter().any(|m| {
                matches!(m, ServerMessage::PlayBehavior(e) if e.sender.id == me && e.action.behavior == POWER_UP)
            })
        };
        assert!(h.run_until(4000, |h| powers_up(h)), "its power-up");
        let began = h.now.0;
        let told = |h: &yalain_testkit::Harness| {
            h.world_messages(b, from).iter().any(|m| {
                matches!(m, ServerMessage::DoStory(e) if e.sender.id == me && e.action.skill == LIFESTONE_RECALL)
            })
        };
        assert!(h.run_until(4000, |h| told(h)), "its story");
        let up = h.now.0 - began;
        assert!((up - (10.0 * 1.208_333 - POWERUP_LEAD)).abs() < 0.2, "{up}");
    }

    /// A behavior a body's table has no combination for plays nothing: the server takes a cycle it
    /// knows in its place.
    /// Behaviour: server.timings.blows-land-at-their-clips-hooks
    #[test]
    fn a_behavior_with_no_combination_plays_nothing() {
        let t = timings();
        let plays = t.plays_of_record(HUMAN_MALE).expect("it plays");
        assert!(t.timeline(&plays, ONE_HANDED, 0x4100_00B0).is_none());
        let unknown: Timeline = timings::unknown();
        assert!(unknown.period > 0.0 && !unknown.hooks.is_empty());
    }

    /// A chest opens and closes as its look's mode change plays: a sigil cache's clips 3.967 s each
    /// way, Isin Dule's Hoard 3.3 and 1.633, the High Shaman's Cache 3.0 and 0.867, the Ultra Chest's
    /// opening 1.0 and its closing the step's ramp, 0.25 s, a small chest 1.2 and 0.8 (2017: 3.95 and
    /// 3.94 s; 3.25 and 1.71; 2.99 and 0.94; 0.96 and 0.28; about 1.27 and 0.75).
    /// Behaviour: server.timings.chests-move-as-their-looks-play
    #[test]
    fn a_chest_opens_and_closes_as_its_looks_mode_change_plays() {
        const OPEN: u32 = 0x4100_0002;
        const CLOSED: u32 = 0x4100_0004;
        let t = timings();
        let p = Portal::open();
        let moves = |template: u32| {
            let look = p.template(template).description.look;
            let plays = t.plays_of_record(look).expect("its look plays");
            (
                t.mode_change(&plays, CLOSED, OPEN).expect("it opens"),
                t.mode_change(&plays, OPEN, CLOSED).expect("it closes"),
            )
        };
        let near =
            |(a, b): (f64, f64), (x, y): (f64, f64)| (a - x).abs() < 0.002 && (b - y).abs() < 0.002;
        for cache in [0x4700_0F51, 0x4700_0F58, 0x4700_0F61] {
            assert!(
                near(moves(cache), (3.967, 3.967)),
                "{cache:x} {:?}",
                moves(cache)
            );
        }
        assert!(
            near(moves(0x4700_0F6F), (3.3, 1.633)),
            "{:?}",
            moves(0x4700_0F6F)
        );
        assert!(
            near(moves(0x4700_0F4C), (3.0, 0.867)),
            "{:?}",
            moves(0x4700_0F4C)
        );
        assert!(
            near(moves(0x4700_0F39), (1.0, 0.25)),
            "{:?}",
            moves(0x4700_0F39)
        );
        assert!(
            near(moves(0x4700_0F4B), (1.2, 0.8)),
            "{:?}",
            moves(0x4700_0F4B)
        );
    }

    /// The chest `0x47000F6A` is drawn as Isin Dule's Hoard is, and so moves as the Hoard does, not as
    /// the sigil caches (2017: its look 0x1F00085E, the Hoard's).
    /// Behaviour: server.timings.chests-move-as-their-looks-play
    #[test]
    fn the_chest_drawn_as_the_hoard_moves_as_the_hoard() {
        let p = Portal::open();
        let look = |t: u32| p.template(t).description.look;
        assert_eq!(look(0x4700_0F6A), look(0x4700_0F6F));
        assert_eq!(look(0x4700_0F6A), 0x1F00_085E);
    }

    /// Moving cancels a use exactly when its skill's definition lacks the flag that keeps it: Deadeye,
    /// the staves' basic attacks and the heals are cancelled; a sword's swing and Riposte are not
    /// (2017: 455 of 455 players' skills and 210 of 210 creatures' and pets' told so).
    /// Behaviour: server.skills.moving-cancels-by-its-definition
    #[test]
    fn moving_cancels_a_use_as_its_skills_definition_says() {
        use yalain_world::skill_use::moving_cancels;
        let t = Portal::open().skills();
        let cancels = |skill: u32| moving_cancels(t.skills[&skill].usage.as_ref().expect("used"));
        for skill in [207, 62, 63, 64, 85, 93] {
            assert!(cancels(skill), "{skill}");
        }
        for skill in [122, 123, 176, 816, 1845] {
            assert!(!cancels(skill), "{skill}");
        }
    }

    /// A skill's taunt bonus and the share of its damage creatures notice are what its class sets: the
    /// Lashers' 2, Courage in Arms' 5, an Avenger's -0.5; the Pain skills' 0.5 noticed, the players'
    /// and the monsters' alike.
    /// Behaviour: server.creatures.harm-points-from-the-classes
    #[test]
    fn a_skills_harm_points_are_what_its_class_sets() {
        let t = Portal::open().skills();
        let taunts: [(u32, f32); 20] = [
            (326, -1.0),
            (701, 1.0),
            (706, 1.0),
            (838, 2.0),
            (840, 2.0),
            (852, 1.0),
            (854, 1.0),
            (856, 1.0),
            (857, 1.5),
            (867, 2.0),
            (1076, 3.5),
            (1221, 1.0),
            (1377, 1.0),
            (1433, -0.5),
            (1434, -0.5),
            (2189, 5.0),
            (2190, 5.0),
            (2191, 5.0),
            (2192, 5.0),
            (2193, 5.0),
        ];
        for (skill, points) in taunts {
            assert_eq!(t.skills[&skill].taunt_bonus, Some(points), "{skill}");
        }
        for skill in [
            322, 331, 333, 334, 860, 861, 1237, 1243, 1244, 1245, 1266, 1272, 1273, 1274,
        ] {
            assert_eq!(t.skills[&skill].notices_damage, Some(0.5), "{skill}");
        }
        assert_eq!(yalain_world::ai::harm_noticed(&t, 1076, 10_000), 10_350);
        assert_eq!(yalain_world::ai::harm_noticed(&t, 122, 10_000), 10_000);
    }

    /// What the picking-up behavior picks up moves as its clip on its user's body ends, which
    /// differs by race: a human's 1.792 s, a Lugian's 1.458, a Tumerok's 1.875. A transmute's items
    /// turn into money then, and a take-all's come into the pack (2017, from the behavior to the
    /// answer with neither jump nor attack meanwhile: transmutes 1.78, 1.49 and 1.88 s; take-alls
    /// 1.81, 1.56 and 1.89 s).
    /// Behaviour: server.inventory.transmute-waits-for-its-behavior
    #[test]
    fn transmutes_and_take_alls_wait_for_the_picking_up_clip_on_their_users_body() {
        use auberean_protocol::types::VisualDesc;
        use yalain_world::graph::{tag, Builder, Slot};
        use yalain_world::things::{Corpse, Kind, Thing};
        use yalain_world::{inventory, pack};
        #[allow(clippy::cast_possible_truncation)]
        let long = |v: u64| {
            [
                Slot::Tagged(tag::LONG, v as u32),
                Slot::Tagged(tag::HIGH, (v >> 32) as u32),
            ]
        };
        let p = Portal::open();
        for take_all in [false, true] {
            for (look, clip) in [
                (HUMAN_MALE, 1.791_67),
                (HUMAN_FEMALE, 1.791_67),
                (LUGIAN_MALE, 1.458_33),
                (TUMEROK_MALE, 1.875),
            ] {
                let mut h = yalain_testkit::Harness::new();
                h.server.timings = Some(Timings::new(p.dat.clone(), p.ctx.clone()));
                h.server.catalog = yalain_testkit::test_catalog();
                let (b, me) = h.player_in_world("one", "Elara");
                let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
                h.server.players.get_mut(&world).expect("in").look = VisualDesc {
                    bits: VisualDesc::PARENT,
                    parent: look,
                    ..VisualDesc::default()
                };
                let t = h
                    .server
                    .catalog
                    .get(yalain_testkit::TEST_ITEM)
                    .cloned()
                    .expect("template");
                let id = h.server.things.new_id();
                let mut corpse = Thing::of(id, &t, Kind::Corpse);
                corpse.at = Some(h.server.players[&world].position);
                let item = inventory::make_item(&mut h.server, yalain_testkit::TEST_ITEM, 1, 0)
                    .expect("made");
                let it = h.server.things.get_mut(item).expect("item");
                it.container = Some(id);
                it.value = 5;
                corpse.corpse = Some(Corpse {
                    killer: me,
                    contents: vec![item],
                    killer_level: 1,
                    expires: 1.0e12,
                    ..Default::default()
                });
                h.server.things.insert(corpse);
                let clock = h.clock();
                inventory::open(&mut h.server, &mut h.net, world, id, clock);
                h.run(8);
                let mut g = Builder::new();
                let (ask, done) = if take_all {
                    let mut slots = vec![Slot::Int(0), Slot::Int(0), Slot::Int(1)];
                    slots.extend([Slot::Int(0), Slot::Int(0), Slot::Int(0)]);
                    slots.extend(long(id));
                    slots.extend([Slot::Ref(None), Slot::Int(0), Slot::Int(0), Slot::Ref(None)]);
                    slots.extend(long(me));
                    g.object(pack::TAKE_ALL_DESC, &slots);
                    (pack::function::TAKE_ALL, pack::function::TAKE_ALL_DONE)
                } else {
                    g.object(
                        inventory::TRANSMUTE_DESC,
                        &[
                            Slot::Int(0),
                            Slot::Int(0),
                            Slot::Ref(None),
                            Slot::Int(1),
                            Slot::Int(0),
                            Slot::Int(0),
                            Slot::Int(0),
                            Slot::Int(0),
                            Slot::Long(id),
                            Slot::Ref(None),
                            Slot::Int(0),
                            Slot::Int(0),
                            Slot::Long(me),
                        ],
                    );
                    (
                        inventory::function::TRANSMUTE_ALL,
                        inventory::function::TRANSMUTE_ALL_DONE,
                    )
                };
                let from = h.bots[b].inbox.len();
                let answered =
                    |h: &yalain_testkit::Harness| h.calls(b, from).iter().any(|(f, _)| *f == done);
                h.bots[b].send(
                    true,
                    auberean_protocol::queue::WEENIE,
                    &yalain_testkit::play::server_call(
                        ask,
                        &[auberean_script::args::Arg::Object(g.graph())],
                    ),
                );
                h.step();
                let asked = h.now.0;
                while !answered(&h) {
                    assert!(h.now.0 < asked + 3.0, "{look:08X}: answered");
                    h.step();
                }
                let took = h.now.0 - asked;
                // Seen by the client within the world's next step after.
                assert!(
                    took >= clip && took < clip + 0.2,
                    "{look:08X}, take-all {take_all}: {took:.2} s, its clip {clip}"
                );
            }
        }
    }
}

/// The skills whose definitions cost focus read with their lines, from rating 1 to the skill's
/// cap: 310 of them, every one a hero skill; Tidal Wave 30 to 40 over 150 ratings (32 at 44),
/// Tanua's Gift 80 to 40 over 100 (62 at 45), Living Armor 55 to 65 (60 at 89), Portal Recall 70
/// to 1 over 10, the Forces 10. A skill that costs none reads as none.
/// Behaviour: server.skills.focus-cost-read
#[test]
fn the_skills_that_cost_focus_read_with_their_lines_and_all_are_hero_skills() {
    use yalain_world::skill_use::focus_cost;
    let t = Portal::open().skills();
    let costing: Vec<_> = t
        .skills
        .values()
        .filter(|d| d.usage.as_ref().is_some_and(|u| u.focus_add != (0.0, 0.0)))
        .collect();
    assert_eq!(costing.len(), 310);
    assert!(costing.iter().all(|d| d.hero_cost > 0), "hero skills");
    let at = |skill: u32, rating: f32| {
        let d = &t.skills[&skill];
        let u = d.usage.as_ref().expect("used");
        (u.focus_add, d.cap, focus_cost(u, d.cap, rating))
    };
    assert_eq!(at(1085, 44.0), ((-30.0, -40.0), 150, 32), "Tidal Wave");
    assert_eq!(at(1061, 45.0), ((-80.0, -40.0), 100, 62), "Tanua's Gift");
    assert_eq!(at(1081, 89.0), ((-55.0, -65.0), 150, 60), "Living Armor");
    assert_eq!(at(2170, 1.0), ((-70.0, -1.0), 10, 70), "Portal Recall");
    assert_eq!(at(1638, 5.0), ((-10.0, -10.0), 10, 10), "Armor Force");
    assert_eq!(at(207, 30.0).2, 0, "Deadeye costs none");
}

/// A creature's death as the install plays it: its corpse appears as its fall ends.
mod falls {
    use yalain_testkit::authored::Portal;
    use yalain_testkit::{Harness, STEP, TEST_CREATURE};
    use yalain_world::death;
    use yalain_world::timings::Timings;

    /// Carnage Shreth, Revenant Legionary, Axe Orb and Chaos Berserker.
    const CARNAGE_SHRETH: u32 = 0x4700_2AF6;
    const REVENANT_LEGIONARY: u32 = 0x4700_2C84;
    const AXE_ORB: u32 = 0x4700_083D;
    const CHAOS_BERSERKER: u32 = 0x4700_277B;

    /// A player beside a creature of the test world drawn as a template of the install, with the
    /// install's animations: the harness, the player's character and the creature.
    fn drawn_as(p: &Portal, template: u32) -> (Harness, u64, u64) {
        let look = p.template(template).description.look;
        let mut h = Harness::new();
        h.add_creatures(1);
        let (_, me) = h.player_in_world("one", "Killer");
        h.run(10);
        h.server.timings = Some(Timings::new(p.dat.clone(), p.ctx.clone()));
        let id = h
            .server
            .things
            .by_id
            .values()
            .find(|t| t.template == TEST_CREATURE && t.alive())
            .map(|t| t.id)
            .expect("a creature");
        let t = h.server.things.get_mut(id).expect("the creature");
        t.description.look = look;
        t.health = 10;
        t.max_health = 10;
        t.creature.as_mut().expect("a creature").stats.attacks_first = false;
        (h, me, id)
    }

    /// A creature's corpse appears as its fall ends in the pose it was drawn, and 0.03 s after: the
    /// install's death on its body, in its dead mode, the pose's slider picking the clip. A Carnage
    /// Shreth's corpse comes 4.24 s after the death in poses 0 and 3, 1.91 in 1 and 4, 1.78 in 2 and
    /// 5; a Revenant Legionary's 1.20 s but for pose 5's 2.03; an Axe Orb's 2.00 in every pose; a
    /// Chaos Berserker's 6.03 s, its body's own fall, where a part hung from the body plays for 12.42
    /// (2017's medians of the time from the death to the corpse: 4.29, 1.88 and 1.79 s over 1,031
    /// Carnage Shreths; 1.19 and 1.98 over 173 Revenant Legionaries; 1.98 to 2.01 over 369 Axe Orbs;
    /// 6.08 to 6.13 over 31 Chaos Berserkers).
    /// Behaviour: server.death.corpse-as-the-fall-ends
    #[test]
    fn a_creatures_corpse_appears_as_its_fall_in_its_pose_ends() {
        let p = Portal::open();
        let cases: [(u32, [f64; 6], [f64; 6]); 4] = [
            (
                CARNAGE_SHRETH,
                [4.208, 1.875, 1.750, 4.208, 1.875, 1.750],
                [4.29, 1.88, 1.79, 4.29, 1.88, 1.79],
            ),
            (
                REVENANT_LEGIONARY,
                [1.167, 1.167, 1.167, 1.167, 1.167, 2.000],
                [1.19, 1.19, 1.19, 1.19, 1.19, 1.98],
            ),
            (AXE_ORB, [1.967; 6], [1.98, 1.98, 1.99, 2.01, 2.00, 1.98]),
            (
                CHAOS_BERSERKER,
                [6.000; 6],
                [6.12, 6.08, 6.10, 6.10, 6.09, 6.13],
            ),
        ];
        for (template, falls, recorded) in cases {
            let (h, _, id) = drawn_as(&p, template);
            for pose in 0..6 {
                #[allow(clippy::cast_precision_loss)]
                let after = death::corpse_after(&h.server, id, pose as f32);
                let fall = falls[pose];
                assert!(
                    (after - (fall + 0.03)).abs() < 0.002,
                    "{template:#x} pose {pose}: {after} after a fall of {fall}"
                );
                assert!(
                    (after - recorded[pose]).abs() < 0.15,
                    "{template:#x} pose {pose}: {after} against 2017's {}",
                    recorded[pose]
                );
            }
        }
    }

    /// A Chaos Berserker killed: its corpse appears 6.03 s after its death, whatever its pose, its
    /// rights still kept two minutes from the death, and the creature leaves three seconds after its
    /// corpse.
    /// Behaviour: server.death.corpse-as-the-fall-ends
    #[test]
    fn a_killed_creatures_corpse_comes_as_its_fall_ends_and_its_rights_run_from_the_death() {
        let p = Portal::open();
        let (mut h, me, id) = drawn_as(&p, CHAOS_BERSERKER);
        let died = h.clock();
        yalain_world::combat::hurt_creature(&mut h.server, &mut h.net, id, me, 50, died);
        let corpse = |h: &Harness| {
            h.server
                .things
                .by_id
                .values()
                .find(|t| t.corpse.as_ref().is_some_and(|c| c.originator == id))
                .map(|t| t.id)
        };
        assert!(h.run_until(400, |h| corpse(h).is_some()), "a corpse");
        let made = h.now.0 - STEP - died.local.0;
        assert!(
            (made - 6.03).abs() <= STEP,
            "the corpse {made} s after the death"
        );
        let c = corpse(&h).expect("a corpse");
        let unlocks = h
            .server
            .things
            .get(c)
            .and_then(|t| t.corpse.as_ref())
            .map(|c| c.unlocks)
            .expect("its rights");
        let from_death = unlocks - died.local.0;
        assert!(
            (120.0..120.0 + STEP + 1e-9).contains(&from_death),
            "kept {from_death} s from the death"
        );
        let gone = |h: &Harness| h.server.things.get(id).is_none();
        let corpse_at = h.now.0;
        assert!(h.run_until(200, gone), "the creature leaves");
        let left = h.now.0 - corpse_at;
        assert!(
            (left - 3.0).abs() <= 2.0 * STEP,
            "it leaves {left} s after its corpse"
        );
    }
}

/// A creature's special with an area reads the area's radius from its skill's hook marked as an
/// area: the blast that strikes all about its target and the area missile 12.5 m; the plain strike,
/// whose hook gives a radius but no area mark, reaches its target alone.
/// Behaviour: server.creatures.area-specials-reach-everyone-in-their-radius
#[test]
fn a_creatures_area_specials_read_their_radius_from_the_hook_marked_as_an_area() {
    let t = Portal::open().skills();
    for (skill, radius) in [(1822, 12.5), (1853, 12.5), (981, 12.0), (1845, 0.0)] {
        let a = attack_skill(&t, skill, 1).expect("an attack");
        assert!((a.radius - radius).abs() < 1e-3, "{skill}: {}", a.radius);
    }
}

/// The level table holds each level's armor and shield caps: armor 704 and shield 228 at level
/// 50, armor 12 more each level after; shields 27, 39, 61, 86 and 120 at levels 20, 25, 30, 35 and
/// 40.
/// Behaviour: server.combat.armor-capped-by-level
#[test]
fn the_level_table_holds_each_levels_armor_and_shield_caps() {
    let levels = yalain_testkit::authored::Portal::open().levels();
    let cap = |level: i32| {
        let l = levels.level(level).expect("the level");
        (l.armor_cap, l.shield_cap)
    };
    assert_eq!(cap(50), (704, 228));
    assert_eq!(cap(51).0, 716);
    assert_eq!(cap(150).0, 1904);
    let shields: Vec<i32> = [20, 25, 30, 35, 40].iter().map(|l| cap(*l).1).collect();
    assert_eq!(shields, [27, 39, 61, 86, 120]);
}

/// Each Hero Chant, a toggled skill, puts on its user beside its aura a change over time that
/// takes focus alone: 1 a second at spellcraft 1, 3 at 10.
/// Behaviour: server.toggles.chants-spend-focus
#[test]
fn each_hero_chant_drains_its_users_focus_over_time() {
    use yalain_world::effect_defs::{vital, Kind};
    let p = Portal::open();
    let t = p.skills();
    for chant in [1604, 1648, 1663, 1670, 1674, 1681, 1692, 1747, 1773, 2169] {
        let d = &t.skills[&chant];
        assert_ne!(d.flags & yalain_world::skills::flag::TOGGLE, 0, "{chant}");
        let u = d.usage.as_ref().expect("its use");
        let fx = p.effects(&u.user_effects);
        let drains: Vec<_> = u
            .user_effects
            .iter()
            .filter_map(|e| match fx.get(*e).map(|d| &d.kind) {
                Some(Kind::VitalOverTime { flags, per_second }) => {
                    Some((*flags, per_second.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(drains.len(), 1, "{chant}");
        let (flags, rate) = &drains[0];
        assert_ne!(flags & vital::FOCUS_OVER_TIME, 0, "{chant}");
        assert_eq!(flags & (vital::HEALTH | vital::VIGOR), 0, "{chant}");
        assert_eq!(
            (rate.at(1.0), rate.at(10.0)),
            (Some(-1.0), Some(-3.0)),
            "{chant}"
        );
    }
}

/// The perks this server reads by their kind read as the install defines them: Death Hardiness
/// (16) at 0.2, 0.4, 0.6; Prospector (29) at 5 and 10 points; each race's Anatomy (32 to 36) at 1.01,
/// 1.02, 1.03; each material's miner (43 to 47) at 1, 2, 3 units.
/// Behaviour: server.perks.read-by-kind
#[test]
fn the_perks_read_by_their_kind_hold_the_installs_values() {
    let t = Portal::open().skills();
    let values = |kind: u32| {
        let mut v: Vec<f64> = t
            .skills
            .values()
            .filter_map(|d| d.perk)
            .filter(|p| p.kind == kind)
            .map(|p| p.value)
            .collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let near = |got: Vec<f64>, want: &[f64]| {
        got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6)
    };
    assert!(near(values(16), &[0.2, 0.4, 0.6]), "{:?}", values(16));
    assert!(near(values(29), &[5.0, 10.0]), "{:?}", values(29));
    for kind in 32..=36 {
        assert!(
            near(values(kind), &[1.01, 1.02, 1.03]),
            "{kind}: {:?}",
            values(kind)
        );
    }
    for kind in 43..=47 {
        assert!(
            near(values(kind), &[1.0, 2.0, 3.0]),
            "{kind}: {:?}",
            values(kind)
        );
    }
}

/// The Gearknight's Accuracy puts on its user the effect that adds to its luck, 100 at the skill's
/// first level to 500 at its fiftieth, for 10 to 30 seconds. Put on a creature as the skill puts it,
/// it raises the chance the creature's attacks land by a thousandth a point of luck: at level 25,
/// 296 luck takes an attack its ratings land 0.216 of the time to 0.512; at level 1, a tenth more.
/// Behaviour: server.combat.luck-adds-to-the-landing-chance
#[test]
fn the_gearknights_accuracy_raises_its_chance_to_land_through_its_luck() {
    use auberean_protocol::{queue, ClientMessage, ServerMessage};
    use yalain_testkit::{Harness, TEST_CREATURE};
    use yalain_world::effects::{self, Cast, On};
    use yalain_world::ratings::{self, Rater};
    use yalain_world::rules::landing_chance;
    use yalain_world::skills::{mask, Rated, RatingPart, SkillDef};
    use yalain_world::state::SkillState;
    const ACCURACY: u32 = 1342;
    const ITS_LUCK: u32 = 0x6F00_0165;
    /// An attack made up for the test, and the skills its parts rate.
    const STRIKE: u32 = 5_000;
    const ATTACK: u32 = 7;
    const DEFENSE: u32 = 8;

    let p = Portal::open();
    let skills = p.skills();
    let used = skills.skills[&ACCURACY].usage.clone().expect("used");
    assert_eq!(used.target_effects, vec![ITS_LUCK]);
    let table = p.effects(&[ITS_LUCK]);
    let luck = table.get(ITS_LUCK).expect("read");
    assert_eq!(luck.changes(1.0), vec![(effects::LUCK, false, 100.0)]);
    assert_eq!(luck.changes(50.0), vec![(effects::LUCK, false, 500.0)]);
    assert_eq!(luck.duration.at(1.0), Some(10.0));
    assert_eq!(luck.duration.at(50.0), Some(30.0));

    let mut h = Harness::new();
    h.add_creatures(1);
    let (b, _) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        queue::WEENIE,
        &ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    let it = h
        .world_messages(b, 0)
        .iter()
        .find_map(|m| match m {
            ServerMessage::CreateObject(o) if o.weenie.entity_did == TEST_CREATURE => Some(o.id),
            _ => None,
        })
        .expect("the camp's creature is made");
    let world = *h.server.players.keys().next().expect("in the world");
    h.server.effect_table = table;
    let part = |of| RatingPart { of, weight: 1.0 };
    h.server.skill_table.skills.insert(
        STRIKE,
        SkillDef {
            id: STRIKE,
            accuracy: vec![part(Rated::Skill(ATTACK))],
            evasion: vec![part(Rated::Skill(DEFENSE))],
            ..SkillDef::default()
        },
    );
    h.server
        .players
        .get_mut(&world)
        .expect("the player")
        .play
        .skills
        .push(SkillState {
            skill: DEFENSE,
            granted: 400,
            mask: mask::TRAINED,
            cost: 0,
            children: 0,
            dependents: 0,
            spent: 0,
        });
    h.server
        .things
        .get_mut(it)
        .and_then(|t| t.creature.as_mut())
        .expect("a creature")
        .stats
        .skills = vec![(ATTACK, 100)];
    let strike =
        |h: &Harness| ratings::of(&h.server, STRIKE, Rater::Thing(it), Rater::Player(world));
    let plain = strike(&h);
    assert!(plain.luck == 0.0, "{plain:?}");
    assert!((landing_chance(plain) - 0.216).abs() < 1e-3);

    for (level, want) in [(25.0, 295.918), (1.0, 100.0)] {
        h.server.creature_effects.on.remove(&it);
        let clock = h.clock();
        assert!(effects::apply_on(
            &mut h.server,
            &mut h.net,
            On::Creature(it),
            ITS_LUCK,
            Cast {
                caster: it,
                spellcraft: level,
                skill: ACCURACY,
                ..Cast::default()
            },
            clock,
        ));
        let r = strike(&h);
        assert!((r.luck - want).abs() < 1e-2, "at {level}: {r:?}");
        let chance = landing_chance(r);
        assert!(
            (chance - (landing_chance(plain) + r.luck * 0.001)).abs() < 1e-12,
            "at {level}: {chance}"
        );
    }
    let r = strike(&h);
    assert!((landing_chance(r) - (landing_chance(plain) + 0.1)).abs() < 1e-9);
}

/// Of the skills the install's creatures hold, those whose names mark no buff but which they put on
/// themselves for a fight, by what their effects raise, are the Chaos Berserkers' and the Sangogs'
/// Fury's Focus, the Chaos Juggernauts' (and a Scriptorium Guardian's) Harden Skin, and a Tesara
/// sister's Bulwark; Fury's Focus and Harden Skin played as 2017's creatures played them on
/// themselves. Dash, which speeds its user's running alone, is none. The Gearknight's Accuracy,
/// which no template holds, would be one: a creature holding it at 25 puts it on itself, its luck
/// up by 296 and its chance to land with it.
/// Behaviour: server.creatures.buffs-itself-by-what-its-effects-raise
#[test]
fn the_installs_creatures_buff_themselves_with_what_raises_their_fight_by_its_effects() {
    use auberean_protocol::{queue, ClientMessage, ServerMessage};
    use yalain_testkit::{Harness, TEST_CREATURE};
    use yalain_world::missiles;
    use yalain_world::ratings::{self, Rater};
    use yalain_world::rules::landing_chance;
    const DASH: u32 = 206;
    const BULWARK: u32 = 989;
    const BERSERKERS_FURYS_FOCUS: u32 = 1241;
    const HARDEN_SKIN: u32 = 1252;
    const SANGOGS_FURYS_FOCUS: u32 = 1270;
    const ACCURACY: u32 = 1342;

    let p = Portal::open();
    let skills = p.skills();
    let states: Vec<u32> = skills
        .skills
        .values()
        .filter_map(|d| d.usage.as_ref())
        .flat_map(|u| u.target_effects.iter().copied())
        .collect();
    let table = p.effects(&states);
    let mut held: std::collections::BTreeMap<u32, Vec<(u32, i64)>> =
        std::collections::BTreeMap::new();
    for (template, props) in p.every_template_props() {
        if let Some(stats) = yalain_content::CreatureStats::from_props(&props) {
            for (skill, rating) in stats.skills {
                held.entry(skill).or_default().push((template, rating));
            }
        }
    }
    let taken: Vec<u32> = held
        .iter()
        .filter(|(skill, holders)| {
            skills.skills.get(skill).is_some_and(|d| {
                !d.helps
                    && **skill >= missiles::FIRST_USED_SKILL
                    && d.usage.as_ref().is_some_and(|u| {
                        holders
                            .iter()
                            .any(|(_, r)| missiles::raises_in_a_fight(u, &table, *r))
                    })
            })
        })
        .map(|(skill, _)| *skill)
        .collect();
    assert_eq!(
        taken,
        vec![
            BULWARK,
            BERSERKERS_FURYS_FOCUS,
            HARDEN_SKIN,
            SANGOGS_FURYS_FOCUS
        ]
    );
    let holders = |skill: u32| -> Vec<u32> { held[&skill].iter().map(|(t, _)| *t).collect() };
    assert_eq!(
        holders(BERSERKERS_FURYS_FOCUS),
        vec![0x4700_277B, 0x4700_277D]
    );
    assert_eq!(
        holders(HARDEN_SKIN),
        vec![0x4700_2778, 0x4700_277A, 0x4700_277F, 0x4700_2781]
    );
    assert_eq!(holders(SANGOGS_FURYS_FOCUS), vec![0x4700_346D, 0x4700_346F]);
    assert_eq!(holders(BULWARK), vec![0x4700_3471]);
    for skill in [BERSERKERS_FURYS_FOCUS, HARDEN_SKIN, SANGOGS_FURYS_FOCUS] {
        let u = skills.skills[&skill].usage.as_ref().expect("used");
        assert_eq!(u.behavior_self[0], 0x4100_009D, "{skill}");
    }
    let dash = skills.skills[&DASH].usage.as_ref().expect("used");
    assert!(!missiles::raises_in_a_fight(dash, &table, 50));
    let accuracy = skills.skills[&ACCURACY].usage.as_ref().expect("used");
    assert!(missiles::raises_in_a_fight(accuracy, &table, 1));
    assert!(!held.contains_key(&ACCURACY), "no template holds it");

    let mut h = Harness::new();
    h.add_creatures(1);
    let (b, _) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        queue::WEENIE,
        &ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    let it = h
        .world_messages(b, 0)
        .iter()
        .find_map(|m| match m {
            ServerMessage::CreateObject(o) if o.weenie.entity_did == TEST_CREATURE => Some(o.id),
            _ => None,
        })
        .expect("the camp's creature is made");
    let world = *h.server.players.keys().next().expect("in the world");
    h.server.skill_table = skills;
    h.server.effect_table = table;
    h.server
        .things
        .get_mut(it)
        .and_then(|t| t.creature.as_mut())
        .expect("a creature")
        .stats
        .skills = vec![(ACCURACY, 25)];
    // A strike the server does not know: rated at nothing on either side, its luck counting.
    let strike = |h: &Harness| {
        landing_chance(ratings::of(
            &h.server,
            5_000,
            Rater::Thing(it),
            Rater::Player(world),
        ))
    };
    assert!((strike(&h) - 0.5).abs() < 1e-12);
    let from = h.bots[b].inbox.len();
    let clock = h.clock();
    assert!(
        (0..2_000).any(|_| missiles::helps(&mut h.server, &mut h.net, it, clock)),
        "it puts it on itself"
    );
    h.run(30);
    assert!(h.world_messages(b, from).iter().any(|m| matches!(m,
        ServerMessage::DoStory(e) if e.action.attacker == it && e.action.skill == ACCURACY
            && e.action.hooks.iter().any(|k| k.target == it))));
    let luck = ratings::luck(&h.server, Rater::Thing(it));
    assert!((luck - 295.918).abs() < 1e-2, "{luck}");
    assert!((strike(&h) - (0.5 + luck * 0.001)).abs() < 1e-12);
}
