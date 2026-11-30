//! Effects, recipes, basic attacks, bodies and treasure as the server reads them from the September
//! 2013 data, and an idle's clip holding a creature's fight.

use yalain_testkit::authored::Portal;
use yalain_world::craft::Action;
use yalain_world::effect_defs::{Kind, Scale};

/// The effects of the heals, a buff, a quest's blessing and the Arwic mines' recipe read as the
/// data defines them: Ease Suffering heals 25 health at a rating of 1 and 250 at 50, Inner Calm
/// 200 vigor; Dash multiplies speed by 1.08 and acceleration by 1.05 for 30 s at 1; Aunmauri's
/// Courage adds 30 to the greatest health for two hours; the mines' bestowal teaches the sword's
/// recipe, and the recipe's effect moves the quest to its fourth phase.
/// Behaviour: server.effects.read-from-their-definitions
#[test]
fn the_effects_read_as_the_data_defines_them() {
    let p = Portal::open();
    let t = p.effects(&[
        0x7000_0772,
        0x7000_077A,
        0x7000_07E4,
        0x6F00_1DF7,
        0x6F00_19EF,
        0x6F00_11AA,
    ]);
    let ease = t.get(0x7000_0772).expect("Ease Suffering's heal");
    let Kind::InstantVital { flags, change } = &ease.kind else {
        panic!("{:?}", ease.kind)
    };
    assert_eq!(
        (flags & 0x3, change.at(1.0), change.at(50.0)),
        (1, Some(25.0), Some(250.0))
    );
    let calm = t.get(0x7000_077A).expect("Inner Calm's heal");
    assert!(
        matches!(&calm.kind, Kind::InstantVital { flags, change } if flags & 0x3 == 2 && change.at(1.0) == Some(200.0))
    );
    let dash = t.get(0x7000_07E4).expect("Dash");
    assert_eq!(dash.duration.at(1.0), Some(30.0));
    assert!(dash.removed_on_death());
    let changes = dash.changes(1.0);
    assert!(changes.contains(&(0x3_0127, true, 1.08)), "{changes:?}");
    assert!(changes.contains(&(0x3_0128, true, 1.05)), "{changes:?}");
    let courage = t.get(0x6F00_1DF7).expect("Courage");
    assert_eq!(courage.duration.at(1.0), Some(7200.0));
    assert_eq!(courage.changes(1.0), [(0x4_0107, false, 30.0)]);
    assert!(!courage.removed_on_death());
    assert_eq!(
        t.get(0x6F00_19EF).map(|d| (d.kind.clone(), d.fx)),
        Some((Kind::GrantRecipe(0x6F00_02A6), 0x4100_0499))
    );
    assert_eq!(
        t.get(0x6F00_11AA).map(|d| d.kind.clone()),
        Some(Kind::Quest {
            quest: 0x4000_00C1,
            update: 0x2000_0004
        })
    );
}

/// The mark the turrets' guards put on reads as the data defines it: a record of four hours, gone at
/// logout and at a teleport; Aunmauri's Courage ends at neither.
/// Behaviour: server.effects.ends-at-teleport
#[test]
fn the_mark_lasts_four_hours_and_ends_at_logout_and_at_a_teleport() {
    let p = Portal::open();
    let t = p.effects(&[0x6F00_1F31, 0x6F00_1DF7]);
    let mark = t.get(0x6F00_1F31).expect("the mark");
    assert!(mark.lasts());
    assert_eq!(mark.duration.at(1.0), Some(14_400.0));
    assert!(mark.ends_at_logout && mark.ends_at_teleport);
    let courage = t.get(0x6F00_1DF7).expect("Courage");
    assert!(!courage.ends_at_logout && !courage.ends_at_teleport);
}

/// The Arwic mines' sword recipe reads as the data defines it: twenty iron in its one slot, two
/// cycles of its animation, one outcome making the sword, moving the quest on, using up the iron
/// and showing its text; the starting knife's recipe takes nothing, waits three hours and shows no
/// color, where the Dueling Sword's shows its maker's margin; and the craft skills read with their
/// caps.
/// Behaviour: server.craft.recipes-read-from-their-definitions
#[test]
fn the_recipes_read_as_the_data_defines_them() {
    let p = Portal::open();
    let c = p.crafting(
        &[0x6F00_06A0, 0x6F00_06A7],
        &[0x6F00_02A6, 0x6F00_1071, 0x6F00_0F71],
    );
    assert_eq!(
        c.skills.iter().map(|k| (k.did, k.cap)).collect::<Vec<_>>(),
        [(0x6F00_06A0, 1), (0x6F00_06A7, 500)]
    );
    let mines = &c.recipes[&0x6F00_02A6];
    assert_eq!(
        (mines.skill, mines.animation, mines.cycles),
        (0x6F00_06A0, 0x4100_00A4, 2)
    );
    assert_eq!(mines.ingredients.len(), 1);
    assert_eq!(
        (
            mines.ingredients[0].ordinal,
            mines.ingredients[0].quantity,
            mines.ingredients[0].items.clone()
        ),
        (1, 20, vec![0x4700_06C1])
    );
    assert!(!mines.checked(), "one check: it always succeeds");
    let o = mines.outcome(2.0, 500.0).expect("an outcome");
    assert!(o.actions.iter().any(|a| matches!(
        a,
        Action::Produce {
            template: 0x4700_0B21,
            quantity: 1,
            ..
        }
    )));
    assert!(o.actions.contains(&Action::Destroy {
        ordinal: 1,
        quantity: 20,
        by_spinner: None,
        spinners: None,
    }));
    assert!(o.actions.iter().any(|a| matches!(
        a,
        Action::Effect {
            state: 0x6F00_11AA,
            ..
        }
    )));
    assert!(o.actions.iter().any(|a| matches!(
        a,
        Action::Text {
            text: (0xE7E3_18D9, _),
            ..
        }
    )));
    let knife = &c.recipes[&0x6F00_1071];
    assert!(knife.ingredients.is_empty());
    assert_eq!(knife.recovery, 10_800.0);
    assert!(!knife.colored);
    assert!(c.recipes[&0x6F00_0F71].colored, "the Dueling Sword's");
}

/// A human's basic attacks read as the data defines them: the bow's thrown ones from 1 to 80 m
/// and struck ones within 1, the stave's within 10 and from 9 to 20, each one of the basic
/// attacks a run draws from.
/// Behaviour: server.weapons.basic-attacks-read-from-their-definitions
#[test]
fn the_basic_attacks_read_as_the_data_defines_them() {
    let t = Portal::open().skills();
    for (skill, min, max, right) in [
        (199, 1.0, 80.0, 0x4),
        (194, -1.0, 1.0, 0x4),
        (62, -1.0, 10.0, 0x4_0000),
        (65, 9.0, 20.0, 0x4_0000),
        (122, -1.0, 1.0, 0x8_0062),
    ] {
        let d = &t.skills[&skill];
        assert!(d.auto_attack, "{skill} is a basic attack");
        let u = d.usage.as_ref().expect("used");
        assert_eq!(
            (u.min_range, u.max_range, u.implements_right),
            (min, max, right),
            "{skill}"
        );
    }
    assert!(!t.skills[&207].auto_attack, "Deadeye is a special");
}

/// The skills that strike twice read as the data defines them: each of the 19 has two hooks that
/// strike, each naming its hand; handblades and a pair of one-handed weapons strike with each hand
/// and a polearm twice with the right; 817 and 1403 start with the left.
/// Behaviour: server.weapons.two-blows-read
#[test]
fn the_skills_that_strike_twice_read_with_each_blows_hand() {
    use yalain_world::skill_use::{hook_flag::LEFT_HAND, strikes};
    let t = Portal::open().skills();
    let hands = |skill: u32| -> Vec<bool> {
        let u = t.skills[&skill].usage.as_ref().expect("used");
        strikes(u)
            .into_iter()
            .map(|i| u.hooks[i].flags & LEFT_HAND != 0)
            .collect()
    };
    for skill in [313, 314, 315, 316, 317, 816, 818, 984, 985, 986, 1402, 1404] {
        assert_eq!(hands(skill), [false, true], "{skill}");
    }
    for skill in [817, 1403] {
        assert_eq!(hands(skill), [true, false], "{skill}");
    }
    for skill in 335..=339 {
        assert_eq!(hands(skill), [false, false], "{skill}");
    }
    assert_eq!(hands(122), [false], "one blow");
    assert_eq!(hands(62), [false], "the hook that only plays is no blow");
}

/// What a weapon is wielded as is what its class says: the library holds every class the server
/// knows implements by, and the install's weapons are known by theirs.
/// Behaviour: server.weapons.implement-by-class-read
#[test]
fn a_weapons_implement_is_what_its_class_says() {
    let p = Portal::open();
    let lib = p.library();
    for (name, _) in yalain_world::skill_use::IMPLEMENT_CLASSES {
        assert!(lib.package_id(name).is_some(), "the library has {name}");
    }
    let of = |class: &str, base: &str| {
        lib.derives_from(
            lib.package_id(class).expect("the class"),
            lib.package_id(base).expect("its base"),
        )
    };
    assert!(of("HandbladeRavager", "HandbladeTemplate"));
    assert!(of("PolearmLugianHammerbladeGoldenAge", "PolearmTemplate"));
}

/// The starting weapons read all the server needs of them from the install: each its implement
/// (by its class, and as its qualities name it), its vigor 4, how it is held, and what examining
/// it shows (the human bow's, staff's and sword's names, descriptions and numbers).
/// Behaviour: server.weapons.implement-by-class-read
#[test]
fn the_starting_weapons_read_their_implements_vigor_holds_and_facts() {
    use yalain_world::equip::{hold_of, Hold, SWORD};
    use yalain_world::skill_use::{implement as im, implements_of_catalog};
    let p = Portal::open();
    let lib = p.library();
    let starting = [
        (0x4700_051B, im::BOW),
        (0x4700_051C, im::SWORD),
        (0x4700_051D, im::STAVE),
        (0x4700_0515, im::SWORD),
        (0x4700_0516, im::HAMMER),
        (0x4700_0517, im::STAVE),
        (0x4700_0521, im::DRUM),
        (0x4700_0522, im::SPEAR),
        (0x4700_0523, im::SWORD),
    ];
    let mut catalog = yalain_content::Catalog::default();
    for (t, _) in starting {
        catalog.insert(p.template(t));
    }
    let by_class = implements_of_catalog(&catalog, |package, class| {
        lib.package_id(class)
            .is_some_and(|base| lib.derives_from(package, base))
    });
    for (t, implement) in starting {
        let props = &catalog.get(t).expect("in the catalog").props;
        assert_eq!(by_class.get(&t).copied(), Some(implement), "{t:#x}");
        assert_eq!(props.word("Item_ImplementType"), Some(implement), "{t:#x}");
        assert_eq!(props.int("Weapon_VigorCost"), Some(4), "{t:#x}");
    }
    let held_in_both = |primary, secondary| Hold {
        primary,
        secondary,
        valid: 64,
        taken: 192,
        precluded: 128,
        ..SWORD
    };
    assert_eq!(
        hold_of(&catalog, 0x4700_051B),
        held_in_both(2, 1),
        "the bow"
    );
    assert_eq!(
        hold_of(&catalog, 0x4700_051D),
        held_in_both(1, 2),
        "the staff"
    );
    for sword in [0x4700_051C, 0x4700_0515, 0x4700_0523] {
        assert_eq!(hold_of(&catalog, sword), SWORD, "{sword:#x}");
    }
    let shown = |t: u32| {
        let mut v = yalain_world::profile::ItemView::of(
            &catalog.get(t).expect("in the catalog").props,
            1,
            None,
            false,
        );
        assert_eq!(
            v.min_level, 1,
            "{t:#x}: a least level the profile doesn't show"
        );
        v.min_level = 0;
        v
    };
    for (t, table, races) in [
        (0x4700_051B, 0x2500_0184, 1),
        (0x4700_051D, 0x2500_0C88, 3),
        (0x4700_051C, 0x2500_1A66, 0),
    ] {
        let v = shown(t);
        assert_eq!(
            (v.value, v.weapon, v.races),
            (1, Some((9, 0.24, 70, 4)), races),
            "{t:#x}"
        );
        assert_eq!(
            catalog.get(t).expect("in the catalog").props.get("Name"),
            Some(&yalain_content::Prop::Str(
                yalain_world::profile::item_line::NAME,
                table
            )),
            "{t:#x}"
        );
        let props = &catalog.get(t).expect("in the catalog").props;
        assert_eq!(
            props.get("Description"),
            Some(&yalain_content::Prop::Str(
                yalain_world::profile::item_line::DESCRIPTION,
                table
            )),
            "{t:#x}"
        );
    }
}

/// The test world's starting weapons are the install's, as the server reads them: each the same
/// properties, script package, look and implement.
/// Behaviour: server.weapons.implement-by-class-read
#[test]
fn the_test_worlds_starting_weapons_are_the_installs() {
    let p = Portal::open();
    for w in yalain_testkit::STARTING_WEAPONS {
        let (t, implement) = (w.template, w.implement);
        let read = p.template(t);
        let ours = yalain_testkit::starting_weapon(t);
        assert_eq!(ours.props, read.props, "{t:#x}");
        assert_eq!(
            (ours.description.package, ours.description.look),
            (read.description.package, read.description.look),
            "{t:#x}"
        );
        assert_eq!(
            Some(implement),
            read.props.word("Item_ImplementType"),
            "{t:#x}"
        );
    }
}

/// The hall's practice dummy has the body its look's setup gives (radius 0.71, height 2.0).
/// Behaviour: server.specials.range-between-bodies
#[test]
fn a_creatures_body_is_its_looks_setups() {
    let body = Portal::open().body(0x4700_23B5).expect("a body");
    assert!(
        (body[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3 && (body[1] - 1.995).abs() < 1e-3,
        "{body:?}"
    );
}

/// A taunt reads its share of a creature's whole health along the range its data gives, from its
/// lowest spellcraft to its highest: Growl 5% at 1 to 10% at 50, Soft Underbelly 5% to 20%, Ruse
/// 1% to 5%, Taunt Force's Challenge 1% at 1 to 5% at 10, the Juggernaut's Challenge 15% to 20%,
/// Cragstone's Rebuke 25% at 1 to all of it at 150; a detaunt the same below nothing, Blinding
/// Arrow's 10% to 15% and the Juggernaut's Challenge's own 5% to 10%.
/// Behaviour: server.creatures.a-taunts-share-follows-its-rating
#[test]
fn a_taunt_reads_its_share_of_a_creatures_health_from_its_lowest_spellcraft_to_its_highest() {
    let p = Portal::open();
    let wanted = [
        (0x7000_090D, [(1.0, 0.05), (50.0, 0.10)]),
        (0x7000_1FE3, [(1.0, 0.05), (50.0, 0.20)]),
        (0x7000_07C9, [(1.0, 0.01), (50.0, 0.05)]),
        (0x7000_1EDB, [(1.0, 0.01), (10.0, 0.05)]),
        (0x7000_0872, [(1.0, 0.15), (50.0, 0.20)]),
        (0x7000_1F3E, [(1.0, 0.25), (150.0, 1.0)]),
        (0x7000_1F55, [(1.0, -0.10), (50.0, -0.15)]),
        (0x7000_1F7A, [(1.0, -0.05), (50.0, -0.10)]),
    ];
    let t = p.effects(&wanted.map(|w| w.0));
    for (state, line) in wanted {
        match t.get(state).map(|d| &d.kind) {
            Some(Kind::Taunt(Scale(read))) => {
                assert_eq!(read.len(), 2, "{state:08X}: {read:?}");
                for ((x, y), (wx, wy)) in read.iter().zip(line) {
                    assert!(
                        (x - wx).abs() < 1e-6 && (y - wy).abs() < 1e-6,
                        "{state:08X}: {read:?}"
                    );
                }
            }
            other => panic!("{state:08X}: {other:?}"),
        }
    }
}

/// A recipe's attune outcome reads with the ordinal it names and its spinners: Armor Dyeing attunes
/// what it dyes at any spinner of its own, the Atlan Bow its product at 45 to 85.
/// Behaviour: server.craft.made-item-attuned
#[test]
fn a_recipes_attune_outcome_reads_with_its_ordinal_and_spinners() {
    let p = Portal::open();
    let c = p.crafting(&[], &[0x6F00_56B2, 0x6F00_1CB2]);
    let attunes = |recipe: u32| -> Vec<(u32, (u32, u32))> {
        c.recipes[&recipe]
            .checks
            .iter()
            .flat_map(|k| k.outcomes.iter())
            .flat_map(|o| o.actions.iter())
            .filter_map(|a| match a {
                Action::Attune { ordinal, spinners } => Some((*ordinal, *spinners)),
                _ => None,
            })
            .collect()
    };
    let dyeing = attunes(0x6F00_56B2);
    assert!(!dyeing.is_empty() && dyeing.iter().all(|a| *a == (1, (1, 150))));
    let bow = attunes(0x6F00_1CB2);
    assert!(bow.contains(&(10_001, (45, 85))), "{bow:?}");
}

/// The Small Sword reads as the data defines it: a spinner from 1 to 100, needing the crafting
/// workshop's effect; at item level 1 only its iron is asked for, 26 of it, used up by its action's
/// table; coal comes in at 20 and steel at 35, in their tables' amounts.
/// Behaviour: server.craft.spinner-recipes-read
#[test]
fn a_spinner_recipe_reads_with_its_ranges_tables_and_needed_effect() {
    let p = Portal::open();
    let c = p.crafting(&[0x6F00_0697], &[0x6F00_0F6F]);
    let r = &c.recipes[&0x6F00_0F6F];
    assert_eq!(r.spinner, Some((1, 100)));
    assert_eq!(r.required_effect, Some(0x6F00_0EB2));
    let at = |spinner: u32| -> Vec<(u32, u32)> {
        r.ingredients_at(spinner)
            .map(|i| (i.ordinal, c.required(i, spinner)))
            .collect()
    };
    assert_eq!(at(1), [(2, 26)]);
    assert_eq!(at(9), [(2, 100)]);
    assert_eq!(at(10), [(2, 112), (4, c.required(&r.ingredients[3], 10))]);
    assert_eq!(
        at(20).iter().map(|x| x.0).collect::<Vec<_>>(),
        [1, 2, 4],
        "coal from 20"
    );
    assert_eq!(at(20)[0], (1, 240));
    assert_eq!(at(35).len(), 4, "steel from 35");
    assert_eq!(at(45).len(), 5, "flawless pyreal from 45");
    let failed = r.outcome(1.0, 500.0).expect("a failure");
    let used: Vec<(u32, u32)> = failed
        .actions
        .iter()
        .filter_map(|a| c.destroyed(a, 1))
        .collect();
    assert_eq!(used, [(2, 26)], "only what level 1 asks for");
    let used_at_20: Vec<(u32, u32)> = failed
        .actions
        .iter()
        .filter_map(|a| c.destroyed(a, 20))
        .collect();
    assert_eq!(
        used_at_20,
        at(20),
        "a failure uses up what the spinner asked for"
    );
    // Each check by the value it covers up to: failed, flawed, made, superior.
    let makes = |o: &yalain_world::craft::Outcome| {
        o.actions
            .iter()
            .any(|a| matches!(a, Action::Produce { .. }))
    };
    let share = |value: f32| {
        let o = r.outcome(value, 500.0).expect("an outcome");
        (makes(o), o.xp_mod)
    };
    assert_eq!(share(1.0), (false, 0.0), "failed");
    assert_eq!(share(1.005), (true, 0.5), "flawed");
    assert_eq!(share(1.5), (true, 1.0), "made");
    assert_eq!(share(2.0), (true, 2.0), "superior");
}

/// Craft skills read with their tables, and a spinner recipe with its experience and difficulty
/// tables: tools' second level takes 40, a fifth of an award goes to the pool; butchery pays 2 a
/// use at level 7, 120 a day before uses pay less, a hundredth to the pool; the Tumerok armor
/// practice recipe pays 8 at spinner 3, 17 at 8, 67 at 16.
/// Behaviour: server.craft.experience-tables-read
#[test]
fn craft_skills_and_spinner_recipes_read_with_their_experience_tables() {
    use yalain_world::state::CraftSkillState;
    let p = Portal::open();
    let c = p.crafting(&[0x6F00_06A7, 0x6F00_068F], &[0x6F00_56AC]);
    let tools = &c.skills[0];
    assert_eq!(tools.step(1), Some(40));
    assert!((tools.pool_share - 0.2).abs() < 1e-6);
    assert!(
        tools.usage_xp.is_none(),
        "a recipe skill pays by its recipes"
    );
    assert_eq!(
        butchery_name(&c),
        (0x020C_2386, 0x2500_13CA),
        "its name, for the rating text"
    );
    let butchery = &c.skills[1];
    assert_eq!(butchery.cap, 150);
    assert_eq!(butchery.daily.at(7), 120);
    assert!((butchery.pool_share - 0.01).abs() < 1e-6);
    let at_7 = CraftSkillState {
        skill: 0x6F00_068F,
        level: 7,
        today: 0,
        available: 0,
    };
    assert_eq!(yalain_world::craft::usage_xp(butchery, &at_7), 2);
    let practice = &c.recipes[&0x6F00_56AC];
    assert_eq!(
        [3, 8, 16].map(|s| practice.base_xp(s)),
        [8, 17, 67],
        "the recipe's table at the spinner"
    );
    assert!(practice.difficulty_map.is_some());
}

fn butchery_name(c: &yalain_world::craft::Crafting) -> (u32, u32) {
    c.skills
        .iter()
        .find(|k| k.did == 0x6F00_068F)
        .map_or((0, 0), |k| k.name)
}

/// The effects of skills used on creatures read as the data defines them, and as the tests' copies
/// have them: Vacuum's debuff, Paralyze's hold, Charged Air's damage over time, Sinew Snap's link,
/// Lilitha's Vengeance's combination (which finds the link's type and adds a strike), and Espirit's
/// aura (its pulsed effect, the players it reaches and its range).
/// Behaviour: server.effects.creature-effects-read-from-their-definitions
#[test]
fn the_effects_on_creatures_combinations_and_auras_read_as_the_data_defines_them() {
    let p = Portal::open();
    let wanted: Vec<u32> = yalain_testkit::creature_effects()
        .iter()
        .map(|d| d.state)
        .collect();
    let t = p.effects(&wanted);
    for d in yalain_testkit::creature_effects() {
        let read = t
            .get(d.state)
            .unwrap_or_else(|| panic!("{:08X} reads", d.state));
        if let Kind::Chained(_) = d.kind {
            assert_eq!(read.changes(1.0), d.changes(1.0), "{:08X}", d.state);
            assert_eq!(read.changes(50.0), d.changes(50.0), "{:08X}", d.state);
        } else {
            assert_eq!(read.kind, d.kind, "{:08X}", d.state);
        }
        assert_eq!(
            (
                read.duration.at(1.0),
                read.duration.at(50.0),
                read.fx,
                read.enum_value,
                read.eq_class
            ),
            (
                d.duration.at(1.0),
                d.duration.at(50.0),
                d.fx,
                d.enum_value,
                d.eq_class
            ),
            "{:08X}",
            d.state
        );
    }
    let Kind::Aura(aura) = &t.get(yalain_testkit::ESPIRIT_AURA).expect("the aura").kind else {
        panic!("an aura")
    };
    assert_eq!(aura.range, 300.0);
}

/// The skills used on creatures read with their hooks as the data defines them: an area hook's
/// radius and flags (Vacuum's and Charged Air's ten meters around the target, the Eye of the
/// Storm's around its user), the missiles of Sinew Snap and Lilitha's Vengeance, and Espirit's aura
/// as its user effect.
/// Behaviour: server.skills.area-hooks-read-from-their-definitions
#[test]
fn the_skills_used_on_creatures_read_with_their_areas_as_the_data_defines_them() {
    let t = Portal::open().skills();
    for (id, _, want) in yalain_testkit::effect_skills() {
        let got = t.skills[&id].usage.clone().expect("used");
        assert_eq!(got.hooks.len(), want.hooks.len(), "{id}");
        for (g, w) in got.hooks.iter().zip(&want.hooks) {
            assert_eq!(
                (g.flags, g.radius, g.missile, g.anim_hook),
                (w.flags, w.radius, w.missile, w.anim_hook),
                "{id}"
            );
        }
        assert_eq!(
            (got.ui_flags, got.max_range),
            (want.ui_flags, want.max_range),
            "{id}"
        );
        assert!(
            want.target_effects
                .iter()
                .all(|e| got.target_effects.contains(e)),
            "{id}"
        );
        assert_eq!(got.user_effects, want.user_effects, "{id}");
    }
}

/// The summoning skills' pets read from their data: Nature's Aid leaves its user its pet effect,
/// a Lasher's class 16 with no lifetime, and the pet shows the skill's icon; every kind of pet the
/// server summons is a skill's pet effect, the Volcanic Rift's lasting 60 s.
/// Behaviour: server.pets.read-from-the-skills
#[test]
fn the_summoning_skills_pets_read_as_the_data_defines_them() {
    let p = Portal::open();
    let skills = p.skills();
    let aid = &skills.skills[&227];
    assert_eq!(aid.icon, 0x4100_47E6);
    let u = aid.usage.clone().expect("Nature's Aid is used");
    assert_eq!(u.user_effects, vec![0x7000_0805]);
    let mut states: Vec<u32> = yalain_testkit::test_pet_kinds()
        .iter()
        .map(|k| k.effect)
        .collect();
    states.push(0x7000_0830);
    let t = p.effects(&states);
    let lasher = t.get(0x7000_0805).expect("the Lasher's");
    let Kind::Pet { class, lifetime } = &lasher.kind else {
        panic!("not a pet: {lasher:?}")
    };
    assert_eq!((*class, lifetime.is_empty()), (16, true));
    // A mercenary's kind is known by its contract: no effect of the data summons it.
    for k in yalain_testkit::test_pet_kinds()
        .into_iter()
        .filter(|k| k.hire.is_none())
    {
        assert!(
            matches!(t.get(k.effect).map(|d| &d.kind), Some(Kind::Pet { .. })),
            "{:08X}",
            k.effect
        );
    }
    let Kind::Pet { lifetime, .. } = &t.get(0x7000_0830).expect("the rift's").kind else {
        panic!("not a pet")
    };
    assert_eq!(lifetime.at(1.0), Some(60.0));
}

/// The effects items' uses put on, read from the names their templates give, each the saved state
/// of the name's effect enumeration value: Bloodstone Ooze's two at spellcraft 50 and 100; Pure
/// Ebon Mana's infusion and its quest's bestowal; a Crystalline Tyrant Egg's mount and its focus
/// cost (five off the focus at once); Rabbit's Foot's luck; and the mount read as a speed of 1.9
/// with no duration.
/// Behaviour: server.items.usage-effects-read-from-their-names
#[test]
fn the_effects_of_items_uses_read_from_their_names() {
    use yalain_world::effect_defs::vital;
    use yalain_world::item_use::UsageEffect;
    let p = Portal::open();
    let uses = p.item_uses(&[0x4700_11B1, 0x4700_150B, 0x4700_14CC, 0x4700_190C]);
    let of = |t: u32| -> Vec<(u32, f32)> {
        uses.get(&t)
            .map(|l| {
                l.iter()
                    .map(|e: &UsageEffect| (e.state, e.spellcraft))
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(
        of(0x4700_11B1),
        vec![(0x6F00_2659, 50.0), (0x6F00_2665, 100.0)]
    );
    assert_eq!(
        of(0x4700_150B),
        vec![(0x6F00_1C71, 100.0), (0x6F00_3E46, 1.0)]
    );
    assert_eq!(
        of(0x4700_14CC),
        vec![(0x6F00_1C4C, 1.0), (0x6F00_1C4D, 1.0)]
    );
    assert_eq!(of(0x4700_190C), vec![(0x6F00_1F1F, 1.0)]);
    let t = p.effects(&[0x6F00_1C4D]);
    let Kind::InstantVital { flags, change } = &t.get(0x6F00_1C4D).expect("the focus cost").kind
    else {
        panic!("not a change to vitals")
    };
    assert!(flags & vital::FOCUS != 0 && flags & (vital::HEALTH | vital::VIGOR) == 0);
    assert_eq!(change.at(1.0), Some(-5.0));
    let t = p.effects(&[0x6F00_1C4C]);
    let mount = t.get(0x6F00_1C4C).expect("the mount");
    assert!(mount.duration.is_empty());
    let speed = mount
        .changes(1.0)
        .into_iter()
        .find(|c| c.0 == yalain_world::effects::speed::VELOCITY);
    assert!(
        matches!(speed, Some((_, true, m)) if (m - 1.9).abs() < 1e-4),
        "{speed:?}"
    );
}

/// The Magroot is a hero's, used up as it is eaten, and its use puts on its focus boost: an instant
/// change of 35 to its eater's focus alone.
/// Behaviour: server.focus.a-magroot-gives-35
#[test]
fn a_magroot_is_a_heros_and_eating_it_gives_35_focus() {
    use yalain_world::effect_defs::vital;
    use yalain_world::item_use::UsageEffect;
    const MAGROOT: u32 = 0x4700_1C84;
    const BOOST: u32 = 0x6F00_2568;
    let p = Portal::open();
    let t = p.template(MAGROOT);
    assert!(t.props.flag("Usage_HeroOnly"), "a hero's");
    assert!(t.props.flag("Item_IsDestroyOnUse"), "used up");
    let uses = p.item_uses(&[MAGROOT]);
    let effects: Vec<(u32, f32)> = uses
        .get(&MAGROOT)
        .map(|l| {
            l.iter()
                .map(|e: &UsageEffect| (e.state, e.spellcraft))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(effects, vec![(BOOST, 1.0)]);
    let defs = p.effects(&[BOOST]);
    let Kind::InstantVital { flags, change } = &defs.get(BOOST).expect("the boost").kind else {
        panic!("not a change to vitals")
    };
    assert!(flags & vital::FOCUS != 0 && flags & (vital::HEALTH | vital::VIGOR) == 0);
    assert_eq!(change.at(1.0), Some(35.0));
}

/// A chain of other effects reads as the data defines it: the chain of the Atlan weapon recipes holds
/// sixteen grants, in its order, each read with it as the recipe it teaches.
/// Behaviour: server.effects.a-chain-reads-as-its-data-says
#[test]
fn a_chain_of_effects_reads_its_effects_in_order_and_they_read_with_it() {
    let p = Portal::open();
    let t = p.effects(&[0x6F00_1CAC]);
    let Kind::Instants(list) = &t.get(0x6F00_1CAC).expect("the chain").kind else {
        panic!("a chain of other effects")
    };
    let grants: Vec<u32> = (0..16).map(|i| 0x6F00_1CAD + 2 * i).collect();
    assert_eq!(*list, grants);
    let recipes: Vec<u32> = grants
        .iter()
        .map(|g| match t.get(*g).map(|d| &d.kind) {
            Some(Kind::GrantRecipe(r)) => *r,
            other => panic!("{g:08X}: {other:?}"),
        })
        .collect();
    assert_eq!(recipes[0], 0x6F00_1CAE, "the first weapon's recipe");
    assert_eq!(recipes.len(), 16);
}

/// The chains a start keeps, read from the data: the Atlan weapon recipe's outcome puts on the chain
/// that takes the weapons' recipes away and the one teaching the imbues, and both stay chains; the
/// finishing chain a skill's combination adds (Unravel Magic's) reads as nothing.
/// Behaviour: server.effects.a-chain-reads-as-its-data-says
#[test]
fn a_recipes_outcome_chains_are_kept_and_a_combinations_finisher_is_not() {
    use yalain_world::effect_defs::chain_roots;
    let p = Portal::open();
    let craft = p.crafting(&[], &[0x6F00_1CAE]);
    let crafted = craft.outcome_effects();
    for chain in [0x6F00_1CCE, 0x6F00_1CDF] {
        assert!(
            crafted.contains(&chain),
            "{chain:08X} among the outcome's effects"
        );
    }
    let mut t = p.effects(&[0x6F00_1CCE, 0x6F00_1CDF, 0x6F00_10D8]);
    t.keep_chains_of(chain_roots(
        &yalain_world::item_use::ItemUses::new(),
        &yalain_content::item_rows::ItemRows::default(),
        &yalain_content::quests::QuestTable::default(),
        &craft,
    ));
    for chain in [0x6F00_1CCE, 0x6F00_1CDF] {
        assert!(
            matches!(t.get(chain).map(|d| &d.kind), Some(Kind::Instants(_))),
            "{chain:08X} kept"
        );
    }
    assert!(matches!(
        t.get(0x6F00_10D8).map(|d| &d.kind),
        Some(Kind::Other)
    ));
}

/// The effects that give a player its regeneration rates read as the data defines them: Robustify
/// at a rating of 50 adds 0.08 to the combat health rate and doubles the peace health rate; a
/// crafted item's bonus adds 0.08 to the combat health rate; a life-regeneration jewel adds 0.07 to it and
/// takes 0.03 from the combat vigor rate.
/// Behaviour: server.regen.rate-effects-read-from-their-definitions
#[test]
fn the_effects_that_give_regeneration_rates_read_as_the_data_defines_them() {
    let p = Portal::open();
    let t = p.effects(&[0x6F00_10F0, 0x6F00_1730, 0x6F00_0550]);
    let near = |got: &[(u32, bool, f32)], want: (u32, bool, f32)| {
        got.iter()
            .any(|g| g.0 == want.0 && g.1 == want.1 && (g.2 - want.2).abs() < 1e-4)
    };
    let robustify = t.get(0x6F00_10F0).expect("Robustify").changes(50.0);
    assert!(near(&robustify, (0x3_010B, false, 0.08)), "{robustify:?}");
    assert!(near(&robustify, (0x3_0106, true, 2.0)), "{robustify:?}");
    let crafted = t.get(0x6F00_1730).expect("the crafted bonus").changes(1.0);
    assert!(near(&crafted, (0x3_010B, false, 0.08)), "{crafted:?}");
    let ring = t.get(0x6F00_0550).expect("the jewel").changes(1.0);
    assert!(near(&ring, (0x3_010B, false, 0.07)), "{ring:?}");
    assert!(near(&ring, (0x3_010C, false, -0.03)), "{ring:?}");
}

/// The effects items put on whoever wears or wields them, read from the names their templates
/// give, each the saved state of the name's effect enumeration value at the template's spellcraft
/// (else 1): the Soulbound Staff of Linvak's, an Artefon breastplate's at 50, the Shiny Temple
/// Amulet's two; the clarinet's appearance is one its wearer is never shown. The records' categories
/// follow the effects' flags: the staff's ordinary, the breastplates' watching effects put on (9) or
/// watching vitals change and effects change them (19).
/// Behaviour: server.equip.worn-effects-read-from-their-names
#[test]
fn the_effects_items_put_on_their_wearers_read_from_their_names() {
    use yalain_world::item_use::UsageEffect;
    let p = Portal::open();
    let worn = p.worn_effects(&[0x4700_0724, 0x4700_0B17, 0x4700_060F, 0x4700_1148]);
    let of = |t: u32| -> Vec<(u32, f32)> {
        worn.get(&t)
            .map(|l| {
                l.iter()
                    .map(|e: &UsageEffect| (e.state, e.spellcraft))
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(of(0x4700_0724), vec![(0x6F00_1F3D, 1.0)]);
    assert_eq!(of(0x4700_0B17), vec![(0x6F00_1962, 50.0)]);
    assert_eq!(
        of(0x4700_060F),
        vec![(0x6F00_1C46, 1.0), (0x6F00_1C47, 1.0)]
    );
    assert_eq!(of(0x4700_1148), vec![(0x6F00_186C, 1.0)]);
    let t = p.effects(&[
        0x6F00_1F3D,
        0x6F00_1962,
        0x6F00_186C,
        0x6F00_1964,
        0x6F00_1961,
    ]);
    let d = |s: u32| t.get(s).expect("read");
    assert!(d(0x6F00_1F3D).client_visible() && !d(0x6F00_1F3D).removed_on_death());
    assert!(d(0x6F00_1962).client_visible() && d(0x6F00_1962).removed_on_death());
    assert!(!d(0x6F00_186C).client_visible(), "the clarinet's unseen");
    assert_eq!(
        [0x6F00_1F3D, 0x6F00_1961, 0x6F00_1964].map(|s| d(s).categories()),
        [1, 9, 19]
    );
}

/// The items naming a concealing effect whose class is read from its words name those states: the
/// fanatics' disguise, the badges of the two sides; the amulet of safe passage's name resolves to
/// nothing, so it puts nothing on.
/// Behaviour: server.creatures.an-effects-words-name-its-class
#[test]
fn the_items_of_the_effects_named_for_a_class_name_their_states() {
    let p = Portal::open();
    let states = |l: Option<&Vec<yalain_world::item_use::UsageEffect>>| -> Vec<u32> {
        l.map(|l| l.iter().map(|e| e.state).collect())
            .unwrap_or_default()
    };
    let used = p.item_uses(&[0x4700_1281, 0x4700_1518, 0x4700_1516]);
    assert_eq!(states(used.get(&0x4700_1281)), [0x6F00_19F1]);
    assert_eq!(states(used.get(&0x4700_1518)), [0x6F00_1C77]);
    assert_eq!(states(used.get(&0x4700_1516)), [0x6F00_1C78]);
    let worn = p.worn_effects(&[0x4700_1668]);
    assert!(states(worn.get(&0x4700_1668)).is_empty());
}

/// A stun skill's target effects name the short immunity; it reads as hidden and leaving the long
/// one, whose data gives its minute, which keeps off stuns and the immunity's own class; the slowing
/// and holding kinds read the same with their classes, in both of the install's sets of states.
/// Behaviour: server.effects.crowd-control-immunity-read
#[test]
fn the_crowd_control_immunities_read_as_the_data_defines_them() {
    let p = Portal::open();
    let paralyze = p.skills().skills.get(&yalain_testkit::PARALYZE).cloned();
    let usage = paralyze.and_then(|d| d.usage).expect("Paralyze's use");
    assert!(usage.target_effects.contains(&0x7000_0720), "{usage:?}");
    let t = p.effects(&[
        0x7000_0720,
        0x7000_071C,
        0x7000_071E,
        0x6F00_210D,
        0x7000_1EDF,
    ]);
    let read = |short: u32, long: u32, classes: &[u32], seconds: f32| {
        let s = t.get(short).expect("the short one");
        assert_eq!(s.kind, Kind::Immunity { then: long });
        assert_eq!(s.duration.at(1.0), Some(5.0));
        assert!(!s.client_visible(), "{short:08X} is hidden");
        let l = t.get(long).expect("the long one comes with it");
        assert_eq!(l.duration.at(1.0), Some(seconds));
        assert!(l.client_visible(), "{long:08X} shows");
        match &l.kind {
            Kind::Ward {
                classes: c, chance, ..
            } => {
                assert_eq!(c.as_slice(), classes);
                assert_eq!(chance.at(50.0), Some(1.0));
            }
            k => panic!("{long:08X}: {k:?}"),
        }
    };
    read(0x7000_0720, 0x7000_0721, &[55, 100], 60.0);
    read(0x7000_071C, 0x7000_071D, &[77, 101], 60.0);
    read(0x7000_071E, 0x7000_071F, &[52, 5015, 51, 5017, 97], 60.0);
    read(0x6F00_210D, 0x6F00_210E, &[55, 100], 60.0);
    read(0x7000_1EDF, 0x7000_1EE0, &[1124], 120.0);
}

/// The effects the install's skills put on, take and need, as a server's start reads them.
fn skills_effect_states(p: &Portal) -> Vec<u32> {
    p.skills()
        .skills
        .values()
        .filter_map(|d| d.usage.as_ref())
        .flat_map(|u| {
            u.target_effects
                .iter()
                .chain(&u.user_effects)
                .chain(&u.required_effects)
                .copied()
        })
        .collect()
}

/// As a start reads the skills' effects, an immunity is what its world's rules say: with no rule
/// the short effects read as no immunity and the long ones as no ward (their data names neither
/// the long one nor its classes); with the test world's twelve (three of them the install's skills
/// put on), each leaves its long one, which keeps its classes off for certain; and a world's rows
/// are its immunities alone.
/// Behaviour: server.effects.immunities-as-rows-say
#[test]
fn an_immunity_reads_as_its_worlds_rules_say_and_without_rows_as_none() {
    use yalain_world::effect_defs::{EffectRules, Ward};
    let p = Portal::open();
    let mut states = skills_effect_states(&p);
    let mut own = EffectRules::default();
    for (short, long, classes) in yalain_testkit::TEST_IMMUNITIES {
        own.immunities.insert(short, long);
        own.wards.insert(
            long,
            Ward {
                classes: classes.to_vec(),
                effects: Vec::new(),
                chance: 1.0,
            },
        );
    }
    assert_eq!(own.immunities.len(), 12);
    let by_skills = p.effects_ruled(&states, &own);
    let skills_put_on: Vec<u32> = own
        .immunities
        .keys()
        .copied()
        .filter(|s| {
            matches!(
                by_skills.get(*s).map(|d| &d.kind),
                Some(Kind::Immunity { .. })
            )
        })
        .collect();
    assert_eq!(skills_put_on, [0x7000_071C, 0x7000_071E, 0x7000_0720]);
    states.extend(own.immunities.keys());
    let none = p.effects_ruled(&states, &EffectRules::default());
    assert!(
        !none
            .effects
            .values()
            .any(|d| matches!(d.kind, Kind::Immunity { .. })),
        "no immunity without a rule"
    );
    let read = p.effects_ruled(&states, &own);
    for (short, long) in &own.immunities {
        let s = read.get(*short).expect("the short one");
        assert_eq!(s.kind, Kind::Immunity { then: *long }, "{short:08X}");
        assert!(none.get(*short).is_some(), "{short:08X} reads either way");
        assert!(
            !matches!(none.get(*long).map(|d| &d.kind), Some(Kind::Ward { .. })),
            "{long:08X} keeps nothing off by its own data"
        );
        match &read.get(*long).expect("the long one comes with it").kind {
            Kind::Ward {
                classes, chance, ..
            } => {
                assert_eq!(classes, &own.wards[long].classes, "{long:08X}");
                assert_eq!(chance.at(50.0), Some(1.0));
            }
            k => panic!("{long:08X}: {k:?}"),
        }
    }
    // A world's one row: the stun's short one leaves the root's long one; the others are no
    // immunity at all.
    let mut files = tyrant_world();
    files.insert(
        "p/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x70000720\nthen = 0x7000071D\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let rows = p.compile(&files).effect_rules;
    let ruled = p.effects_ruled(&states, &rows);
    let immunities: Vec<(u32, &Kind)> = ruled
        .effects
        .iter()
        .filter(|(_, d)| matches!(d.kind, Kind::Immunity { .. }))
        .map(|(s, d)| (*s, &d.kind))
        .collect();
    assert_eq!(
        immunities,
        [(0x7000_0720, &Kind::Immunity { then: 0x7000_071D })]
    );
}

/// The counters read with the effect each answers with, and its chance; the wards with what they
/// keep off.
/// Behaviour: server.effects.counters-and-wards-read
#[test]
fn the_counters_and_wards_read_as_the_data_defines_them() {
    let p = Portal::open();
    let t = p.effects(&[
        0x6F00_2646,
        0x6F00_2648,
        0x6F00_24C8,
        0x6F00_24CB,
        0x6F00_24CE,
        0x6F00_266E,
        0x6F00_2671,
        0x6F00_2672,
        0x6F00_2675,
    ]);
    let counter = |s: u32| match &t.get(s).expect("read").kind {
        Kind::Counter { effect, chance } => (*effect, chance.at(30.0)),
        k => panic!("{s:08X}: {k:?}"),
    };
    assert_eq!(counter(0x6F00_2646), (0x6F00_2647, Some(0.05)));
    assert_eq!(counter(0x6F00_2648), (0x6F00_2649, Some(0.1)));
    assert_eq!(counter(0x6F00_24C8), (0x6F00_24C9, Some(0.05)));
    assert_eq!(counter(0x6F00_24CB), (0x6F00_24CC, Some(0.03)));
    assert_eq!(counter(0x6F00_24CE), (0x6F00_24CF, Some(0.03)));
    // Its answers come with it, and do what they say: harm, and less armor.
    let harm = t.get(0x6F00_2647).expect("Countering's answer");
    assert!(
        matches!(&harm.kind, Kind::VitalOverTime { per_second, .. } if per_second.at(0.0) == Some(-120.0))
    );
    assert_eq!(harm.duration.at(30.0), Some(1.0));
    let brittle = t.get(0x6F00_24C9).expect("Brittle Bones's answer");
    assert_eq!(brittle.changes(30.0), [(0x4_0125, false, -50.0)]);
    assert_eq!(brittle.duration.at(30.0), Some(30.0));
    let ward = |s: u32| match &t.get(s).expect("read").kind {
        Kind::Ward {
            classes, chance, ..
        } => (classes.clone(), chance.at(30.0).expect("a chance")),
        k => panic!("{s:08X}: {k:?}"),
    };
    assert_eq!(ward(0x6F00_266E), (vec![22, 5061], 1.0));
    assert_eq!(ward(0x6F00_2672), (vec![48, 1119, 5013], 0.15));
    assert_eq!(ward(0x6F00_2675), (vec![53, 5007, 5022, 5046], 0.15));
    assert_eq!(
        ward(0x6F00_2671),
        (vec![49, 5014, 26, 4015, 5043, 5050], 0.15)
    );
    // They go on their wearers as records.
    for s in [0x6F00_2646, 0x6F00_266E] {
        assert!(t.get(s).expect("read").client_visible(), "{s:08X}");
    }
    // What an Armor Ward keeps off holds the counters' own.
    assert_eq!(brittle.eq_class, 5061);
}

/// The effects that watch attacks read with what they take and send back: a creature's Absorption,
/// a caster's Thornskin, Darkfoe's always a fifth, the armor's one time in five, Thorns' at a third
/// against a player, an amount rather than a share, and what lowers vigor (which an attack doesn't).
/// Behaviour: server.effects.watchers-read
#[test]
fn the_watchers_read_as_the_data_defines_them() {
    let p = Portal::open();
    let t = p.effects(&[
        0x6F00_0186,
        0x6F00_018A,
        0x7000_1C79,
        0x7000_08D8,
        0x7000_070E,
        0x6F00_1964,
        0x7000_09FD,
        0x6F00_1AA6,
        0x6F00_264F,
    ]);
    let w = |s: u32| match &t.get(s).expect("read").kind {
        Kind::Watcher(w) => (**w).clone(),
        k => panic!("{s:08X}: {k:?}"),
    };
    let absorption = w(0x6F00_0186);
    assert_eq!(absorption.absorbs.chance, 1.0);
    assert_eq!(absorption.absorbs.amount.at(1.0), Some(0.05));
    assert!(absorption.sends_back.amount.is_empty());
    assert!(absorption.shares && absorption.watches);
    let reflection = w(0x6F00_018A);
    assert_eq!(reflection.sends_back.amount.at(1.0), Some(0.025));
    assert!(reflection.absorbs.amount.is_empty());
    // A practice dummy's: a hundredth a point, for good.
    let dummy = w(0x7000_1C79);
    assert_eq!(dummy.sends_back.amount.at(1.0), Some(0.01));
    assert_eq!(dummy.sends_back.amount.at(500.0), Some(5.0));
    assert!((dummy.sends_back.amount.at(35.0).unwrap_or(0.0) - 0.35).abs() < 1e-3);
    assert!(dummy.watches);
    let thornskin = w(0x7000_08D8);
    assert_eq!(thornskin.sends_back.amount.at(1.0), Some(0.08));
    assert_eq!(thornskin.sends_back.amount.at(50.0), Some(0.35));
    assert_eq!(w(0x7000_070E).sends_back.amount.at(30.0), Some(0.2));
    let armor = w(0x6F00_1964);
    assert_eq!(armor.sends_back.chance, 0.2);
    assert_eq!(armor.sends_back.amount.at(0.0), Some(0.1));
    let thorns = w(0x7000_09FD);
    assert_eq!(thorns.against_a_player, 1.0 / 3.0);
    let might = w(0x6F00_1AA6);
    assert_eq!(might.absorbs.amount.at(0.0), Some(135.0));
    assert!(!might.shares);
    assert!(
        !w(0x6F00_264F).watches,
        "vigor's, which no attack lowers here"
    );
    // They go on as records.
    assert!(t.get(0x7000_070E).expect("read").client_visible());
    assert!(t.get(0x6F00_0186).expect("read").lasts());
}

/// The protections read with their lists and chances: Extinguish Blaze's along a line from a fifth
/// at 1 to 0.7 at 50, Immolation's, Cure Disease's and the Blockers' always.
/// Behaviour: server.effects.protections-read
#[test]
fn the_protections_read_as_the_data_defines_them() {
    let p = Portal::open();
    let t = p.effects(&[
        0x7000_1F48,
        0x7000_1F53,
        0x7000_1F63,
        0x7000_1F19,
        0x6F00_21A9,
        0x6F00_1141,
    ]);
    let ward = |s: u32| match &t.get(s).expect("read").kind {
        Kind::Ward {
            classes, chance, ..
        } => (classes.clone(), chance.clone()),
        k => panic!("{s:08X}: {k:?}"),
    };
    let (blaze, chance) = ward(0x7000_1F48);
    assert_eq!(blaze, [48, 1119, 5013]);
    assert_eq!((chance.at(1.0), chance.at(50.0)), (Some(0.2), Some(0.7)));
    let (immolation, chance) = ward(0x7000_1F53);
    assert_eq!(immolation, [48, 5013]);
    assert_eq!(chance.at(30.0), Some(1.0));
    let (disease, chance) = ward(0x7000_1F63);
    assert_eq!(disease, [49, 5014, 26, 4015, 5043, 5050]);
    assert_eq!(chance.at(30.0), Some(1.0));
    for s in [0x7000_1F19, 0x6F00_21A9, 0x6F00_1141] {
        let (blocker, chance) = ward(s);
        assert_eq!(blocker, [117], "{s:08X}");
        assert_eq!(chance.at(30.0), Some(1.0));
    }
}

/// No use of a skill and no aura keeps off its own: each effect after a protection in its list is
/// of a class the protection leaves alone, over every skill and every aura they read.
/// Behaviour: server.effects.protections-read
#[test]
fn no_skill_or_aura_keeps_off_its_own_effects() {
    let p = Portal::open();
    let skills = p.skills();
    let mut lists: Vec<(String, Vec<u32>)> = skills
        .skills
        .iter()
        .filter_map(|(k, d)| d.usage.as_ref().map(|u| (k, u)))
        .flat_map(|(k, u)| {
            [
                (format!("skill {k}"), u.target_effects.clone()),
                (format!("skill {k} on its user"), u.user_effects.clone()),
            ]
        })
        .collect();
    let mut states: Vec<u32> = lists.iter().flat_map(|(_, l)| l.iter().copied()).collect();
    // The aura that names a Blocker, with the skills' own.
    states.push(0x6F00_0225);
    states.sort_unstable();
    states.dedup();
    let t = p.effects(&states);
    for d in t.effects.values() {
        if let Kind::Aura(a) = &d.kind {
            lists.push((format!("aura {:08X}", d.state), a.pulsed.clone()));
        }
    }
    let mut wards = 0;
    for (who, list) in &lists {
        for (i, state) in list.iter().enumerate() {
            let Some(Kind::Ward { classes, .. }) = t.get(*state).map(|d| &d.kind) else {
                continue;
            };
            wards += 1;
            for later in &list[i + 1..] {
                let class = t.get(*later).map_or(0, |d| d.eq_class);
                assert!(
                    !classes.is_empty() && !classes.contains(&class),
                    "{who}: {state:08X} would keep off {later:08X}"
                );
            }
        }
    }
    assert!(wards >= 3, "the protections are among them: {wards}");
    // The Blocker comes on after what it blocks.
    let Some(Kind::Aura(a)) = t.get(0x6F00_0225).map(|d| &d.kind) else {
        panic!("the aura")
    };
    assert_eq!(a.pulsed, [0x6F00_1140, 0x6F00_1141]);
    assert_eq!(t.get(0x6F00_1140).map(|d| d.eq_class), Some(117));
}

/// A skill used on oneself names its effects in its list for its user, not its target's: Immolation's
/// protection and Bladeskin's aura come on by using them. The plain Bladeskin's aura pulses Bladeskin
/// alone; only the Soul Defractor's names a Blocker.
/// Behaviour: server.effects.self-cast-lists
#[test]
fn immolation_and_bladeskin_put_their_effects_on_their_user() {
    use auberean_protocol::{queue, ClientMessage};
    use auberean_script::args::Arg;
    use yalain_testkit::play::server_call;
    use yalain_testkit::Harness;
    use yalain_world::effects::{self, Cast, On};
    use yalain_world::skill_use::function;
    use yalain_world::state::SkillState;
    const IMMOLATION: u32 = 1079;
    const BLADESKIN: u32 = 1006;
    const PROTECTION: u32 = 0x7000_1F53;
    const AURA: u32 = 0x6F00_00C8;
    const WATCHER: u32 = 0x6F00_10F5;
    /// A fire effect over time.
    const BURNS: u32 = 0x6F00_10C7;

    let p = Portal::open();
    let mut skills = p.skills();
    let list = |s: u32| skills.skills[&s].usage.as_ref().expect("used").clone();
    assert!(list(IMMOLATION).target_effects.is_empty());
    assert!(list(BLADESKIN).target_effects.is_empty());
    assert_eq!(
        list(IMMOLATION).user_effects,
        [0x7000_07F8, 0x7000_1F51, PROTECTION, 0x7000_1F52]
    );
    assert_eq!(list(BLADESKIN).user_effects, [AURA]);
    let mut states = vec![BURNS, 0x6F00_0225];
    states.extend(list(IMMOLATION).user_effects);
    states.extend(list(BLADESKIN).user_effects);
    let table = p.effects(&states);
    let Some(Kind::Aura(a)) = table.get(AURA).map(|d| &d.kind) else {
        panic!("the aura")
    };
    assert_eq!(a.pulsed, [WATCHER]);
    for s in [IMMOLATION, BLADESKIN] {
        let u = skills
            .skills
            .get_mut(&s)
            .and_then(|d| {
                d.parents.clear();
                d.prereqs.clear();
                d.usage.as_mut()
            })
            .expect("used");
        u.implements_right = -1;
        u.implements_left = -1;
        u.vigor_add = 0.0;
        u.vigor_mult = 0.0;
        u.min_vigor = 0.0;
        u.focus_add = (0.0, 0.0);
    }

    let mut h = Harness::new();
    let (b, me) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        queue::WEENIE,
        &ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    h.server.skill_table = skills;
    h.server.effect_table = table;
    let world = *h.server.players.keys().next().expect("in the world");
    for (n, skill) in [IMMOLATION, BLADESKIN].into_iter().enumerate() {
        let held = SkillState {
            skill,
            granted: 50,
            mask: 1,
            cost: 0,
            children: 0,
            dependents: 0,
            spent: 0,
        };
        if let Some(p) = h.server.players.get_mut(&world) {
            p.play.skills.push(held);
        }
        h.bots[b].send(
            true,
            queue::WEENIE,
            &server_call(
                function::USE,
                &[
                    Arg::Int(u32::try_from(n).unwrap_or(0) + 1),
                    Arg::Int(skill),
                    Arg::LongInt(me),
                ],
            ),
        );
        h.run(400);
    }
    let holds = |h: &Harness, s: u32| {
        h.server
            .players
            .get(&world)
            .is_some_and(|p| p.play.effects.iter().any(|e| e.state == s))
    };
    assert!(holds(&h, PROTECTION), "Immolation's protection");
    assert!(holds(&h, WATCHER), "Bladeskin");
    let clock = h.clock();
    effects::apply_on(
        &mut h.server,
        &mut h.net,
        On::Player(world),
        BURNS,
        Cast {
            spellcraft: 30.0,
            ..Cast::default()
        },
        clock,
    );
    assert!(!holds(&h, BURNS), "fire kept off");
}

/// Plan B, Immolation and Taunt Force answer what comes at them, of any class and always: Plan B and
/// Immolation with fire over time. Taunt Force has no time to last, so its Challenge doesn't come;
/// the Challenge itself is a taunt.
/// Behaviour: server.effects.replies-read
#[test]
fn the_effects_that_answer_what_comes_at_them_read_as_the_data_defines_them() {
    let p = Portal::open();
    let t = p.effects(&[0x6F00_0027, 0x7000_1F51, 0x7000_1EDA]);
    let reply = |s: u32| match &t.get(s).expect("read").kind {
        Kind::Reply {
            effect,
            chance,
            classes,
        } => (*effect, chance.at(30.0), classes.is_empty()),
        k => panic!("{s:08X}: {k:?}"),
    };
    assert_eq!(reply(0x6F00_0027), (0x6F00_10C7, Some(1.0), true));
    assert_eq!(reply(0x7000_1F51), (0x7000_1F54, Some(1.0), true));
    assert_eq!(reply(0x7000_1EDA), (0x7000_1EDB, Some(1.0), true));
    assert!(t.get(0x6F00_0027).expect("read").lasts());
    assert!(t.get(0x7000_1F51).expect("read").lasts());
    assert!(!t.get(0x7000_1EDA).expect("read").lasts());
    for burn in [0x6F00_10C7, 0x7000_1F54] {
        assert!(matches!(
            t.get(burn).expect("what it adds").kind,
            Kind::VitalOverTime { .. }
        ));
    }
    assert_eq!(
        t.get(0x7000_1EDB).expect("read").kind,
        Kind::Taunt(Scale(vec![(1.0, 0.01), (10.0, 0.05)]))
    );
}

/// A recipe that binds its product names it by the product's ordinal over the whole spinner range
/// (`0x6F000E9D`: each outcome makes `0x470008D4` and binds it, spinners 1 to 100).
/// Behaviour: server.craft.recipe-binds-read
#[test]
fn a_recipe_that_binds_its_product_reads_the_bind_on_its_ordinal() {
    use yalain_world::craft::Action;
    let p = Portal::open();
    let c = p.crafting(&[], &[0x6F00_0E9D]);
    let r = &c.recipes[&0x6F00_0E9D];
    let outcomes: Vec<_> = r.checks.iter().flat_map(|k| k.outcomes.iter()).collect();
    let mut bound = 0;
    for o in &outcomes {
        let made: Vec<u32> = o
            .actions
            .iter()
            .filter_map(|a| match a {
                Action::Produce {
                    template: 0x4700_08D4,
                    ordinal,
                    ..
                } => Some(*ordinal),
                _ => None,
            })
            .collect();
        for a in &o.actions {
            if let Action::Bind { ordinal, spinners } = a {
                assert!(made.contains(ordinal), "binds what it makes");
                assert_eq!(*spinners, (1, 100));
                bound += 1;
            }
        }
    }
    assert!(bound >= 3, "{bound} binds");
}

/// A forager's food is drunk as a potion is; its class makes it destroyed on use, but it wears by
/// its uses, so its use doesn't spend it; its two effects heal health and vigor, 244 at the
/// spellcraft of 40 (2017: the heal of 10 of 15 foods).
/// Behaviour: server.items.food-read
#[test]
fn a_forager_s_food_reads_as_a_drink_that_heals_health_and_vigor() {
    use yalain_testkit::FOOD;
    use yalain_world::effect_defs::Kind;
    use yalain_world::item_use;
    let rows = yalain_testkit::test_item_rows();
    let p = Portal::open();
    let food = p.template(FOOD);
    assert_eq!(
        item_use::behavior_of(&rows, FOOD, &food.props),
        Some(item_use::DRINK)
    );
    assert!(food.props.flag("Item_IsDestroyOnUse"), "its class says so");
    assert!(
        !item_use::spends(&rows, FOOD, &food.props),
        "it wears instead"
    );
    let uses: Vec<(u32, f32)> = rows.effects(FOOD).collect();
    let states: Vec<u32> = uses.iter().map(|(s, _)| *s).collect();
    let t = p.effects(&states);
    let mut flags = Vec::new();
    for (state, spellcraft) in uses {
        let Some(Kind::InstantVital { flags: f, change }) = t.get(state).map(|d| d.kind.clone())
        else {
            panic!("{state:08X} heals at once");
        };
        let at = change.at(spellcraft).expect("a change");
        assert_eq!(at.floor(), 244.0, "{state:08X}: {at}");
        flags.push(f & 0x3);
    }
    assert_eq!(flags, [1, 2], "health, then vigor");
}

/// A resurrection's protection lasts 180 s and a city recall's 30 s, both with the glow
/// `0x4100000F`, as their saved states define them; the test world's effects give the same.
/// Behaviour: server.effects.recall-and-lifestone-protection-read
#[test]
fn the_lifestone_and_city_recall_protections_last_and_glow_as_their_states_say() {
    use yalain_world::effects::{lifestone_protection, protection, recall_protection, Protection};
    let p = Portal::open();
    let t = p.effects(&[protection::STATE, recall_protection::STATE]);
    let lifestone = Protection {
        state: 0x7000_0973,
        seconds: 180.0,
        fx: 0x4100_000F,
        flags: 0x44,
        ended: (0x847E_5E83, 0x2500_000B),
    };
    let recall = Protection {
        state: 0x7000_2014,
        seconds: 30.0,
        fx: 0x4100_000F,
        flags: 0x42,
        ended: (0x6E03_B375, 0x2500_000B),
    };
    assert_eq!(lifestone_protection(&t), Some(lifestone));
    assert_eq!(recall_protection(&t), Some(recall));
    let test = yalain_testkit::test_effects();
    assert_eq!(lifestone_protection(&test), Some(lifestone));
    assert_eq!(recall_protection(&test), Some(recall));
}

/// The recalls' effects read where they go: the lifestone's and Portal Recall's to the places a
/// player keeps (links 0x40000001 and 0x40000004), each city's to its place by name (told, in its
/// own table), Arramora's to its place untold (the generic class's own), Allegiance Recall's to the
/// allegiance's hall; a city recall's protection lasts 30 s with the lifestone's glow.
/// Behaviour: server.effects.recalls-read
#[test]
fn the_recalls_read_where_they_go() {
    use yalain_world::effect_defs::Recall;
    let p = Portal::open();
    let t = p.effects(&[
        0x7000_0722,
        0x7000_0727,
        0x7000_1FC0,
        0x7000_1FC1,
        0x7000_1FC2,
        0x6F00_0222,
        0x7000_1EC5,
        0x7000_2014,
    ]);
    let recall = |state: u32| match &t.get(state).expect("read").kind {
        Kind::Recall(r) => (r.clone(), t.get(state).and_then(|d| d.name).map(|n| n.1)),
        other => panic!("{state:08X}: {other:?}"),
    };
    assert_eq!(
        recall(0x7000_0722),
        (Recall::Link(0x4000_0001), Some(0x2500_115A))
    );
    assert_eq!(
        recall(0x7000_0727),
        (Recall::Link(0x4000_0004), Some(0x2500_115B))
    );
    for (state, name, table) in [
        (0x7000_1FC0, "human_recall_cragstone_01", 0x2500_1239),
        (0x7000_1FC1, "tumerok_recall_ikeras_01", 0x2500_123A),
        (0x7000_1FC2, "lugian_recall_linvaktukal_01", 0x2500_123B),
    ] {
        assert_eq!(
            recall(state),
            (
                Recall::Named {
                    names: vec![name.into()],
                    told: true
                },
                Some(table)
            )
        );
    }
    assert_eq!(
        recall(0x6F00_0222).0,
        Recall::Named {
            names: vec!["arramora_start".into()],
            told: false
        }
    );
    assert_eq!(recall(0x7000_1EC5).0, Recall::Allegiance);
    let protection = t.get(0x7000_2014).expect("the protection");
    assert_eq!(
        (protection.duration.at(1.0), protection.fx),
        (Some(30.0), 0x4100_000F)
    );
}

/// Every refining recipe the install holds reads with the template it yields, a stack of a material,
/// each of the ten products by the recipes of its own (2017: Steel, the recipe recorded).
/// Behaviour: server.craft.refined-products-in-the-install
#[test]
fn every_refining_recipe_reads_with_its_product() {
    use yalain_world::craft::Custom;
    let p = Portal::open();
    let steel: Vec<u32> = (0x6F00_10AA..=0x6F00_10AD).collect();
    let dramastic: Vec<u32> = (0x6F00_109E..=0x6F00_10A1).collect();
    let bricks = [0x6F00_1FDF, 0x6F00_1FE1, 0x6F00_1FE3];
    for (recipes, product) in [
        (steel.as_slice(), 0x4700_0B40),
        (dramastic.as_slice(), 0x4700_0B46),
        (bricks.as_slice(), 0x4700_0655),
    ] {
        let c = p.crafting(&[], recipes);
        for r in recipes {
            assert_eq!(
                c.recipes.get(r).map(|d| d.custom),
                Some(Custom::Refine {
                    product,
                    full_at: 150,
                    start: 34,
                }),
                "{r:08X}"
            );
        }
        assert!(c.templates().contains(&product), "the catalog makes it");
        assert!(
            p.template(product).props.int("Item_MaxStackSize").is_some(),
            "a stack"
        );
    }
    // Card melds work out their own product; spellbinding makes a totem.
    let c = p.crafting(&[], &[0x6F00_1ABB, 0x6F00_1081]);
    assert_eq!(c.recipes[&0x6F00_1ABB].custom, Custom::Unknown);
    assert_eq!(c.recipes[&0x6F00_1081].custom, Custom::Spellbind);
}

/// The install's spellbinding recipes read as the kind each is: a minor one binds one enchantment,
/// a major one each of them, and a major one asks 30 more of the craft skill than the minor at the
/// same item level.
/// Behaviour: server.craft.spellbinding-major-takes-each
#[test]
fn the_installs_major_spellbinding_recipes_bind_each_enchantment_and_are_thirty_harder() {
    use yalain_world::craft::Custom;
    let p = Portal::open();
    let c = p.crafting(&[], &[0x6F00_1081, 0x6F00_1082, 0x6F00_108D, 0x6F00_108E]);
    for (minor, major) in [(0x6F00_1081, 0x6F00_1082), (0x6F00_108D, 0x6F00_108E)] {
        assert_eq!(c.recipes[&minor].custom, Custom::Spellbind, "{minor:08X}");
        assert_eq!(
            c.recipes[&major].custom,
            Custom::SpellbindAll,
            "{major:08X}"
        );
        for level in [20, 35, 50] {
            assert_eq!(
                c.recipes[&major].difficulty_at(level),
                c.recipes[&minor].difficulty_at(level) + 30,
                "{major:08X} at {level}"
            );
        }
    }
}

/// The install's weapons, armor and shields read as giving up their enchantments to spellbinding,
/// as their qualities say; an object that is no item says nothing of it.
/// Behaviour: server.craft.spellbinding-refuses-an-unextractable-item
#[test]
fn the_installs_weapons_armor_and_shields_may_give_up_their_enchantments() {
    use yalain_content::props::EXTRACTABLE;
    use yalain_content::Prop;
    let p = Portal::open();
    for t in [0x4700_207F, 0x4700_0D88, 0x4700_1C0F] {
        assert_eq!(
            p.template(t).props.get(EXTRACTABLE),
            Some(&Prop::Bool(true)),
            "{t:08X}"
        );
    }
    assert_eq!(p.template(0x4700_2E4D).props.get(EXTRACTABLE), None);
}

/// The install's slots read what they ask: spellbinding's sword by the spinner, a level up to 50
/// and an Arcane Lore from 51; an armor empowerment's refused flag, which the recipe itself adds;
/// a recipe's cutoff.
/// Behaviour: server.craft.slots-ask-level-and-lore
#[test]
fn the_installs_slots_read_their_level_lore_flags_and_cutoff() {
    use yalain_world::craft::{error, Action, Limit};
    let p = Portal::open();
    let c = p.crafting(&[], &[0x6F00_1081, 0x6F00_030A, 0x6F00_106C]);
    let slot = &c.recipes[&0x6F00_1081].ingredients[0];
    assert_eq!(slot.level, Limit::ByTable(0x6F00_06B6));
    assert_eq!(slot.lore, Limit::ByTable(0x6F00_0679));
    assert_eq!(
        c.level_or_lore_refused(slot, 20, 20, 0),
        0,
        "as 2017, level 20"
    );
    assert_eq!(
        c.level_or_lore_refused(slot, 20, 23, 0),
        error::ITEM_LEVEL_TOO_HIGH
    );
    assert_eq!(c.level_or_lore_refused(slot, 51, 90, 7), 0, "lore 7 at 51");
    assert_eq!(
        c.level_or_lore_refused(slot, 51, 1, 8),
        error::ITEM_LORE_TOO_HIGH
    );
    let empower = &c.recipes[&0x6F00_030A];
    assert_eq!(empower.ingredients[1].restricted_flags, 8);
    assert!(empower
        .checks
        .iter()
        .flat_map(|x| &x.outcomes)
        .flat_map(|o| &o.actions)
        .any(|a| matches!(
            a,
            Action::Flag {
                ordinal: 2,
                flags: 8,
                ..
            }
        )));
    assert_eq!(c.recipes[&0x6F00_106C].cutoff, Some(50));
    assert_eq!(empower.cutoff, None);
}

/// The install's things say how they are held: a looted bow takes both hands and hangs as a bow,
/// a polearm too, a handblade from its own places in either hand, a shield in the off hand, a tool
/// from the first place.
/// Behaviour: server.weapons.hold-read
#[test]
fn a_things_hold_reads_from_its_template() {
    use yalain_world::equip::{flags, hold_of};
    let p = Portal::open();
    let mut catalog = yalain_content::Catalog::default();
    for t in [
        0x4700_07A3,
        0x4700_0730,
        0x4700_071F,
        0x4700_051B,
        0x4700_06FD,
        0x4700_0CC5,
    ] {
        catalog.insert(p.template(t));
    }
    let bow = hold_of(&catalog, 0x4700_07A3);
    assert_eq!(
        (
            bow.primary,
            bow.secondary,
            bow.valid,
            bow.taken,
            bow.precluded,
            bow.flags
        ),
        (2, 1, 64, 192, 128, flags::WIELDED)
    );
    let polearm = hold_of(&catalog, 0x4700_0730);
    assert_eq!(
        (polearm.primary, polearm.secondary, polearm.taken),
        (1, 2, 192)
    );
    let blade = hold_of(&catalog, 0x4700_071F);
    assert_eq!(
        (blade.primary, blade.secondary, blade.valid, blade.taken),
        (1, 0x11, 192, 64)
    );
    assert_eq!(
        hold_of(&catalog, 0x4700_051B),
        bow,
        "the starting bow as a looted one"
    );
    let strung = |t: u32| yalain_world::skill_use::is_bow(catalog.get(t).expect("in the catalog"));
    assert!(strung(0x4700_07A3), "a looted bow is a bow");
    assert!(!strung(0x4700_071F), "a handblade is not");
    let shield = hold_of(&catalog, 0x4700_06FD);
    assert_eq!(
        (shield.valid, shield.preferred, shield.taken, shield.flags),
        (128, 128, 128, flags::WORN)
    );
    let tool = hold_of(&catalog, 0x4700_0CC5);
    assert_eq!(
        (tool.primary, tool.secondary, tool.taken, tool.flags),
        (1, 1, 192, flags::WORN)
    );
}

/// The orbs' three basic attacks read with two thrown hooks each, a hand each.
/// Behaviour: server.weapons.two-throws-read
#[test]
fn the_skills_that_throw_twice_read_with_each_throws_hand() {
    let t = Portal::open().skills();
    for skill in [1883, 1884, 1885] {
        let u = t.skills[&skill].usage.as_ref().expect("used");
        let thrown: Vec<u32> = u
            .hooks
            .iter()
            .filter(|h| h.missile != 0 && h.flags & 0x4 != 0)
            .map(|h| h.flags & 0x3000)
            .collect();
        assert_eq!(thrown.len(), 2, "{skill}");
        assert_ne!(thrown[0], thrown[1], "{skill}: a hand each");
    }
}

/// A hook's damage by rating reads with all its points: a rating of 30 on the middle line.
/// Behaviour: server.specials.hook-adds-by-rating
#[test]
fn a_hooks_points_read_in_full_and_add_along_their_lines() {
    let t = Portal::open().skills();
    let hook = t.skills[&733]
        .usage
        .as_ref()
        .expect("used")
        .hooks
        .iter()
        .find(|h| !h.add_by_rating.is_empty())
        .expect("a hook with points")
        .clone();
    assert_eq!(
        hook.add_by_rating,
        [(1.0, 12.0), (50.0, 260.0), (150.0, 1300.0)]
    );
    assert_eq!(hook.rated_add(1.0), 12);
    assert_eq!(hook.rated_add(30.0), 158);
    assert_eq!(hook.rated_add(100.0), 780);
    assert_eq!(hook.rated_add(200.0), 1300, "held at its last");
}

/// The buff that lowers what skills cost is read with its stat and its line by spellcraft.
/// Behaviour: server.specials.vigor-lowered-by-effects
#[test]
fn the_buff_that_lowers_skills_costs_reads_with_its_stat() {
    let p = Portal::open();
    let t = p.effects(&[0x6F00_1147]);
    let d = t.get(0x6F00_1147).expect("the buff");
    let changes = d.changes(20.0);
    assert_eq!(changes.len(), 1);
    let (stat, multiply, by) = changes[0];
    assert_eq!(stat, yalain_world::effects::VIGOR_COST_ADD);
    assert!(!multiply);
    assert!((by + 22.449).abs() < 0.01, "{by}");
}

/// A weapon's three stances read from its template's qualities.
/// Behaviour: server.weapons.mode-by-stance
#[test]
fn a_weapons_three_stances_read_from_its_template() {
    let t = Portal::open().template(0x4700_051C);
    assert_eq!(t.props.word("Weapon_SingleWeaponStance"), Some(0x4100_000A));
    assert_eq!(t.props.word("Weapon_ShieldStance"), Some(0x4100_000B));
    assert_eq!(t.props.word("Weapon_TwoWeaponStance"), Some(0x4100_000E));
}

/// The auras that raise a weapon's damage read as the data defines them: Infected Caress holds on a
/// weapon and adds 10 at 1, 80 at 50; Wound Twister on any item and multiplies by 1.03 at 1, 1.15 at
/// 50.
/// Behaviour: server.auras.damage-held-on-a-weapon
#[test]
fn the_auras_on_a_weapons_damage_read_as_the_data_defines_them() {
    use yalain_world::effect_defs::aura_target;
    use yalain_world::made::stat;
    const CARESS: u32 = 0x6F00_00CD;
    const TWISTER: u32 = 0x6F00_011C;
    let p = Portal::open();
    let t = p.effects(&[CARESS, TWISTER]);
    let aura = |state: u32| match &t.get(state).expect("the aura").kind {
        Kind::Aura(a) => a.clone(),
        k => panic!("{k:?}"),
    };
    let (caress, twister) = (aura(CARESS), aura(TWISTER));
    assert_eq!(caress.targets, aura_target::WEAPON);
    assert_eq!(twister.targets, aura_target::ITEM);
    let change = |state: u32, at: f32| {
        let d = t.get(state).expect("the pulse");
        d.changes(at)
    };
    assert_eq!(change(caress.pulsed[0], 1.0), [(stat::DAMAGE, false, 10.0)]);
    assert_eq!(
        change(caress.pulsed[0], 50.0),
        [(stat::DAMAGE, false, 80.0)]
    );
    assert_eq!(change(twister.pulsed[0], 1.0), [(stat::DAMAGE, true, 1.03)]);
    assert_eq!(
        change(twister.pulsed[0], 50.0),
        [(stat::DAMAGE, true, 1.15)]
    );
}

/// The templates a pickup's Increment names are attunable in the data: an Attuned Tessera, and a Lost
/// Artifact.
/// Behaviour: server.inventory.an-attunable-item-is-not-put-down
#[test]
fn the_templates_whose_taking_increments_a_quest_are_attunable() {
    let p = Portal::open();
    for did in [
        0x4700_15B1,
        0x4700_16C6,
        0x4700_16CE,
        0x4700_16D0,
        0x4700_16D2,
    ] {
        let t = p.template(did);
        assert!(t.props.flag("Item_IsAttunable"), "{did:#x}");
        assert!(
            t.props
                .text("Item_AcquireEffect1")
                .is_some_and(|e| e.starts_with("Eff_IncrementQuest")),
            "{did:#x}"
        );
    }
}

/// The three Contracts on sale are bought for what their acquiring does, which the world can't do,
/// and are not destroyed as they are acquired; a template whose acquiring moves a quest is not, and
/// nor are the ten bounty tokens, whose acquiring gives a quest and then destroys the token.
/// Behaviour: server.store.a-sale-the-world-cannot-make-is-not-paid-for
#[test]
fn the_contracts_are_bought_for_what_their_acquiring_does() {
    use yalain_world::quests::acquiring_does_what_the_world_cannot as more;
    use yalain_world::quests::destroyed_on_acquiring as destroyed;
    let p = Portal::open();
    for did in [0x4700_18D1, 0x4700_18D2, 0x4700_18D3] {
        let t = p.template(did);
        assert!(more(&t.props) && !destroyed(&t.props), "{did:#x}");
    }
    assert!(!more(&p.template(0x4700_16C6).props), "a Lost Artifact");
    for did in 0x4700_18D6..=0x4700_18DF {
        let t = p.template(did);
        assert!(!more(&t.props) && destroyed(&t.props), "{did:#x}");
        assert!(
            t.props
                .text("Item_AcquireEffect1")
                .is_some_and(|e| e.starts_with("Eff_BestowQuestShinokoBounty")),
            "{did:#x}"
        );
    }
}

/// A world with a keeper for the Shinoko Bounty Office (the install's store template, its first
/// sale a bounty token) and the token's quest.
fn bounty_office_world() -> yalain_world_db::Files {
    let mut files = yalain_world_db::Files::new();
    files.insert(
        "world.toml".into(),
        "format_version = 1\nkey = \"w\"\ngame = \"ac2\"\nera = \"eor\"\npacks = [\"p\"]\n".into(),
    );
    files.insert(
        "p/pack.toml".into(),
        "format_version = 1\nname = \"p\"\nversion = \"0.1.0\"\ngame = \"ac2\"\nauthors = [\"a\"]\nlicense = \"CC0-1.0\"\ndescription = \"d\"\n".into(),
    );
    files.insert(
        "p/server/stores.toml".into(),
        "[[keeper]]\ntemplate = 0x470032BA\nprov = { from = \"authored\" }\n\n[[sale]]\nstore = 0x6F0016EF\nordinal = 0\nprov = { from = \"authored\" }\n"
            .into(),
    );
    files.insert(
        "p/server/quests/8000032D.toml".into(),
        "[[quest]]\nid = 0x8000032D\nstate = 0x6F000C81\nprov = { from = \"authored\" }\n".into(),
    );
    files
}

/// The install's bounty token, sold by its own store to a world's keeper: bought for its price, it
/// gives its bounty's quest and is gone from the pack; with the quest under way, its sale is for
/// others, so buying it again is refused and costs nothing.
/// Behaviour: server.quests.an-item-acquired-moves-its-quest
#[test]
fn the_installs_bounty_token_bought_gives_its_quest_and_is_gone() {
    use auberean_protocol::queue;
    use auberean_script::args::Arg;
    use yalain_testkit::play::server_call;
    use yalain_testkit::Harness;
    use yalain_world::graph::{Builder, Slot};
    const OFFICER: u32 = 0x4700_32BA;
    const STORE: u32 = 0x6F00_16EF;
    const TOKEN: u32 = 0x4700_18D6;
    const QUEST: u32 = 0x8000_032D;
    const KEEPER: u64 = 0x8130_0000_0000_0101;
    let p = Portal::open();
    let t = p.compile(&bounty_office_world());
    let sale = t.stores.sales_of(STORE)[0].clone();
    assert_eq!((sale.product, sale.cost), (TOKEN, 50.0));
    let mut h = Harness::new();
    h.server.stores = t.stores.clone();
    h.server.quests = t.quests.clone();
    h.server.catalog = p.catalog(&t);
    h.server.quest_ids = p.quest_ids().clone();
    h.server.content = yalain_content::ContentPack {
        objects: vec![yalain_content::ContentObject {
            object: Some(KEEPER),
            template: OFFICER,
            description: p.template(OFFICER).description,
            cell: 0x0299_0109,
            origin: [61.0, 241.0, -44.6],
            rotation: [1.0, 0.0, 0.0, 0.0],
            kind: yalain_content::Kind::Npc,
            label: String::new(),
            placed: "authored for a test".into(),
            destination: None,
            facts: yalain_content::Facts::default(),
            walks: None,
            gate: None,
        }],
        ..yalain_content::ContentPack::default()
    };
    let (b, me) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    for player in h.server.players.values_mut() {
        yalain_world::quals::set_int(&mut player.qualities, 3100, 200);
    }
    let mut u = Builder::new();
    u.object(
        0x245,
        &[
            Slot::Ref(None),
            Slot::Ref(None),
            Slot::Long(KEEPER),
            Slot::Ref(None),
            Slot::Int(0),
            Slot::Long(me),
            Slot::Int((-1.0f32).to_bits()),
            Slot::Long(0),
            Slot::Int(0),
            Slot::Long(0),
            Slot::Int(0),
            Slot::Ref(None),
            Slot::Int(0),
            Slot::Int(316),
            Slot::Int(0),
            Slot::Int(0),
        ],
    );
    h.bots[b].send(
        true,
        queue::WEENIE,
        &server_call(0x8216_0016, &[Arg::Object(u.graph())]),
    );
    h.run(10);
    let buy = |h: &mut Harness| {
        let mut g = Builder::new();
        g.object(
            0x1B76,
            &[
                Slot::Long(yalain_world::store::stock_id(&sale)),
                Slot::Ref(None),
                Slot::Long(me),
                Slot::Int(1),
                Slot::Long(KEEPER),
                Slot::Int(0),
                Slot::Int(0),
            ],
        );
        h.bots[b].send(
            true,
            queue::WEENIE,
            &server_call(
                yalain_world::store::function::PURCHASE,
                &[Arg::Object(g.graph())],
            ),
        );
        h.run(10);
        let player = &h.server.players[&world];
        (
            yalain_world::store::money(&player.qualities),
            player
                .play
                .items
                .iter()
                .filter(|i| i.template == TOKEN)
                .count(),
            player
                .play
                .quests
                .iter()
                .find(|q| q.quest == QUEST)
                .map(|q| q.status),
        )
    };
    assert_eq!(buy(&mut h), (150, 0, Some(0x1000_0000)), "bought");
    assert_eq!(
        buy(&mut h),
        (150, 0, Some(0x1000_0000)),
        "under way: refused"
    );
}

/// Immolation's effects turn an alchemist's basic attacks: its plain ones go, the fiery ones of the
/// install come with their rating raised by the buff, and with the dark side on, their melee kind.
/// Behaviour: server.weapons.immolations-attacks
#[test]
fn immolation_turns_an_alchemists_basic_attacks_fiery() {
    use auberean_protocol::{queue, ClientMessage, ServerMessage};
    use auberean_script::args::Arg;
    use yalain_testkit::play::server_call;
    use yalain_testkit::{Harness, TEST_CREATURE};
    use yalain_world::effects::{self, Cast, On};
    use yalain_world::state::SkillState;
    const START_ATTACK: u32 = 0x8204_0008;
    const VIAL: u32 = 0x4700_7A01;
    const IMMOLATION: u32 = 1079;
    const DARK_SIDE: u32 = 0x7000_1F43;

    let p = Portal::open();
    let skills = p.skills();
    let mut states = skills.skills[&IMMOLATION]
        .usage
        .as_ref()
        .expect("used")
        .user_effects
        .clone();
    states.push(DARK_SIDE);
    let table = p.effects(&states);

    let mut h = Harness::new();
    h.add_creatures(1);
    let (b, me) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        queue::WEENIE,
        &ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    let beetle = h
        .world_messages(b, 0)
        .iter()
        .find_map(|m| match m {
            ServerMessage::CreateObject(o) if o.weenie.entity_did == TEST_CREATURE => Some(o.id),
            _ => None,
        })
        .expect("the camp's creature");
    h.server.skill_table = skills;
    h.server.effect_table = table;
    h.server
        .catalog
        .implements
        .insert(VIAL, yalain_world::skill_use::implement::ALCHEMY);
    h.arm(b, me, VIAL);
    let world = *h.server.players.keys().next().expect("in the world");
    let at = h.server.players[&world].position;
    if let Some(t) = h.server.things.get_mut(beetle) {
        if let Some(c) = t.creature.as_mut() {
            c.stats.movement.perception = 0.0;
            c.stats.scale = 0.0;
        }
        let mut place = at;
        place.origin[0] += 0.5;
        t.at = Some(place);
        t.max_health = 10_000_000;
        t.health = 10_000_000;
    }
    if let Some(p) = h.server.players.get_mut(&world) {
        // A human's saved list holds every one of these, Fire Breath once it is trained.
        for skill in [
            189, 804, 805, 806, 953, 954, 955, 1371, 1372, 1373, 1374, 1375, 1376,
        ] {
            p.play.skills.push(SkillState {
                skill,
                granted: 1,
                mask: 1,
                cost: 0,
                children: 0,
                dependents: 0,
                spent: 0,
            });
        }
        yalain_world::quals::set_int(
            &mut p.qualities,
            yalain_world::player::quality::HEALTH_MAX,
            10_000_000,
        );
        yalain_world::quals::set_int(
            &mut p.qualities,
            yalain_world::player::quality::HEALTH,
            10_000_000,
        );
    }
    // The skills of the player's stories in a run, swung until each of `want` has come up (each
    // swing draws one, so a short run may miss one).
    let told = |h: &mut Harness, want: &[u32]| {
        // What the server sent before now (a swing chosen before an effect went on) reaches the
        // client first.
        h.run(1);
        let from = h.bots[b].inbox.len();
        h.bots[b].send(
            true,
            queue::WEENIE,
            &server_call(START_ATTACK, &[Arg::LongInt(beetle)]),
        );
        let seen = |h: &Harness| {
            let mut seen: Vec<u32> = h
                .world_messages(b, from)
                .iter()
                .filter_map(|m| match m {
                    ServerMessage::DoStory(e) if e.sender.id == me => Some(e.action.skill),
                    _ => None,
                })
                .collect();
            seen.sort_unstable();
            seen.dedup();
            seen
        };
        h.run(400);
        h.run_until(4000, |h| want.iter().all(|w| seen(h).contains(w)));
        let seen = seen(h);
        h.run(20);
        seen
    };
    let apply = |h: &mut Harness, state: u32| {
        let clock = h.clock();
        assert!(effects::apply_on(
            &mut h.server,
            &mut h.net,
            On::Player(world),
            state,
            Cast {
                spellcraft: 50.0,
                ..Cast::default()
            },
            clock,
        ));
    };
    let rating = |h: &Harness| yalain_world::skill_use::rating_of_for_test(&h.server, world, 1371);
    assert_eq!(told(&mut h, &[804, 805, 806]), [804, 805, 806]);
    let plain = rating(&h);
    for state in [0x7000_1F51, 0x7000_1F52] {
        apply(&mut h, state);
    }
    assert_eq!(told(&mut h, &[1371, 1372, 1373]), [1371, 1372, 1373]);
    assert!(rating(&h) >= plain + 40.0, "{plain} to {}", rating(&h));
    apply(&mut h, DARK_SIDE);
    assert_eq!(told(&mut h, &[1374, 1375, 1376]), [1374, 1375, 1376]);
}

/// The Illuminated Drudge's curse as the install says: it lasts four hours and moves no quest; the
/// other death effect of the template moves a quest.
/// Behaviour: server.creatures.death-effect-on-killer
#[test]
fn the_illuminated_drudges_curse_lasts_four_hours() {
    let p = Portal::open();
    let drudge = 0x4700_2340;
    let named = p.death_effects(&[drudge]);
    let states: Vec<u32> = named[&drudge].iter().map(|e| e.state).collect();
    let table = p.effects(&states);
    let lasting: Vec<f32> = states
        .iter()
        .filter_map(|s| table.get(*s))
        .filter(|d| d.lasts() && !matches!(d.kind, Kind::Quest { .. }))
        .map(|d| d.duration.at(1.0).expect("a duration"))
        .collect();
    assert_eq!(lasting, vec![14_400.0], "{states:08X?}");
}

/// A template that names nothing itself has what its class's code says: boots their armor, delay
/// and race; a weapon its damage, variance, speed and vigor; both their value.
/// Behaviour: server.items.class-properties
#[test]
fn a_template_with_no_properties_has_what_its_class_says() {
    let p = Portal::open();
    let boots = p.template(0x4700_0D69).props;
    assert_eq!(boots.int("Item_ArmorLevel"), Some(10));
    assert_eq!(boots.int("Item_CombatDelay"), Some(4));
    assert_eq!(boots.word("Usage_RequiredRace"), Some(1));
    assert_eq!(boots.int("Item_Value"), Some(10), "the armor classes' base");
    let starter = p.template(0x4700_051B).props;
    assert_eq!(starter.int("Weapon_Damage"), Some(9));
    assert!((starter.float("Weapon_Variance").expect("a variance") - 0.24).abs() < 1e-6);
    assert_eq!(starter.int("Weapon_Speed"), Some(70));
    assert_eq!(starter.int("Item_Value"), Some(1));
    let named = p.template(0x4700_14D0).props;
    assert_eq!(named.int("Weapon_Damage"), Some(240));
    assert_eq!(named.int("Item_Value"), Some(50));
    assert_eq!(
        p.template(0x4700_2FD2).props.int("Item_ArmorLevel"),
        None,
        "a person's class says none"
    );
}

/// A weapon whose template names no skill it needs has the one its class's start-up sets, beside
/// the race: a handblade Tumeroks alone wield with Handblades (731), a flail humans wield with
/// skill 148; the starting bow, whose class sets none, needs none.
/// Behaviour: server.items.class-properties
#[test]
fn a_weapon_with_no_skill_of_its_own_needs_the_one_its_class_sets() {
    let p = Portal::open();
    let handblade = p.template(0x4700_1E06).props;
    assert_eq!(handblade.word("Usage_RequiredSkill1"), Some(731));
    assert_eq!(handblade.word("Usage_RequiredRace"), Some(4));
    let flail = p.template(0x4700_1D9F).props;
    assert_eq!(flail.word("Usage_RequiredSkill1"), Some(148));
    assert_eq!(flail.word("Usage_RequiredRace"), Some(1));
    let bow = p.template(0x4700_051B).props;
    assert_eq!(bow.word("Usage_RequiredSkill1"), None, "none");
}

/// A chest whose template names nothing has the generator profile its class sets for its contents:
/// the Frozen Ravine's tyrant chest and Eeruk's three treasury chests their own hoards, a tier chest
/// its tier's.
/// Behaviour: server.items.class-properties
#[test]
fn a_chest_with_no_properties_has_the_contents_its_class_says() {
    let p = Portal::open();
    let profile = |t: u32| p.template(t).props.word("GeneratorProfile");
    assert_eq!(profile(0x4700_129F), Some(0x360), "the tyrant's chest");
    assert_eq!(profile(0x4700_1463), Some(0x362), "Eeruk's, human");
    assert_eq!(profile(0x4700_1464), Some(0x363), "Eeruk's, Lugian");
    assert_eq!(profile(0x4700_1465), Some(0x364), "Eeruk's, Tumerok");
    assert_eq!(profile(0x4700_0EDF), Some(858), "the first tier's");
}

/// A class's own value stands, though it be nothing and its base sets one; a class that sets none
/// takes its base's.
/// Behaviour: server.items.class-properties
#[test]
fn a_classs_value_is_its_own_though_it_be_nothing_else_its_bases() {
    let p = Portal::open();
    let lib = p.library();
    let of = |name: &str| {
        let package = lib.package_id(name).expect("a package");
        yalain_world_db::install::class_properties(&lib, package)
            .into_iter()
            .find(|(n, _)| *n == "Item_Value")
            .map(|(_, v)| v)
    };
    use yalain_content::Prop;
    assert_eq!(of("DrumTumerokStarter"), Some(Prop::Int(1)), "its own");
    assert_eq!(
        of("PotionTrainingHallHealing"),
        Some(Prop::Int(10)),
        "its base's"
    );
    assert_eq!(
        of("DoctrineDominion"),
        Some(Prop::Int(0)),
        "nothing, its own"
    );
}

/// Each glyph is named, though its entity says nothing and only its qualities record does, as each
/// key's answer asks of it; and so is a piece of treasure kept the same way.
/// Behaviour: server.places.a-keys-answer-names-it
#[test]
fn a_glyph_and_treasure_are_named_though_only_their_qualities_say() {
    let p = Portal::open();
    for t in 0x4700_10AC..=0x4700_10C1 {
        assert!(p.template(t).facts.name.is_some(), "{t:#x}");
    }
    assert_eq!(
        p.template(0x4700_10A2).facts.name.map(|n| n.0),
        Some(0xA860_7CEC)
    );
}

/// The install's items and portals for heroes alone read as such: a trophy, a sword, a suit of
/// armor and a blue portal; an ordinary item does not.
/// Behaviour: server.items.hero-only
#[test]
fn the_installs_items_and_portals_for_heroes_alone_read_as_for_heroes() {
    let p = Portal::open();
    for t in [0x4700_14CC, 0x4700_13F7, 0x4700_12F8, 0x4700_1B5B] {
        assert!(p.template(t).props.flag("Usage_HeroOnly"), "{t:#x}");
    }
    assert!(!p.template(0x4700_0845).props.flag("Usage_HeroOnly"));
}

/// A template whose least level is only its class's isn't one that sets it, as one whose entity says.
/// Behaviour: server.loot.treasure-own-properties-over-a-class
#[test]
fn only_a_templates_own_entity_sets_its_least_level() {
    let p = Portal::open();
    for t in [0x4700_1DA1, 0x4700_0E9C] {
        let template = p.template(t);
        assert!(template.props.int("Usage_MinLevel").is_some(), "{t:#x}");
        assert!(!template.props.sets_least_level(), "{t:#x}");
    }
    assert!(p.template(0x4700_2117).props.sets_least_level());
}

/// A corpse's armor and weapon of such templates are treasure of the creature's level: a least level
/// of its own, and numbers by it; made anew, any other keeps the least level its class says.
/// Behaviour: server.loot.treasure-own-properties-over-a-class
#[test]
fn a_corpses_armor_and_weapon_of_a_class_with_a_least_level_are_made_by_the_creatures_level() {
    use yalain_testkit::Harness;
    use yalain_world::things::Mode;
    let p = Portal::open();
    for t in [0x4700_1DA1, 0x4700_0E9C] {
        let template = p.template(t);
        let mut h = Harness::new();
        h.add_creatures(1);
        h.server
            .treasure
            .equipment
            .insert(template.description.package);
        h.server.catalog.insert(template.clone());
        for profile in &mut h.server.loot.profiles {
            profile.items = vec![(t, 1)];
            profile.counts = vec![0.0, 1.0];
        }
        let (_, me) = h.player_in_world("one", "Kestrel");
        h.run(20);
        let beetle = h
            .server
            .things
            .by_id
            .values()
            .find(|x| x.creature.as_ref().is_some_and(|c| c.mode != Mode::Dead))
            .map(|x| x.id)
            .expect("a beetle");
        let clock = h.clock();
        yalain_world::combat::hurt_creature(
            &mut h.server,
            &mut h.net,
            beetle,
            me,
            1_000_000,
            clock,
        );
        assert!(
            h.run_until(200, |h| h
                .server
                .things
                .by_id
                .values()
                .any(|x| x.template == t)),
            "{t:#x} dropped"
        );
        let own = h
            .server
            .things
            .by_id
            .values()
            .find(|x| x.template == t)
            .expect("in the corpse")
            .own;
        let least = own.min_level.expect("its own least level");
        assert!((2..=5).contains(&least), "{t:#x} at level 2: {least}");
        assert!(own.made.is_some(), "{t:#x} has numbers of its level");
        let plain = yalain_world::inventory::make_item(&mut h.server, t, 1, 0).expect("made");
        let thing = h.server.things.get(plain).expect("made");
        assert_eq!(thing.own.min_level, None);
        let view = yalain_world::requests::item_view(&h.server, thing);
        assert_eq!(
            i64::from(view.min_level),
            template.props.int("Usage_MinLevel").expect("the class's")
        );
    }
}

fn corpse_rot_of(p: &yalain_testkit::authored::Portal, template: u32) -> yalain_content::CorpseRot {
    yalain_content::CorpseRot::from_props(&p.template(template).props)
}

/// A creature, a pet and a talking creature's corpses take their classes' times, written in the
/// install's code; a template that sets its own takes those, and its class's for what it leaves out.
/// Behaviour: server.corpse.rot-times-from-the-install
#[test]
fn a_corpses_times_are_its_templates_over_its_classes() {
    let p = yalain_testkit::authored::Portal::open();
    let times = |r: yalain_content::CorpseRot| (r.untouched, r.items_left, r.empty);
    for ordinary in [0x4700_2AF6, 0x4700_083D, 0x4700_21BA] {
        let props = p.template(ordinary).props;
        assert_eq!(
            (
                props.float("NPC_BaseRotTime"),
                props.float("NPC_MaxAcceleratedRotTime"),
                props.float("NPC_MinAcceleratedRotTime"),
            ),
            (Some(180.0), Some(60.0), Some(15.0)),
            "{ordinary:08X}"
        );
        assert_eq!(times(corpse_rot_of(&p, ordinary)), (180.0, 60.0, 15.0));
    }
    for (template, want) in [
        (0x4700_3440, (180.0, 2.0, 1.0)),
        (0x4700_26C2, (180.0, 180.0, 180.0)),
        (0x4700_26C9, (180.0, 1790.0, 1790.0)),
        (0x4700_26DA, (15.0, 60.0, 15.0)),
    ] {
        assert_eq!(times(corpse_rot_of(&p, template)), want, "{template:08X}");
    }
}

/// The vital transfers read as the data defines them: the Vampiric Swarm's drain takes 10 health at
/// a spellcraft of 1 and 200 at 50 and gives its caster the whole of what it took; Give Life gives
/// 50 to 500 and costs its caster half of that.
/// Behaviour: server.effects.transfers-read-from-their-definitions
#[test]
fn the_vital_transfers_read_as_the_data_defines_them() {
    let p = Portal::open();
    let t = p.effects(&[0x7000_08C5, 0x7000_081D]);
    let drain = t.get(0x7000_08C5).expect("the swarm's drain");
    let Kind::VitalTransfer {
        flags,
        target,
        caster,
    } = &drain.kind
    else {
        panic!("{:?}", drain.kind)
    };
    assert_eq!(
        (
            flags & 0xF,
            target.at(1.0),
            target.at(50.0),
            caster.at(30.0)
        ),
        (0x5, Some(-10.0), Some(-200.0), Some(1.0))
    );
    let give = t.get(0x7000_081D).expect("Give Life");
    assert!(
        matches!(&give.kind, Kind::VitalTransfer { target, caster, .. }
            if target.at(50.0) == Some(500.0) && caster.at(1.0) == Some(-0.5)),
        "{:?}",
        give.kind
    );
    assert!(!drain.lasts());
}

/// The install's templates that say they never leave a corpse are read so, and none of them has
/// anything to leave: no loot profile and no fixed drop along its chain, so leaving no corpse loses
/// no item. A plain creature leaves one.
/// Behaviour: server.corpse.never-left-read-from-the-install
#[test]
fn templates_that_never_leave_a_corpse_are_read_so_and_have_nothing_to_leave() {
    use yalain_content::{CreatureStats, Props};
    let p = Portal::open();
    let name = |id: u32| {
        p.ctx
            .properties()
            .and_then(|l| l.names.name(id))
            .map(str::to_string)
    };
    let entity = |id: u32| -> Option<auberean_assets::entity::Entity> {
        auberean_assets::decode(id, &p.dat.read(id).ok()?, &p.ctx).ok()
    };
    let ids: Vec<u32> = p
        .dat
        .entries_in(0x4700_0000, 0x47FF_FFFF)
        .map(|e| e.id)
        .collect();
    let (mut never, mut creatures) = (0, 0);
    for id in ids {
        let props = Props::of(id, &entity, &name);
        if !props.flag("NPC_NeverLeaveCorpse") {
            continue;
        }
        never += 1;
        assert_eq!(props.word("NPC_DeathLootProfile"), None, "{id:08X}");
        assert!(
            !props.values.keys().any(|k| k.starts_with("NPC_TrophyDrop")),
            "{id:08X}"
        );
        if let Some(stats) = CreatureStats::from_props(&props) {
            creatures += 1;
            assert!(stats.never_leaves_corpse, "{id:08X}");
            assert!(stats.trophies.is_empty() && stats.loot_profile.is_none());
        }
    }
    assert_eq!((never, creatures), (42, 41));
    let plain = CreatureStats::from_props(&p.template(0x4700_2AF6).props).expect("a creature");
    assert!(!plain.never_leaves_corpse);
}

/// A creature template's combat rate of health regeneration reads as its data sets it: a big group
/// monster's 0.15 (the Weeping Bloodstone), a group monster's 0.1 (the Carnage Shreth); a template
/// that sets none has none (the Skeletal Remains).
/// Behaviour: server.regen.combat-rate-read-from-templates
#[test]
fn a_creature_templates_combat_regeneration_rate_reads_as_its_data_sets_it() {
    use yalain_content::CreatureStats;
    let p = Portal::open();
    let rate = |id: u32| {
        CreatureStats::from_props(&p.template(id).props)
            .expect("a creature")
            .combat_health_regen
    };
    assert_eq!(rate(0x4700_2253), Some(0.15));
    assert_eq!(rate(0x4700_2AF6), Some(0.1));
    assert_eq!(rate(0x4700_2B5E), None);
}

/// The install's armor effects give a player what 2017's records of them said, each counted once:
/// an Obelisk Ward's 6, Lumbering Might's 40 at a spellcraft of 30 and 79 at 43, and of the two
/// together, one class, the stronger.
/// Behaviour: server.combat.armor-from-each-source-once
#[test]
fn the_installs_armor_effects_count_on_a_player_as_recorded() {
    use yalain_testkit::authored::Portal;
    use yalain_world::effects::{self, Cast, On};
    const WARD: u32 = 0x6F00_1DFA;
    const LUMBERING: u32 = 0x7000_0922;
    let p = Portal::open();
    let armor = |states: &[(u32, f32)]| {
        let mut h = yalain_testkit::Harness::new();
        let (_, _) = h.player_in_world("one", "Elara");
        h.run(5);
        let list: Vec<u32> = states.iter().map(|x| x.0).collect();
        h.server.effect_table = p.effects(&list);
        let world = *h.server.players.keys().next().expect("in the world");
        let clock = h.clock();
        for (state, spellcraft) in states {
            assert!(effects::apply_on(
                &mut h.server,
                &mut h.net,
                On::Player(world),
                *state,
                Cast {
                    spellcraft: *spellcraft,
                    ..Cast::default()
                },
                clock,
            ));
        }
        yalain_world::combat::armor_on(&h.server, world)
    };
    assert!((armor(&[(WARD, 1.0)]) - 6.0).abs() < 0.01);
    assert!((armor(&[(LUMBERING, 30.0)]) - 40.0).abs() < 0.6);
    assert!((armor(&[(LUMBERING, 43.0)]) - 79.0).abs() < 1.0);
    // One class: the stronger of the two.
    assert!((armor(&[(WARD, 1.0), (LUMBERING, 30.0)]) - 40.0).abs() < 0.6);
}

/// The practice dummies that send back a share of each attack are the install's templates on a
/// practice dummy's NPC table (every level's begins with its name): nine, of levels 30 to 70, and
/// not the level-30 one on the plain drudges' table. The world's row for them names these.
/// Behaviour: server.creatures.practice-dummies-from-the-install
#[test]
fn the_practice_dummies_are_the_nine_on_their_npc_table() {
    let p = Portal::open();
    let dummy = |props: &yalain_content::Props| {
        props
            .text("AI_NPCTable")
            .is_some_and(|t| t.starts_with("NPCTable_WingChunDummy"))
    };
    let mut dummies: Vec<u32> = p
        .every_template_props()
        .iter()
        .filter(|(_, props)| dummy(props))
        .map(|(id, _)| *id)
        .collect();
    dummies.sort_unstable();
    assert_eq!(
        dummies,
        [
            0x4700_2DAB,
            0x4700_2DAE,
            0x4700_2DAF,
            0x4700_2DB1,
            0x4700_2DB2,
            0x4700_2DB3,
            0x4700_2DB4,
            0x4700_2DB5,
            0x4700_2DB6,
        ]
    );
    // As the catalog describes them too.
    assert!(dummy(&p.template(0x4700_2DAF).props));
    assert!(!dummy(&p.template(0x4700_2DB0).props));
}

/// The portal beacons' immunity and the imbuers' spell read as the data defines them: the immunity
/// takes every attack's harm and every effect's, whole, and sends none back; the spell put on a
/// weapon lasts 1,800 s and applies the dispel, which the world's rule names the immunity for; a
/// practice dummy's effect watches attacks alone.
/// Behaviour: server.effects.beacon-immunity-and-sledgehammer-read
#[test]
fn the_beacons_immunity_and_the_imbuers_spell_read_as_the_data_defines_them() {
    use yalain_world::effect_defs::{EffectRules, Kind};
    const SPELL: u32 = 0x6F00_1E04;
    const DISPEL: u32 = 0x6F00_1E05;
    const IMMUNITY: u32 = 0x6F00_1E06;
    const DUMMY: u32 = 0x7000_1C79;
    let p = Portal::open();
    let rules = EffectRules {
        dispels: std::collections::BTreeMap::from([(DISPEL, vec![IMMUNITY])]),
        ..EffectRules::default()
    };
    let t = p.effects_ruled(&[SPELL, IMMUNITY, DUMMY], &rules);
    let spell = t.get(SPELL).expect("the spell");
    assert_eq!(spell.kind, Kind::Applies(DISPEL));
    assert_eq!(spell.duration.at(1.0), Some(1800.0));
    assert!((t.chance(SPELL, 1.0) - 1.0).abs() < f32::EPSILON);
    assert_eq!(
        t.get(DISPEL).map(|d| &d.kind),
        Some(&Kind::Dispel(vec![IMMUNITY])),
        "read as what the spell applies"
    );
    assert!(t.get(DISPEL).is_some_and(|d| !d.lasts()));
    let Some(Kind::Watcher(w)) = t.get(IMMUNITY).map(|d| &d.kind) else {
        panic!("the immunity is a watcher");
    };
    assert!(w.watches && w.effects && w.shares);
    assert_eq!(
        (w.absorbs.chance, w.absorbs.amount.at(1.0)),
        (1.0, Some(1.0))
    );
    assert_eq!(w.sends_back.amount.at(1.0), None);
    let Some(Kind::Watcher(w)) = t.get(DUMMY).map(|d| &d.kind) else {
        panic!("the dummy's is a watcher");
    };
    assert!(w.watches && !w.effects);
    // With no rule the dispel does nothing.
    let bare = p.effects(&[SPELL]);
    assert_eq!(bare.get(DISPEL).map(|d| &d.kind), Some(&Kind::Other));
}

/// The effects that raise or lower what kills pay read as the data defines them, each change by its
/// own flags: the hour-long charge multiplies the hunter's kill experience by 1 at spellcraft 0 up
/// to 2 at 100 for 3,601 s, and the install's mana items name it for their use at spellcraft 25,
/// 50 and 100; the strongest mine boon multiplies by 1.1, in the charge's class; the luck of fate
/// adds a tenth to a half or takes a quarter; the bonus day's chain adds 2 and finds better items;
/// a weapon's inflation multiplies what a creature is worth by 1.03; and a player holding the
/// charge at 100 has a factor of exactly 2.
/// Behaviour: server.death.experience-boosts-read
#[test]
fn the_effects_that_change_what_kills_pay_read_as_the_data_defines_them() {
    use yalain_world::effects::{chained_float, DEATH_EXPERIENCE, KILL_EXPERIENCE};
    const CHARGE: u32 = 0x6F00_1C71;
    const BOON: u32 = 0x6F00_1B67;
    const FATE_UP: u32 = 0x6F00_20F5;
    const FATE_DOWN: u32 = 0x6F00_20F4;
    const BONUS_DAY: u32 = 0x7000_2015;
    const INFLATE: u32 = 0x6F00_263A;
    let p = Portal::open();
    let t = p.effects(&[CHARGE, BOON, FATE_UP, FATE_DOWN, BONUS_DAY, INFLATE]);
    let changes = |s: u32, sc: f32| t.get(s).expect("read").numeric_changes(sc);
    assert_eq!(changes(CHARGE, 0.0), [(KILL_EXPERIENCE, 0xA, 1.0)]);
    assert_eq!(changes(CHARGE, 100.0), [(KILL_EXPERIENCE, 0xA, 2.0)]);
    let charge = t.get(CHARGE).expect("the charge");
    assert_eq!(
        (charge.duration.at(100.0), charge.eq_class),
        (Some(3601.0), 4049)
    );
    let boon = changes(BOON, 1.0);
    assert_eq!((boon[0].0, boon[0].1 & 0x1C), (KILL_EXPERIENCE, 0x8));
    assert!((boon[0].2 - 1.1).abs() < 1e-6, "{boon:?}");
    assert_eq!(t.get(BOON).map(|d| d.eq_class), Some(4049));
    assert_eq!(changes(FATE_UP, 1.0)[0].1 & 0x1C, 0x4);
    assert_eq!(changes(FATE_DOWN, 1.0), [(KILL_EXPERIENCE, 0x5, -0.25)]);
    let day = changes(BONUS_DAY, 1.0);
    assert_eq!((day[0].0, day[0].1, day[0].2), (KILL_EXPERIENCE, 0x5, 2.0));
    assert_eq!((day[1].0, day[1].1 & 0x1C), (0x3_1B58, 0x4));
    let inflate = changes(INFLATE, 1.0);
    assert_eq!((inflate[0].0, inflate[0].1 & 0x1C), (DEATH_EXPERIENCE, 0x8));
    // The mana items' uses put the charge on, from the install alone.
    let uses = p.item_uses(&[0x4700_150D, 0x4700_150F, 0x4700_150B]);
    for (item, spellcraft) in [
        (0x4700_150D, 25.0),
        (0x4700_150F, 50.0),
        (0x4700_150B, 100.0),
    ] {
        assert!(
            uses[&item]
                .iter()
                .any(|u| u.state == CHARGE && (u.spellcraft - spellcraft).abs() < f32::EPSILON),
            "{item:08X}: {:?}",
            uses[&item]
        );
    }
    let held = yalain_world::state::EffectState {
        eid: 1,
        state: CHARGE,
        cast: 0.0,
        timeout: 3601.0,
        caster: 1,
        spellcraft: 100.0,
        pk: false,
        acting: 0,
        skill: 0,
        item: 0,
        flags: 0x42,
        categories: 1,
    };
    assert_eq!(
        chained_float(&t, &[held], KILL_EXPERIENCE, 1.0).to_bits(),
        2.0f32.to_bits()
    );
}

/// The effects marked to end at logout read so, and others not: both of Lumbering Might's, a Ley
/// Ataur potion's, a hero mount's and Leader of the Pack's pulsed attack speed are marked; Dash,
/// Aunmauri's Courage and Vengeance are not.
/// Behaviour: server.effects.ends-at-logout-read
#[test]
fn the_effects_that_end_at_logout_read_as_the_data_marks_them() {
    let marked = [
        0x7000_0922,
        0x7000_0924,
        0x6F00_19F2,
        0x6F00_1C4C,
        0x6F00_1157,
    ];
    let unmarked = [0x7000_07E4, 0x6F00_1DF7, 0x6F00_1DF9];
    let p = Portal::open();
    let all: Vec<u32> = marked.iter().chain(&unmarked).copied().collect();
    let t = p.effects(&all);
    let read = |states: &[u32]| -> Vec<Option<bool>> {
        states
            .iter()
            .map(|s| t.get(*s).map(|d| d.ends_at_logout))
            .collect()
    };
    assert_eq!(read(&marked), [Some(true); 5]);
    assert_eq!(read(&unmarked), [Some(false); 3]);
}

/// Records are told with their ends as 2017's were: Lumbering Might's armor, which has no end, held
/// until taken off and gone at logout (2017's flags, but for the bit of its skill's toggle, which
/// this server does not turn on); a Ley Ataur potion's timed and gone at logout; Dash's timed and
/// kept.
/// Behaviour: server.effects.ends-told
#[test]
fn lumbering_might_is_told_held_until_taken_off_and_a_potion_timed_both_gone_at_logout() {
    use yalain_world::effects::{self, record_flag, Cast};
    const LUMBERING_MIGHT_ARMOR: u32 = 0x7000_0922;
    const LEY_ATAUR: u32 = 0x6F00_19F2;
    const DASH: u32 = 0x7000_07E4;
    let p = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.effect_table = p.effects(&[LUMBERING_MIGHT_ARMOR, LEY_ATAUR, DASH]);
    let (_, me) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let cast = Cast {
        caster: me,
        spellcraft: 30.0,
        ..Cast::default()
    };
    for state in [LUMBERING_MIGHT_ARMOR, LEY_ATAUR, DASH] {
        let clock = h.clock();
        assert!(effects::apply(
            &mut h.server,
            &mut h.net,
            world,
            state,
            cast,
            clock
        ));
    }
    let told: Vec<(u32, u32)> = h.server.players[&world]
        .play
        .effects
        .iter()
        .map(|e| (e.state, e.flags))
        .collect();
    let (infinite, normal, logout, transient) = (
        record_flag::INFINITE,
        record_flag::NORMAL,
        record_flag::LOGOUT,
        record_flag::TRANSIENT,
    );
    assert_eq!(
        told,
        [
            (LUMBERING_MIGHT_ARMOR, infinite | logout | transient),
            (LEY_ATAUR, normal | logout | transient),
            (DASH, normal | transient),
        ]
    );
}

/// The Tyrant Warder Stone, its quest and Tyrant Ward, and the three effects every Tyrant's magic
/// puts on: Silence, Pacify and Clouded Eyes, which bar magic, melee and missile skills.
const TYRANT_STONE: u32 = 0x4700_1C8F;
const TYRANT_QUEST: u32 = 0x4000_02DF;
const TYRANT_WARD: u32 = 0x6F00_0E94;
const SILENCE: u32 = 0x7000_1F92;
const PACIFY: u32 = 0x7000_1F93;
const CLOUDED_EYES: u32 = 0x7000_1F94;
/// Tyrant Maul, a Tyrant's harm over time, of another class.
const TYRANT_MAUL: u32 = 0x6F00_18BC;

/// A world of one pack: the stone's quest, given for as long as its ward lasts, and the ward's rule.
fn tyrant_world() -> yalain_world_db::Files {
    let mut files = yalain_world_db::Files::new();
    files.insert(
        "world.toml".into(),
        "format_version = 1\nkey = \"w\"\ngame = \"ac2\"\nera = \"eor\"\npacks = [\"p\"]\n".into(),
    );
    files.insert(
        "p/pack.toml".into(),
        "format_version = 1\nname = \"p\"\nversion = \"0.1.0\"\ngame = \"ac2\"\nauthors = [\"a\"]\nlicense = \"CC0-1.0\"\ndescription = \"d\"\n".into(),
    );
    files.insert(
        "p/server/quests/400002DF.toml".into(),
        "[[quest]]\nid = 0x400002DF\nstate = 0x6F000C52\nduration = 3660.0\nvisible = false\nprov = { from = \"authored\" }\n"
            .into(),
    );
    files.insert(
        "p/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F000E94\nward = { classes = [93, 94, 95], chance = 1.0 }\nprov = { from = \"authored\" }\n"
            .into(),
    );
    files
}

/// A ward the data names nothing for reads as nothing but a record without a world's row (its own
/// data holds no list), and as the ward the row says with one; a world's rows are its wards alone,
/// so a ward they don't name reads as a record, and a world with no rows has no such ward at all.
/// Behaviour: server.effects.wards-without-rows
#[test]
fn a_ward_reads_as_its_worlds_row_says_and_without_rows_as_a_record() {
    let p = Portal::open();
    let states = [TYRANT_WARD, 0x6F00_266E, 0x6F00_2672];
    let none = p.effects_ruled(&states, &yalain_world::effect_defs::EffectRules::default());
    for s in states {
        assert_eq!(none.get(s).map(|d| &d.kind), Some(&Kind::Other), "{s:08X}");
    }
    let six = p.effects(&states);
    assert!(matches!(
        six.get(0x6F00_2672).map(|d| &d.kind),
        Some(Kind::Ward { classes, .. }) if classes == &[48, 1119, 5013]
    ));
    let t = p.compile(&tyrant_world());
    let rows = p.effects_ruled(&states, &t.effect_rules);
    match rows.get(TYRANT_WARD).map(|d| &d.kind) {
        Some(Kind::Ward {
            classes,
            effects,
            chance,
        }) => {
            assert_eq!(classes, &[93, 94, 95]);
            assert!(effects.is_empty());
            assert_eq!(chance.at(30.0), Some(1.0));
        }
        k => panic!("{k:?}"),
    }
    for s in [0x6F00_266E, 0x6F00_2672] {
        assert_eq!(rows.get(s).map(|d| &d.kind), Some(&Kind::Other), "{s:08X}");
    }
}

/// The Tyrant Warder Stone used gives its quest, whose giving puts Tyrant Ward on its user for an
/// hour; while it holds, the three effects of every Tyrant's magic that bar skills are kept off,
/// and a Tyrant's other harm still comes on.
/// Behaviour: server.effects.tyrant-ward
#[test]
fn the_tyrant_warder_stone_puts_on_a_ward_that_keeps_off_what_bars_skills() {
    use yalain_world::effects::{self, Cast};
    let p = Portal::open();
    let t = p.compile(&tyrant_world());
    let uses = p.item_uses(&[TYRANT_STONE]);
    let mut states: Vec<u32> = uses.values().flatten().map(|e| e.state).collect();
    states.extend(t.quests.effect_states());
    states.extend([SILENCE, PACIFY, CLOUDED_EYES, TYRANT_MAUL]);
    let mut h = yalain_testkit::Harness::new();
    h.server.catalog.insert(p.template(TYRANT_STONE));
    h.server.item_uses = uses;
    h.server.effect_table = p.effects_ruled(&states, &t.effect_rules);
    h.server.quests = t.quests.clone();
    for s in [SILENCE, PACIFY, CLOUDED_EYES] {
        let class = h.server.effect_table.get(s).map(|d| d.eq_class);
        assert!(matches!(class, Some(93..=95)), "{s:08X}: {class:?}");
    }
    let (b, me) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        auberean_protocol::queue::WEENIE,
        &auberean_protocol::ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    let world = *h.server.players.keys().next().expect("in the world");
    // Of the level the stone asks of its user, 50.
    {
        let pl = h.server.players.get_mut(&world).expect("the player");
        yalain_world::quals::set_int(&mut pl.qualities, yalain_world::examine::LEVEL, 50);
    }
    let item = yalain_world::inventory::give(&mut h.server, &mut h.net, world, TYRANT_STONE, 1)
        .expect("given");
    h.run(3);
    h.bots[b].send(
        true,
        auberean_protocol::queue::WEENIE,
        &yalain_testkit::play::server_call(0x8216_0016, &[yalain_testkit::play::use_of(item, me)]),
    );
    let end = h.now.0 + 20.0;
    while h.now.0 < end {
        h.step();
    }
    let held = |h: &yalain_testkit::Harness, s: u32| {
        h.server.players[&world]
            .play
            .effects
            .iter()
            .any(|e| e.state == s)
    };
    assert!(
        h.server.players[&world]
            .play
            .quests
            .iter()
            .any(|q| q.quest == TYRANT_QUEST),
        "the quest given: {:?}",
        h.server.unhandled.counts()
    );
    assert!(held(&h, TYRANT_WARD), "the ward on");
    let clock = h.clock();
    let cast = Cast {
        caster: 0x8130_0000_0000_0001,
        spellcraft: 50.0,
        ..Cast::default()
    };
    for s in [SILENCE, PACIFY, CLOUDED_EYES] {
        assert!(
            !effects::apply(&mut h.server, &mut h.net, world, s, cast, clock),
            "{s:08X} kept off"
        );
        assert!(!held(&h, s), "{s:08X}");
    }
    assert!(effects::apply(
        &mut h.server,
        &mut h.net,
        world,
        TYRANT_MAUL,
        cast,
        clock
    ));
    assert!(held(&h, TYRANT_MAUL));
}

const TESARA_SISTERS: u32 = 0x4700_1C81;
const SANGOG_BROTHERS: u32 = 0x4700_1C7F;

/// A world of one pack: what each of the four pet effects the sisters' and brothers' items name
/// makes.
fn summons_world() -> yalain_world_db::Files {
    let mut files = yalain_world_db::Files::new();
    files.insert(
        "world.toml".into(),
        "format_version = 1\nkey = \"w\"\ngame = \"ac2\"\nera = \"eor\"\npacks = [\"p\"]\n".into(),
    );
    files.insert(
        "p/pack.toml".into(),
        "format_version = 1\nname = \"p\"\nversion = \"0.1.0\"\ngame = \"ac2\"\nauthors = [\"a\"]\nlicense = \"CC0-1.0\"\ndescription = \"d\"\n".into(),
    );
    let pets: String = [
        (0x6F00_25F8u32, 0x4700_3471u32),
        (0x6F00_25FB, 0x4700_3473),
        (0x6F00_25FC, 0x4700_346D),
        (0x6F00_25FD, 0x4700_346F),
    ]
    .iter()
    .map(|(e, t)| {
        format!("[[pet]]\neffect = 0x{e:08X}\ntemplate = 0x{t:08X}\nflags = 1096\nprov = {{ from = \"authored\" }}\n\n")
    })
    .collect();
    files.insert("p/server/pets.toml".into(), pets);
    files
}

/// The Tesara Sisters' and the Sangog Brothers' items each name two of the install's pet effects,
/// and with a world's rows for them a use makes both, its own two creatures, at the item's
/// spellcraft, and is used up.
/// Behaviour: server.pets.every-pet-an-items-use-makes
#[test]
fn the_sisters_and_the_brothers_each_make_their_two_and_are_used_up() {
    let p = Portal::open();
    let t = p.compile(&summons_world());
    let items = [TESARA_SISTERS, SANGOG_BROTHERS];
    let uses = p.item_uses(&items);
    let states: Vec<u32> = uses.values().flatten().map(|e| e.state).collect();
    let mut h = yalain_testkit::Harness::new();
    let mut templates = vec![TESARA_SISTERS, SANGOG_BROTHERS];
    templates.extend(t.pet_kinds.values().map(|k| k.template));
    for id in templates {
        h.server.catalog.insert(p.template(id));
    }
    h.server.item_uses = uses;
    h.server.effect_table = p.effects(&states);
    h.server
        .pets
        .read_rows(t.pet_kinds.values().cloned(), std::iter::empty());
    let (b, me) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        auberean_protocol::queue::WEENIE,
        &auberean_protocol::ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    let world = *h.server.players.keys().next().expect("in the world");
    {
        let pl = h.server.players.get_mut(&world).expect("the player");
        yalain_world::quals::set_int(&mut pl.qualities, yalain_world::examine::LEVEL, 60);
    }
    let mut made = Vec::new();
    for (item, two) in [
        (TESARA_SISTERS, [0x4700_3473, 0x4700_3471]),
        (SANGOG_BROTHERS, [0x4700_346F, 0x4700_346D]),
    ] {
        let id = yalain_world::inventory::give(&mut h.server, &mut h.net, world, item, 1)
            .expect("given");
        h.run(3);
        let before = h.server.pets.of(me);
        h.bots[b].send(
            true,
            auberean_protocol::queue::WEENIE,
            &yalain_testkit::play::server_call(
                0x8216_0016,
                &[yalain_testkit::play::use_of(id, me)],
            ),
        );
        h.run(20);
        let new: Vec<(u32, Option<i32>)> = h
            .server
            .pets
            .of(me)
            .into_iter()
            .filter(|p| !before.contains(p))
            .filter_map(|p| h.server.things.get(p))
            .map(|t| (t.template, t.creature.as_ref().map(|c| c.stats.level)))
            .collect();
        assert_eq!(
            new,
            vec![(two[0], Some(50)), (two[1], Some(50))],
            "{item:08X}: {:?}",
            h.server.unhandled.counts()
        );
        assert!(
            !h.server.players[&world]
                .play
                .items
                .iter()
                .any(|i| i.id == id),
            "{item:08X} used up"
        );
        made.extend(new);
    }
    assert_eq!(made.len(), 4);
}

/// The Arcane Lore a treasure item takes reads from the game's own table: item levels 50 to 150,
/// none at 50, 17 at 51, 412 at 100, 887 at 150, rising at every level, 42,920 in all; between its
/// levels in proportion, cut to a whole number.
/// Behaviour: server.loot.treasure-own-properties-by-level
#[test]
fn the_arcane_lore_of_an_item_level_reads_from_the_games_table() {
    use yalain_world::treasure::lore_at;
    let t = Portal::open().lore_table();
    assert_eq!((t.first, t.values.len()), (50, 101));
    assert_eq!(
        (t.values[0], t.values[1], t.values[50], t.values[100]),
        (0, 17, 412, 887)
    );
    assert!(t.values.windows(2).all(|w| w[1] > w[0]), "rising");
    assert_eq!(t.values.iter().sum::<u32>(), 42_920);
    assert_eq!(lore_at(&t, 50.0), None);
    assert_eq!(lore_at(&t, 50.5), Some(8));
    assert_eq!(lore_at(&t, 51.0), Some(17));
    assert_eq!(lore_at(&t, 150.0), Some(887));
}

/// Treasure equipment from a dropper of base 60 takes an Arcane Lore by the server's table: an item
/// level from 54 to 59, so a lore from the table's 54 to its 59.
/// Behaviour: server.loot.treasure-own-properties-by-level
#[test]
fn treasure_equipment_takes_its_arcane_lore_by_the_servers_table() {
    use yalain_world::treasure::{endow, lore_at};
    let p = Portal::open();
    let template = p.template(0x4700_1DA1);
    let mut h = yalain_testkit::Harness::new();
    h.server
        .treasure
        .equipment
        .insert(template.description.package);
    h.server.catalog.insert(template);
    h.server.treasure.lore = p.lore_table();
    let (least, most) = (
        lore_at(&h.server.treasure.lore, 54.0).expect("above 50"),
        lore_at(&h.server.treasure.lore, 59.0).expect("above 50"),
    );
    assert_eq!((least, most), (41, 82));
    for _ in 0..50 {
        let item =
            yalain_world::inventory::make_item(&mut h.server, 0x4700_1DA1, 1, 0).expect("made");
        endow(&mut h.server, item, 60, None);
        let lore = h.server.things.get(item).expect("made").own.arcane_lore;
        assert!(
            lore.is_some_and(|l| (least..=most).contains(&l)),
            "{lore:?}"
        );
    }
}

/// A fixed, seeded set of drops (weapons, clothing and armor, shields, jewelry and potions of the
/// install, and templates that draw a look, each at twenty dropper levels with and without a loot
/// quality) draws the same least levels, Arcane Lore, looks, numbers, words, names, enchantments
/// and potion effects as it did when its digest was recorded.
/// Behaviour: server.loot.treasure-tables-draw-as-recorded
#[test]
fn a_seeded_set_of_drops_draws_what_it_drew_when_its_digest_was_recorded() {
    use yalain_testkit::treasure_drops::seeded_drops;
    let p = Portal::open();
    seeded_drops(&p, yalain_world::treasure::TreasureTables::retail_2017()).hold_recorded();
}
/// The Massive Destrucflux and the creature its use makes: an effect no install holds, a world's
/// row for it on the terms of the install's other rare summons.
const MASSIVE_DESTRUCFLUX: u32 = 0x4700_1C75;
const DESTRUCFLUX_FLAME: u32 = 0x4700_3466;

/// A world of one pack: the Massive Destrucflux's flame, made where it is used, using its Inferno
/// alone, gone at its first strike and leaving nothing.
fn destrucflux_world() -> yalain_world_db::Files {
    let mut files = yalain_world_db::Files::new();
    files.insert(
        "world.toml".into(),
        "format_version = 1\nkey = \"w\"\ngame = \"ac2\"\nera = \"eor\"\npacks = [\"p\"]\n".into(),
    );
    files.insert(
        "p/pack.toml".into(),
        "format_version = 1\nname = \"p\"\nversion = \"0.1.0\"\ngame = \"ac2\"\nauthors = [\"a\"]\nlicense = \"CC0-1.0\"\ndescription = \"d\"\n".into(),
    );
    files.insert(
        "p/server/pets.toml".into(),
        "[[pet]]\neffect = 0x47001C75\ntemplate = 0x47003466\nflags = 32\nstays = true\nends_on_strike = true\nno_corpse = true\nlands = 1.0\nattacks = [{ skill = 0x4EC, weight = 1 }]\nhire = { class = 0x4000000, seconds = 10.0, level = 50.0 }\nitem_effects = [\"Eff_DestrucfluxMassive_SummonFire\"]\nprov = { from = \"authored\" }\n".into(),
    );
    files
}

/// The Massive Destrucflux used among three creatures, two within its flame's reach on either side
/// and one beyond: its flame is made where its user stands, its skill falls on both within its
/// hook's 20 m and not on the one beyond, nor on its user, and it is gone at its strike; the item is
/// used up.
/// Behaviour: server.pets.destrucflux
#[test]
fn the_massive_destrucflux_burns_creatures_within_its_reach_and_is_gone() {
    use auberean_protocol::{queue, ClientMessage};
    use yalain_testkit::{Harness, TEST_CREATURE};
    use yalain_world::player::quality;
    let p = Portal::open();
    let t = p.compile(&destrucflux_world());
    let skills = p.skills();
    let states: Vec<u32> = skills
        .skills
        .values()
        .filter_map(|d| d.usage.as_ref())
        .flat_map(|u| u.user_effects.iter().chain(&u.target_effects).copied())
        .collect();
    let mut h = Harness::new();
    h.add_creatures(3);
    for id in [MASSIVE_DESTRUCFLUX, DESTRUCFLUX_FLAME] {
        h.server.catalog.insert(p.template(id));
    }
    h.server.skill_table = skills;
    h.server.effect_table = p.effects(&states);
    h.server
        .pets
        .read_rows(t.pet_kinds.values().cloned(), std::iter::empty());
    let (b, me) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        queue::WEENIE,
        &ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    let world = *h.server.players.keys().next().expect("in the world");
    {
        let pl = h.server.players.get_mut(&world).expect("the player");
        yalain_world::quals::set_int(&mut pl.qualities, yalain_world::examine::LEVEL, 60);
    }
    let at = h.server.players[&world].position;
    let beetles: Vec<u64> = h
        .server
        .things
        .by_id
        .values()
        .filter(|t| t.template == TEST_CREATURE && t.alive())
        .map(|t| t.id)
        .collect();
    let [near, also, far] = beetles[..] else {
        panic!("three creatures: {beetles:?}")
    };
    for (id, east) in [(near, 8.0), (also, -15.0), (far, 40.0)] {
        if let Some(t) = h.server.things.get_mut(id) {
            if let Some(c) = t.creature.as_mut() {
                c.stats.movement.perception = 0.0;
                c.stats.movement.wanders = false;
                c.wander_to = None;
            }
            let mut place = at;
            place.origin[0] += east;
            t.at = Some(place);
            if let Some(c) = t.creature.as_mut() {
                c.home = place;
            }
            t.max_health = 1_000_000;
            t.health = 1_000_000;
        }
    }
    let item =
        yalain_world::inventory::give(&mut h.server, &mut h.net, world, MASSIVE_DESTRUCFLUX, 1)
            .expect("given");
    h.run(3);
    let vital = |h: &Harness| {
        yalain_world::quals::int(&h.server.players[&world].qualities, quality::HEALTH)
    };
    let health_before = vital(&h);
    h.bots[b].send(
        true,
        queue::WEENIE,
        &yalain_testkit::play::server_call(0x8216_0016, &[yalain_testkit::play::use_of(item, me)]),
    );
    h.run(3);
    let flame = h.server.pets.of(me);
    assert_eq!(flame.len(), 1, "made: {:?}", h.server.unhandled.counts());
    assert_eq!(
        h.server.things.get(flame[0]).map(|t| t.template),
        Some(DESTRUCFLUX_FLAME)
    );
    assert!(
        !h.server.players[&world]
            .play
            .items
            .iter()
            .any(|i| i.id == item),
        "used up"
    );
    // Looked at as its strike lands, before the creatures it reached can go home and mend.
    for _ in 0..100 {
        if h.server.pets.of(me).is_empty() {
            break;
        }
        h.step_by(0.05);
    }
    let health = |h: &Harness, id: u64| h.server.things.get(id).map_or(0, |t| t.health);
    assert!(health(&h, near) < 1_000_000, "the near one burned");
    assert!(
        health(&h, also) < 1_000_000,
        "and the other within its reach"
    );
    assert_eq!(health(&h, far), 1_000_000, "the far one not");
    assert_eq!(vital(&h), health_before, "its user not");
    assert!(h.server.pets.of(me).is_empty(), "gone at its strike");
}

const CRYSTALABRA: u32 = 0x4700_1C6D;
const CRYSTALABRA_QUEST: u32 = 0x4000_0312;

/// A world of one pack: the Crystalabra's quest, ending a second after its giving, and its cure's
/// rule.
fn crystalabra_world() -> yalain_world_db::Files {
    let mut files = tyrant_world();
    files.remove("p/server/quests/400002DF.toml");
    files.insert(
        "p/server/quests/40000312.toml".into(),
        "[[quest]]\nid = 0x40000312\nstate = 0x6F000786\nduration = 1.0\nvisible = false\nprov = { from = \"authored\" }\n"
            .into(),
    );
    files.insert(
        "p/server/effects.toml".into(),
        "[[effect_rule]]\neffect = 0x6F000DCC\nvitae_restore = { points = 2.0, fellows = true }\nprov = { from = \"authored\" }\n"
            .into(),
    );
    files
}

/// The Crystalabra used gives its quest, whose giving gives two points of vitae back to its user
/// and its user's fellow, with the cure's own appearance, and the item is used up; its quest over a
/// second later, another Crystalabra gives them again. Without a world's rule its cure is nothing
/// but a record (its own data says nothing of vitae).
/// Behaviour: server.effects.vitae-restore-crystalabra
#[test]
fn the_crystalabra_gives_its_user_and_fellows_two_points_of_vitae() {
    use yalain_world::death::vitae_q::VITAE;
    use yalain_world::fellowship::{Fellow, Fellowship, Vitals};
    let p = Portal::open();
    let bare = p.effects_ruled(
        &[yalain_testkit::CRYSTALABRA_CURE],
        &yalain_world::effect_defs::EffectRules::default(),
    );
    assert_eq!(
        bare.get(yalain_testkit::CRYSTALABRA_CURE).map(|d| &d.kind),
        Some(&Kind::Other),
        "nothing without a rule"
    );
    let t = p.compile(&crystalabra_world());
    let uses = p.item_uses(&[CRYSTALABRA]);
    let mut states: Vec<u32> = uses.values().flatten().map(|e| e.state).collect();
    states.extend(t.quests.effect_states());
    let mut h = yalain_testkit::Harness::new();
    h.server.catalog.insert(p.template(CRYSTALABRA));
    h.server.item_uses = uses;
    h.server.effect_table = p.effects_ruled(&states, &t.effect_rules);
    h.server.quests = t.quests.clone();
    let cure = h
        .server
        .effect_table
        .get(yalain_testkit::CRYSTALABRA_CURE)
        .expect("the quest's giving puts on the cure");
    assert!(
        matches!(cure.kind, Kind::VitaeRestore(_)),
        "{:?}",
        cure.kind
    );
    let fx = cure.fx;
    let (b, me) = h.player_in_world("one", "Elara");
    let (_, you) = h.player_in_world("two", "Bran");
    for b in [0, 1] {
        h.bots[b].send(
            true,
            auberean_protocol::queue::WEENIE,
            &auberean_protocol::ClientMessage::SceneRenderingComplete(
                auberean_protocol::login::Empty,
            ),
        );
    }
    h.run(5);
    h.server.fellowships.list.push(Fellowship {
        name: "Seekers".into(),
        leader: me,
        flags: 0,
        room: 1,
        fellows: [me, you]
            .iter()
            .map(|&id| Fellow {
                id,
                joined: 0.0,
                sent: Vitals::default(),
                next_check: f64::INFINITY,
            })
            .collect(),
        last_claimant: 0,
    });
    let world_of = |h: &yalain_testkit::Harness, who: u64| {
        *h.server
            .players
            .iter()
            .find(|(_, p)| p.character == who)
            .expect("in the world")
            .0
    };
    let (world, fellow) = (world_of(&h, me), world_of(&h, you));
    // Of the level the item asks of its user, 45.
    for (w, v) in [(world, 80.0), (fellow, 90.0)] {
        let pl = h.server.players.get_mut(&w).expect("the player");
        yalain_world::quals::set_int(&mut pl.qualities, yalain_world::examine::LEVEL, 50);
        yalain_world::quals::set_float(&mut pl.qualities, VITAE, v);
    }
    let vitae = |h: &yalain_testkit::Harness, w| {
        yalain_world::quals::float(&h.server.players[&w].qualities, VITAE).expect("vitae")
    };
    let use_one = |h: &mut yalain_testkit::Harness| {
        let item = yalain_world::inventory::give(&mut h.server, &mut h.net, world, CRYSTALABRA, 1)
            .expect("given");
        h.run(3);
        let from = h.bots[b].inbox.len();
        h.bots[b].send(
            true,
            auberean_protocol::queue::WEENIE,
            &yalain_testkit::play::server_call(
                0x8216_0016,
                &[yalain_testkit::play::use_of(item, me)],
            ),
        );
        let end = h.now.0 + 5.0;
        while h.now.0 < end {
            h.step();
        }
        let shown = h.world_messages(b, from).iter().any(|m| {
            matches!(m, auberean_protocol::ServerMessage::DoFx(e) if e.sender.id == me && e.action.fx == fx)
        });
        let kept = h.server.players[&world]
            .play
            .items
            .iter()
            .any(|i| i.id == item);
        (shown, kept)
    };
    let (shown, kept) = use_one(&mut h);
    assert!(
        h.server.players[&world]
            .play
            .quests
            .iter()
            .any(|q| q.quest == CRYSTALABRA_QUEST),
        "the quest given: {:?}",
        h.server.unhandled.counts()
    );
    assert!(
        (vitae(&h, world) - 82.0).abs() < 1e-3,
        "{}",
        vitae(&h, world)
    );
    assert!(
        (vitae(&h, fellow) - 92.0).abs() < 1e-3,
        "{}",
        vitae(&h, fellow)
    );
    assert!(shown, "the cure's appearance");
    assert!(!kept, "used up");
    let _ = use_one(&mut h);
    assert!(
        (vitae(&h, world) - 84.0).abs() < 1e-3,
        "again: {}",
        vitae(&h, world)
    );
    assert!(
        (vitae(&h, fellow) - 94.0).abs() < 1e-3,
        "{}",
        vitae(&h, fellow)
    );
}

mod world_recipes {
    //! The recipes a world defines, made from the September 2013 data's own: what they take, make
    //! and use up, their records, and making them.

    use auberean_protocol::{queue, ServerMessage};
    use auberean_script::args::Arg;
    use auberean_script::graph::Graph;
    use auberean_script::library::Elem;
    use auberean_script::native_object::{Item, NativeObject};
    use yalain_content::crafts::{Recipe, RecipeIngredient};
    use yalain_testkit::authored::Portal;
    use yalain_testkit::play::server_call;
    use yalain_testkit::Harness;
    use yalain_world::calls::{self, Value};
    use yalain_world::craft::{error, function, Action, Crafting};

    /// An install quest recipe of three slots, one item each: the seal fragments fused.
    const FUSE: u32 = 0x6F00_02BE;
    /// Its craft skill (the quest recipes) and its category.
    const QUEST_RECIPES: u32 = 0x6F00_06A0;
    const FUSE_CATEGORY: u32 = 690;
    /// Templates the rows take and make, none of them any install recipe's.
    const GEAR: u32 = 0x4700_1600;
    const PUMP: u32 = 0x4700_1609;
    const COG: u32 = 0x4700_1608;
    const JOINT: u32 = 0x4700_161B;
    const ROD: u32 = 0x4700_161A;
    const UNIT: u32 = 0x4700_1605;
    const SYSTEM: u32 = 0x4700_1601;
    const DEVICE: u32 = 0x4700_1606;
    /// String references a row names: a template's name, and another for its slot.
    const NAME: (u32, u32) = (0x00DD_730E, 0x2500_2007);
    const SLOT_NAME: (u32, u32) = (0x2FF0_3B27, 0x2500_2007);

    /// The rows' ids, which no record of the install holds.
    const THREE: u32 = 0x6F7E_0001;
    const TWO: u32 = 0x6F7E_0002;
    const FOUR: u32 = 0x6F7E_0003;
    const NO_LIKE: u32 = 0x6F7E_0004;

    fn slot(items: &[u32], count: u32) -> RecipeIngredient {
        RecipeIngredient {
            items: items.to_vec(),
            count,
            name: None,
        }
    }

    fn row(recipe: u32, ingredients: Vec<RecipeIngredient>, product: u32) -> Recipe {
        Recipe {
            recipe,
            like: FUSE,
            name: NAME,
            description: None,
            ingredients,
            product,
            count: 1,
            skill: None,
            category: None,
        }
    }

    /// The test world's crafting with these rows, made as a start makes them: the rows not made.
    fn with_rows(p: &Portal, rows: Vec<Recipe>) -> (Crafting, Vec<(u32, String)>) {
        let mut c = p.crafting(&[], &[FUSE]);
        let mut crafts = yalain_testkit::test_crafts();
        crafts.recipes = rows.into_iter().map(|r| (r.recipe, r)).collect();
        c.take_world_crafts(&crafts);
        let refused = p.world_recipes(&mut c);
        (c, refused)
    }

    /// What a recipe's outcomes do, each outcome's actions in order: made (template, count), used
    /// up (slot, count), or anything else by its kind.
    fn outcomes(c: &Crafting, recipe: u32) -> Vec<Vec<String>> {
        c.recipes[&recipe]
            .checks
            .iter()
            .flat_map(|ch| &ch.outcomes)
            .map(|o| {
                o.actions
                    .iter()
                    .map(|a| match a {
                        Action::Produce {
                            template, quantity, ..
                        } => format!("make {template:08X} x{quantity}"),
                        Action::Destroy {
                            ordinal, quantity, ..
                        } => format!("use {ordinal} x{quantity}"),
                        Action::Other => "other".into(),
                        other => format!("{other:?}"),
                    })
                    .collect()
            })
            .collect()
    }

    /// A row's recipe is the install recipe it names with its own slots and product: the fragments'
    /// fusing made over takes the row's three parts, two systems or four slots (one of two
    /// templates, one of three items), one slot each as the row lists them, makes the row's product
    /// and uses up each slot, its craft skill the install recipe's, its category the row's where it
    /// names one; the install recipe's quest effect and line are gone. Its record reads back to the
    /// same recipe and carries the row's name and the slot's. A row whose id the install holds, or
    /// whose recipe to make it from does not exist, is not made.
    /// Behaviour: server.craft.world-recipes-made
    #[test]
    fn a_world_recipe_is_the_install_recipe_it_names_with_its_rows_slots_and_product() {
        use yalain_world::start::Nav;
        let p = Portal::open();
        let mut two = row(TWO, vec![slot(&[SYSTEM], 1), slot(&[UNIT], 1)], DEVICE);
        two.category = Some(605);
        let mut four = row(
            FOUR,
            vec![
                slot(&[GEAR, PUMP], 1),
                slot(&[COG], 3),
                slot(&[JOINT], 1),
                slot(&[ROD], 1),
            ],
            SYSTEM,
        );
        four.ingredients[0].name = Some(SLOT_NAME);
        four.count = 2;
        let mut no_like = row(NO_LIKE, vec![slot(&[GEAR], 1)], SYSTEM);
        no_like.like = 0x6F7E_FFFF;
        let held = row(FUSE + 1, vec![slot(&[GEAR], 1)], SYSTEM);
        let (c, refused) = with_rows(
            &p,
            vec![
                row(
                    THREE,
                    vec![slot(&[GEAR], 1), slot(&[PUMP], 1), slot(&[COG], 1)],
                    SYSTEM,
                ),
                two,
                four,
                no_like,
                held,
            ],
        );
        let refused: Vec<u32> = refused.into_iter().map(|(id, _)| id).collect();
        assert_eq!(refused, [FUSE + 1, NO_LIKE]);
        assert!(!c.recipes.contains_key(&NO_LIKE));
        let fuse = &c.recipes[&FUSE];
        for (id, slots, category) in [
            (
                THREE,
                vec![(vec![GEAR], 1), (vec![PUMP], 1), (vec![COG], 1)],
                FUSE_CATEGORY,
            ),
            (TWO, vec![(vec![SYSTEM], 1), (vec![UNIT], 1)], 605),
            (
                FOUR,
                vec![
                    (vec![GEAR, PUMP], 1),
                    (vec![COG], 3),
                    (vec![JOINT], 1),
                    (vec![ROD], 1),
                ],
                FUSE_CATEGORY,
            ),
        ] {
            let r = &c.recipes[&id];
            assert_eq!(r.skill, QUEST_RECIPES);
            assert_eq!(r.category, category, "{id:08X}");
            assert_eq!(
                (r.animation, r.cycles, r.difficulty, r.cost),
                (fuse.animation, fuse.cycles, fuse.difficulty, fuse.cost)
            );
            let got: Vec<(u32, Vec<u32>, u32)> = r
                .ingredients
                .iter()
                .map(|i| {
                    let mut items = i.items.clone();
                    items.sort_unstable();
                    (i.ordinal, items, i.quantity)
                })
                .collect();
            let want: Vec<(u32, Vec<u32>, u32)> = (1..)
                .zip(&slots)
                .map(|(o, (items, n))| {
                    let mut items = items.clone();
                    items.sort_unstable();
                    (o, items, *n)
                })
                .collect();
            assert_eq!(got, want, "{id:08X}");
            assert!(r.ingredients.iter().all(|i| i.classes.is_empty()));
            let product = if id == TWO { DEVICE } else { SYSTEM };
            let made = if id == FOUR { 2 } else { 1 };
            let mut want = vec![format!("make {product:08X} x{made}"), "other".into()];
            want.extend((1..).zip(&slots).map(|(o, (_, n))| format!("use {o} x{n}")));
            assert_eq!(outcomes(&c, id), [want], "{id:08X}");
        }
        // The install recipe itself is as it was: its quest effect and line are its own.
        assert!(outcomes(&c, FUSE)[0]
            .iter()
            .any(|a| a.starts_with("Effect")));
        assert!(outcomes(&c, FUSE)[0].iter().any(|a| a.starts_with("Text")));
        // The records: each a saved state the library reads whole, the same recipe again, holding
        // nothing of the actions left out.
        let lib = p.library();
        for id in [THREE, TWO, FOUR] {
            let st: auberean_assets::script::ScriptState =
                auberean_assets::decode(id, &c.records[&id], &auberean_assets::Context::empty())
                    .expect("a saved state's record");
            assert_eq!(lib.package_name(st.package), "Recipe");
            let g = Graph::decode(&st.graph, &lib).expect("the graph reads whole");
            // Nothing of the actions left out stays in the record, reached or not.
            let kinds: Vec<String> = g
                .entries
                .iter()
                .filter_map(|e| match &e.body {
                    auberean_script::graph::Body::Object(o) => {
                        Some(lib.package_name(o.package_id()))
                    }
                    _ => None,
                })
                .collect();
            for gone in ["PlayerEffectRecipeAction", "TextRecipeAction"] {
                assert!(!kinds.iter().any(|k| k == gone), "{id:08X}: {gone}");
            }
            let again = yalain_world::craft::RecipeDef::from_state(id, &lib, &g).expect("a recipe");
            let r = &c.recipes[&id];
            assert_eq!(
                (
                    &again.ingredients,
                    &again.checks,
                    again.skill,
                    again.category
                ),
                (&r.ingredients, &r.checks, r.skill, r.category)
            );
            let nav = Nav::new(&lib, &g);
            let root = nav.object(g.root().expect("a root")).expect("the root");
            let text = |o, name: &str| match nav.native(nav.field(o, name).expect(name)) {
                Ok(NativeObject::TextInfo(t)) => (t.string_id, t.table, t.literal.is_none()),
                other => panic!("{name}: {other:?}"),
            };
            assert_eq!(text(root, "m_siName"), (NAME.0, NAME.1, true));
            assert_eq!(text(root, "m_siDesc"), (0, 0, true));
            let slots = nav.list(root, "m_ingredients").expect("the slots");
            let first = if id == FOUR { SLOT_NAME } else { (0, 0) };
            assert_eq!(text(slots[0], "m_siDesc"), (first.0, first.1, true));
            assert_eq!(
                nav.field(root, "m_maxNumIngredients").expect("its most"),
                u32::try_from(r.ingredients.len()).expect("few")
            );
        }
    }

    fn calls_of(h: &Harness, b: usize, from: usize) -> Vec<(u32, Vec<Value>)> {
        h.world_messages(b, from)
            .iter()
            .filter_map(|m| match m {
                ServerMessage::PlayerCall(c) => Some((
                    c.function.0,
                    c.args
                        .as_ref()
                        .and_then(|a| calls::values(&a.0).ok())
                        .unwrap_or_default(),
                )),
                _ => None,
            })
            .collect()
    }

    fn add_ingredient(h: &mut Harness, b: usize, recipe: u32, slot: u32, item: u64) -> u32 {
        let from = h.bots[b].inbox.len();
        h.bots[b].send(
            true,
            queue::WEENIE,
            &server_call(
                function::ADD_INGREDIENT,
                &[
                    Arg::Int(0),
                    Arg::LongInt(item),
                    Arg::Int(slot),
                    Arg::Int(recipe),
                ],
            ),
        );
        h.run(4);
        let got = calls_of(h, b, from);
        let (_, v) = got
            .iter()
            .find(|(f, _)| *f == function::INGREDIENT_ADDED)
            .expect("answered");
        match v[0] {
            Value::Int(e) => e,
            ref other => panic!("an error, not {other:?}"),
        }
    }

    /// Ask to make a recipe with items by slot; what the answer said (its error).
    fn execute(h: &mut Harness, b: usize, recipe: u32, slots: &[(u32, u64)]) -> u32 {
        let mut g = yalain_world::graph::Builder::new();
        let entries: Vec<(Item, Item)> = slots
            .iter()
            .map(|(s, i)| (Item::Word(*s), Item::Long(*i)))
            .collect();
        g.native(
            8,
            yalain_world::graph::hash(Elem::Word, Elem::Long, 0, &entries),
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
                    Arg::Int(recipe),
                ],
            ),
        );
        let t = h.now.0 + 8.0;
        while h.now.0 < t {
            h.step();
        }
        let got = calls_of(h, b, from);
        let (_, v) = got
            .iter()
            .find(|(f, _)| *f == function::EXECUTED)
            .expect("answered");
        match v[1] {
            Value::Int(e) => e,
            ref other => panic!("an error, not {other:?}"),
        }
    }

    /// A world recipe is made as an install recipe is: unknown to a player who hasn't learned it,
    /// it is refused as the install's is; learned from a quest step that teaches it by name, a part
    /// not its slot's is refused as one in the install recipe's slot is, its parts go in, and
    /// making it makes the row's product and uses up its parts.
    /// Behaviour: server.craft.world-recipes-craft
    #[test]
    fn a_world_recipe_learned_from_a_step_is_refused_and_made_as_an_install_recipe_is() {
        use yalain_content::quests::{Step, Trigger, Update};
        let p = Portal::open();
        let (c, refused) = with_rows(
            &p,
            vec![row(
                THREE,
                vec![slot(&[GEAR], 1), slot(&[PUMP], 1), slot(&[COG], 1)],
                SYSTEM,
            )],
        );
        assert!(refused.is_empty(), "{refused:?}");
        let mut h = Harness::new();
        h.server.crafting = c;
        for t in [GEAR, PUMP, COG, UNIT, SYSTEM] {
            h.server.catalog.insert(p.template(t));
        }
        let (b, me) = h.player_in_world("one", "Elara");
        h.run(5);
        let world = *h
            .server
            .players
            .iter()
            .find(|(_, x)| x.character == me)
            .expect("in the world")
            .0;
        for t in [GEAR, PUMP, COG, UNIT] {
            yalain_world::inventory::give(&mut h.server, &mut h.net, world, t, 1);
        }
        h.run(2);
        let held = |h: &Harness, t: u32| {
            h.server.players[&world]
                .play
                .items
                .iter()
                .find(|i| i.template == t)
                .map(|i| i.id)
        };
        let (gear, pump, cog, unit) = (
            held(&h, GEAR).expect("a gear"),
            held(&h, PUMP).expect("a pump"),
            held(&h, COG).expect("a cog"),
            held(&h, UNIT).expect("a unit"),
        );
        let slots = [(1, gear), (2, pump), (3, cog)];
        assert_eq!(execute(&mut h, b, THREE, &slots), error::BAD_RECIPE);
        assert_eq!(execute(&mut h, b, FUSE, &slots), error::BAD_RECIPE);
        let step = Step {
            out_of_turn: false,
            skills: Vec::new(),
            key: String::new(),
            quest: 0,
            needs: 0,
            trigger: Trigger::Use(0x4700_314D),
            tell: None,
            update: Update::Nothing,
            xp: 0,
            gives: Vec::new(),
            counts: Vec::new(),
            effects: Vec::new(),
            text: None,
            recipes: vec![THREE, FUSE],
            placed: "authored for a test".into(),
            requires: Vec::new(),
            takes: Vec::new(),
            to: None,
            races: Vec::new(),
            effects_last: false,
            told_refused: false,
            effects_quiet: false,
            effects_cast: yalain_content::quests::EffectsCast::default(),
            fellows: false,
            wants: None,
            levels: None,
            xp_share: 0.0,
            transforms: None,
            chance: None,
            to_fellows: false,
        };
        let clock = h.clock();
        yalain_world::quests::run(&mut h.server, &mut h.net, world, &step, None, clock);
        h.run(2);
        let known: Vec<u32> = h.server.players[&world]
            .play
            .recipes
            .iter()
            .map(|r| r.recipe)
            .collect();
        assert!(
            known.contains(&THREE) && known.contains(&FUSE),
            "{known:x?}"
        );
        let wrong = add_ingredient(&mut h, b, FUSE, 1, unit);
        assert_ne!(wrong, 0);
        assert_eq!(add_ingredient(&mut h, b, THREE, 1, unit), wrong);
        assert_eq!(add_ingredient(&mut h, b, THREE, 1, gear), 0);
        assert_eq!(execute(&mut h, b, THREE, &slots), 0);
        let me = &h.server.players[&world].play;
        assert!(me.items.iter().any(|i| i.template == SYSTEM));
        for t in [GEAR, PUMP, COG] {
            assert!(!me.items.iter().any(|i| i.template == t), "{t:08X} used up");
        }
        assert!(me.items.iter().any(|i| i.template == UNIT), "the unit kept");
    }
}

/// What weapons put on what they hit reads from the names their templates give, at the template's
/// spellcraft: 189 templates name one and 188 of those resolve; the Sword of the Doomed Hero's Dark
/// Vengeance slays the Empowered Warath's superclass by ten million a point of spellcraft, always,
/// and the Warath has a million health; the bone blade's Crippling goes on at 100 a tenth of the
/// time. A player striking the Warath with the sword kills it.
/// Behaviour: server.combat.weapon-hit-effects-read
#[test]
fn the_effects_weapons_put_on_what_they_hit_read_from_their_names() {
    use yalain_content::props::creature_property::SUPER_CLASS;
    use yalain_world::item_use::UsageEffect;
    const SWORD: u32 = 0x4700_13F7;
    const WARATH: u32 = 0x4700_2D93;
    const BONE_BLADE: u32 = 0x4700_1FDB;
    const DARK_VENGEANCE: u32 = 0x6F00_1AFE;
    const CRIPPLING: u32 = 0x6F00_03E0;
    let p = Portal::open();
    let naming: Vec<u32> = p
        .every_template_props()
        .iter()
        .filter(|(_, props)| {
            (1..=8).any(|n| props.text(&format!("Item_TargetEffect{n}")).is_some())
        })
        .map(|(id, _)| *id)
        .collect();
    let hits = p.hit_effects(&naming);
    assert_eq!((naming.len(), hits.len()), (189, 188));
    let of = |t: u32| -> Vec<(u32, f32)> {
        hits.get(&t)
            .map(|l| {
                l.iter()
                    .map(|e: &UsageEffect| (e.state, e.spellcraft))
                    .collect()
            })
            .unwrap_or_default()
    };
    assert_eq!(of(SWORD), vec![(DARK_VENGEANCE, 1.0)]);
    assert_eq!(of(BONE_BLADE), vec![(CRIPPLING, 100.0)]);
    let t = p.effects(&[DARK_VENGEANCE, CRIPPLING]);
    let warath = p.template(WARATH);
    let superclass = warath.props.word(SUPER_CLASS).expect("a superclass");
    let Kind::Slayer(classes) = &t.get(DARK_VENGEANCE).expect("read").kind else {
        panic!("a slayer");
    };
    assert_eq!(classes, &vec![(superclass, 10_000_000.0)]);
    assert!((t.chance(DARK_VENGEANCE, 1.0) - 1.0).abs() < f32::EPSILON);
    assert_eq!(
        warath.props.int("GameplayStatistics_MaxHealth"),
        Some(1_000_000)
    );
    assert!(t.get(CRIPPLING).is_some_and(|d| d.lasts()));
    assert!((t.chance(CRIPPLING, 100.0) - 0.1).abs() < 1e-6);

    // In play: the Warath's kind, at its health, struck with the sword.
    let mut h = yalain_testkit::Harness::new();
    h.add_creatures(1);
    let (b, me) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        auberean_protocol::queue::WEENIE,
        &auberean_protocol::ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    h.run(5);
    // A new player may wield it here: no hero and no least level asked; held as a sword.
    let mut sword = p.template(SWORD);
    sword
        .props
        .set("Usage_HeroOnly", yalain_content::Prop::Bool(false))
        .set("Usage_MinLevel", yalain_content::Prop::Int(0));
    h.server.catalog.insert(sword);
    h.server
        .catalog
        .implements
        .insert(SWORD, yalain_world::skill_use::implement::SWORD);
    h.arm(b, me, SWORD);
    h.server.effect_table = t;
    h.server.hit_effects = hits;
    let beetle = h
        .world_messages(b, 0)
        .iter()
        .find_map(|m| match m {
            auberean_protocol::ServerMessage::CreateObject(o)
                if o.weenie.entity_did == yalain_testkit::TEST_CREATURE =>
            {
                Some(o.id)
            }
            _ => None,
        })
        .expect("the camp's creature");
    let mut kind = h
        .server
        .catalog
        .get(yalain_testkit::TEST_CREATURE)
        .expect("its template")
        .clone();
    kind.props
        .set(SUPER_CLASS, yalain_content::Prop::Word(superclass));
    h.server.catalog.insert(kind);
    {
        let t = h.server.things.get_mut(beetle).expect("the creature");
        t.max_health = 1_000_000;
        t.health = 1_000_000;
        let c = t.creature.as_mut().expect("a creature");
        c.stats.natural_damage = 0.0;
    }
    h.bots[b].send(
        true,
        auberean_protocol::queue::WEENIE,
        &yalain_testkit::play::server_call(
            0x8204_0008,
            &[auberean_script::args::Arg::LongInt(beetle)],
        ),
    );
    h.run_until(20_000, |h| {
        h.server.things.get(beetle).is_none_or(|t| !t.alive())
    });
    assert!(h.server.things.get(beetle).is_none_or(|t| !t.alive()));
}

/// The heroes' three forces read from the install as what they are: Armor Force adds 10 armor at
/// 1 to 100 at 10, Reflection Force sends back a share of each attack's harm (0.08 at 1 to 0.4 at
/// 10), Taunt Force's reply answers with its taunt and watches its holder's vitals change; each a
/// force in the one class, costing focus on each attack (Armor Force 2 at 1 to 10 at 10, the others
/// 1 to 5), as the guides give them. An effect with no price is no force.
/// Behaviour: server.forces.read-from-the-install
#[test]
fn the_installs_three_forces_read_with_their_focus_prices_in_one_class() {
    use yalain_world::effect_defs::WATCHES_VITALS;
    use yalain_world::player::quality;
    const ARMOR: u32 = 0x7000_1EC6;
    const REFLECTION: u32 = 0x7000_1ED9;
    const TAUNT: u32 = 0x7000_1EDA;
    const CHALLENGE: u32 = 0x7000_1EDB;
    const LUMBERING_MIGHT_ARMOR: u32 = 0x7000_0922;
    let t = Portal::open().effects(&[ARMOR, REFLECTION, TAUNT, LUMBERING_MIGHT_ARMOR]);
    for (state, at_1, at_10) in [(ARMOR, 2, 10), (REFLECTION, 1, 5), (TAUNT, 1, 5)] {
        let f = t.force(state).expect("a force");
        assert_eq!(
            (f.vital, f.cost(1.0), f.cost(10.0)),
            (quality::FOCUS, at_1, at_10),
            "{state:08X}"
        );
        let d = t.get(state).expect("read");
        assert!(d.duration.is_empty(), "held until turned off");
        assert_eq!(d.eq_class, t.get(ARMOR).expect("read").eq_class);
    }
    assert!(t.force(LUMBERING_MIGHT_ARMOR).is_none());
    let Kind::Numeric {
        stats, magnitude, ..
    } = &t.get(ARMOR).expect("read").kind
    else {
        panic!("Armor Force")
    };
    assert_eq!(stats, &[yalain_world::effects::ARMOR_RATING]);
    assert_eq!(
        (magnitude.at(1.0), magnitude.at(10.0)),
        (Some(10.0), Some(100.0))
    );
    let Kind::Watcher(w) = &t.get(REFLECTION).expect("read").kind else {
        panic!("Reflection Force")
    };
    assert!(w.shares && w.watches);
    let back = (w.sends_back.amount.at(1.0), w.sends_back.amount.at(10.0));
    assert!(
        matches!(back, (Some(a), Some(b)) if (a - 0.08).abs() < 1e-6 && (b - 0.4).abs() < 1e-6),
        "{back:?}"
    );
    let taunt = t.get(TAUNT).expect("read");
    assert!(matches!(taunt.kind, Kind::Reply { effect, .. } if effect == CHALLENGE));
    assert_ne!(taunt.internal_flags & WATCHES_VITALS, 0);
}

/// The install's impulses read as pushes: the monsters' knockback (`0x700006C6`) away from its
/// caster, 10 m/s at spellcraft 1; Ground Tremor (`0x6F000167`) straight up at 10; Mighty Impulse
/// (`0x6F001AB7`) up and against its target's facing at 66; none of them a lasting record.
/// Behaviour: server.effects.impulse-velocity
#[test]
fn the_installs_impulses_read_as_pushes_with_their_ways_and_speeds() {
    use yalain_world::effect_defs::impulse_way as way;
    let p = Portal::open();
    let t = p.effects(&[0x7000_06C6, 0x6F00_0167, 0x6F00_1AB7]);
    for (state, ways, speed) in [
        (0x7000_06C6, way::FROM_CASTER, 10.0),
        (0x6F00_0167, way::UP, 10.0),
        (0x6F00_1AB7, way::UP | way::BACKWARD, 66.0),
    ] {
        let d = t.get(state).unwrap_or_else(|| panic!("{state:08X}"));
        let Kind::Impulse { speed: s, ways: w } = &d.kind else {
            panic!("{state:08X}: {:?}", d.kind)
        };
        assert_eq!((*w, s.at(1.0)), (ways, Some(speed)), "{state:08X}");
        assert!(!d.lasts(), "{state:08X} keeps no record");
    }
}

/// A Burun Scout's look, which plays a victory in its fighting stances.
const BURUN: u32 = 0x4700_22BC;
/// A Filthminder Grutt's look: its behavior table names the victory, its clips have none (2017: a
/// Grutt was sent its victory after both its kills of a recorded player).
const GRUTT: u32 = 0x4700_25CE;

/// The victories the creature played that a client was sent since `from`.
fn victories(h: &yalain_testkit::Harness, b: usize, from: usize, creature: u64) -> usize {
    h.world_messages(b, from)
        .iter()
        .filter(|m| {
            matches!(m, auberean_protocol::ServerMessage::PlayBehavior(e)
                if e.sender.id == creature && e.action.behavior == yalain_world::ai::VICTORY)
        })
        .count()
}

/// A creature that kills a player plays its victory over it about half the time when its behavior
/// table names one, whether its look has a clip for it (a Burun's) or not (a Grutt's): 70 to 130
/// of 200 deaths each. Never when it has no table (the test beetle's own look), nor when its
/// template sets an AI subclass.
/// Behaviour: server.creatures.victory-over-a-dead-player
#[test]
fn a_creature_plays_its_victory_over_a_player_it_killed_about_half_the_time() {
    let p = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.timings = Some(yalain_world::timings::Timings::new(
        p.dat.clone(),
        p.ctx.clone(),
    ));
    h.add_creatures(1);
    let (b, me) = h.player_in_world("one", "Elara");
    h.run(20);
    let beetle = h
        .server
        .things
        .by_id
        .values()
        .find(|t| t.template == yalain_testkit::TEST_CREATURE)
        .map(|t| t.id)
        .expect("the camp's beetle");
    let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
    let deaths = |h: &mut yalain_testkit::Harness, n: usize| {
        let from = h.bots[b].inbox.len();
        for _ in 0..n {
            if let Some(p) = h.server.players.get_mut(&world) {
                p.dying = None;
            }
            let clock = h.clock();
            yalain_world::death::player_dies(&mut h.server, &mut h.net, world, Some(beetle), clock);
            h.run(1);
        }
        // The last death's victory reaches the client too, and none is left for the next batch.
        h.run(5);
        victories(h, b, from, beetle)
    };
    assert_eq!(deaths(&mut h, 20), 0, "its own look has none");
    for (template, clip) in [(BURUN, true), (GRUTT, false)] {
        let look = p.described(template).expect("a creature").description.look;
        let t = h.server.things.get_mut(beetle).expect("the beetle");
        t.description.look = look;
        t.drawn_as = None;
        assert!(yalain_world::timings::thing_names(
            &h.server,
            beetle,
            yalain_world::ai::VICTORY
        ));
        let has_clip =
            yalain_world::timings::of_thing(&h.server, beetle, yalain_world::ai::VICTORY)
                != yalain_world::timings::unknown();
        assert_eq!(has_clip, clip, "{template:08X}'s clips");
        let played = deaths(&mut h, 200);
        assert!(
            (70..=130).contains(&played),
            "{template:08X}: {played} of 200"
        );
    }
    let c = h
        .server
        .things
        .get_mut(beetle)
        .and_then(|t| t.creature.as_mut())
        .expect("the beetle");
    c.stats.sub_class = Some(8);
    assert_eq!(deaths(&mut h, 200), 0, "a creature with a subclass");
}

/// A Brown Rabbit Destroyer's look: its behavior table names the victory (2017: no rabbit played it
/// over any of the 12 recorded players it killed).
const RABBIT: u32 = 0x4700_29B9;

/// A creature whose template's row says it never plays its victory plays none over the players it
/// kills, though its behavior table names one (a rabbit's look); with a row for another template, it
/// plays it about half the time, 70 to 130 of 200 deaths.
/// Behaviour: server.creatures.victory-none-by-row
#[test]
fn a_creature_whose_row_says_so_never_plays_its_victory() {
    let p = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.timings = Some(yalain_world::timings::Timings::new(
        p.dat.clone(),
        p.ctx.clone(),
    ));
    h.add_creatures(1);
    let (b, me) = h.player_in_world("one", "Elara");
    h.run(20);
    let beetle = h
        .server
        .things
        .by_id
        .values()
        .find(|t| t.template == yalain_testkit::TEST_CREATURE)
        .map(|t| t.id)
        .expect("the camp's beetle");
    let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
    let deaths = |h: &mut yalain_testkit::Harness, n: usize| {
        let from = h.bots[b].inbox.len();
        for _ in 0..n {
            if let Some(p) = h.server.players.get_mut(&world) {
                p.dying = None;
            }
            let clock = h.clock();
            yalain_world::death::player_dies(&mut h.server, &mut h.net, world, Some(beetle), clock);
            h.run(1);
        }
        victories(h, b, from, beetle)
    };
    let look = p.described(RABBIT).expect("a creature").description.look;
    let t = h.server.things.get_mut(beetle).expect("the beetle");
    t.description.look = look;
    t.drawn_as = None;
    assert!(yalain_world::timings::thing_names(
        &h.server,
        beetle,
        yalain_world::ai::VICTORY
    ));
    h.server.creature_rows.no_victory.insert(RABBIT);
    let played = deaths(&mut h, 200);
    assert!(
        (70..=130).contains(&played),
        "another's row: {played} of 200"
    );
    h.run(20);
    h.server
        .creature_rows
        .no_victory
        .insert(yalain_testkit::TEST_CREATURE);
    assert_eq!(deaths(&mut h, 200), 0, "its own row");
}

/// A creature takes its peace once its victory over the player it killed has played out: with a
/// Burun's look, whose clip for it runs 1.2 s, its peace comes then and not before; with a Grutt's
/// look, which has no clip for it, at once. Over a death it plays no victory over, at once too
/// (at the world's next step).
/// Behaviour: server.creatures.victory-before-peace
#[test]
fn a_creature_takes_its_peace_when_its_victory_ends() {
    use yalain_testkit::STEP;
    use yalain_world::player::quality::HEALTH;
    let p = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.timings = Some(yalain_world::timings::Timings::new(
        p.dat.clone(),
        p.ctx.clone(),
    ));
    h.add_creatures(1);
    let (b, me) = h.player_in_world("one", "Elara");
    h.run(20);
    let beetle = h
        .server
        .things
        .by_id
        .values()
        .find(|t| t.template == yalain_testkit::TEST_CREATURE)
        .map(|t| t.id)
        .expect("the camp's beetle");
    let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
    let peace = |h: &yalain_testkit::Harness, from: usize| {
        h.world_messages(b, from).iter().any(|m| {
            matches!(m, auberean_protocol::ServerMessage::DoMode(e)
                if e.sender.id == beetle && e.action.0 == 0x4000_0001)
        })
    };
    for (template, clip) in [(BURUN, Some(1.208)), (GRUTT, None)] {
        let look = p.described(template).expect("a creature").description.look;
        let t = h.server.things.get_mut(beetle).expect("the beetle");
        t.description.look = look;
        t.drawn_as = None;
        let lasts =
            yalain_world::timings::thing_length(&h.server, beetle, yalain_world::ai::VICTORY);
        assert_eq!(
            lasts.map(|l| (l * 1000.0).round() / 1000.0),
            clip,
            "{template:08X}'s clip"
        );
        let (mut over, mut none) = (0, 0);
        for _ in 0..40 {
            let p = h.server.players.get_mut(&world).expect("in the world");
            let health = yalain_world::quals::int(&p.qualities, HEALTH).expect("its health");
            p.dying = None;
            yalain_world::quals::set_int(&mut p.qualities, HEALTH, 0);
            // It is fighting the player when the player dies.
            let c = h
                .server
                .things
                .get_mut(beetle)
                .and_then(|t| t.creature.as_mut())
                .expect("the beetle");
            c.mode = yalain_world::things::Mode::Chasing;
            c.target = Some(me);
            let from = h.bots[b].inbox.len();
            let clock = h.clock();
            yalain_world::death::player_dies(&mut h.server, &mut h.net, world, Some(beetle), clock);
            let mut after = None;
            for step in 1..=200 {
                h.step();
                if peace(&h, from) {
                    after = Some(f64::from(step) * STEP);
                    break;
                }
            }
            let after = after.expect("it takes its peace");
            let played = victories(&h, b, from, beetle) > 0;
            let due = if played { lasts.unwrap_or(0.0) } else { 0.0 };
            // At the world's first step after it is due, and on the wire.
            assert!(
                after >= due && after <= due + yalain_world::spawn::STEP_SECONDS + 3.0 * STEP,
                "{template:08X}: peace {after} s after a death, its victory played: {played}"
            );
            if played {
                over += 1;
            } else {
                none += 1;
            }
            let p = h.server.players.get_mut(&world).expect("in the world");
            yalain_world::quals::set_int(&mut p.qualities, HEALTH, health);
            h.run(100);
        }
        assert!(over > 0 && none > 0, "{template:08X}: {over} and {none}");
    }
}

/// A creature's victory begins as the attack it killed with ends, not at the death: with its swing
/// 0.8 s from its end as the player dies, the victory is told 0.8 s on, and its peace comes as the
/// victory's clip (a Burun's 1.2 s) ends after that.
/// Behaviour: server.creatures.victory-over-a-dead-player
#[test]
fn a_creatures_victory_begins_as_its_killing_swing_ends() {
    use yalain_testkit::STEP;
    use yalain_world::player::quality::HEALTH;
    let p = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.timings = Some(yalain_world::timings::Timings::new(
        p.dat.clone(),
        p.ctx.clone(),
    ));
    h.add_creatures(1);
    let (b, me) = h.player_in_world("one", "Elara");
    h.run(20);
    let beetle = h
        .server
        .things
        .by_id
        .values()
        .find(|t| t.template == yalain_testkit::TEST_CREATURE)
        .map(|t| t.id)
        .expect("the camp's beetle");
    let look = p.described(BURUN).expect("a creature").description.look;
    let t = h.server.things.get_mut(beetle).expect("the beetle");
    t.description.look = look;
    t.drawn_as = None;
    let world = yalain_world::social::world_of(&h.server, me).expect("in the world");
    let peace = |h: &yalain_testkit::Harness, from: usize| {
        h.world_messages(b, from).iter().any(|m| {
            matches!(m, auberean_protocol::ServerMessage::DoMode(e)
                if e.sender.id == beetle && e.action.0 == 0x4000_0001)
        })
    };
    let mut seen = 0;
    for _ in 0..40 {
        let p = h.server.players.get_mut(&world).expect("in the world");
        let health = yalain_world::quals::int(&p.qualities, HEALTH).expect("its health");
        p.dying = None;
        yalain_world::quals::set_int(&mut p.qualities, HEALTH, 0);
        let now = h.now.0;
        let c = h
            .server
            .things
            .get_mut(beetle)
            .and_then(|t| t.creature.as_mut())
            .expect("the beetle");
        c.mode = yalain_world::things::Mode::Chasing;
        c.target = Some(me);
        c.next_attack = now + 0.8 + yalain_world::timings::THING_PAUSE;
        let from = h.bots[b].inbox.len();
        let clock = h.clock();
        yalain_world::death::player_dies(&mut h.server, &mut h.net, world, Some(beetle), clock);
        let (mut told, mut calm) = (None, None);
        for step in 1..=200 {
            h.step();
            let at = f64::from(step) * STEP;
            if told.is_none() && victories(&h, b, from, beetle) > 0 {
                told = Some(at);
            }
            if peace(&h, from) {
                calm = Some(at);
                break;
            }
        }
        if let Some(told) = told {
            seen += 1;
            assert!(
                (0.8..=0.8 + 3.0 * STEP).contains(&told),
                "the victory at {told} s"
            );
            let calm = calm.expect("its peace");
            assert!(
                (0.8 + 1.208..=0.8 + 1.208 + yalain_world::spawn::STEP_SECONDS + 3.0 * STEP)
                    .contains(&calm),
                "its peace at {calm} s"
            );
        }
        let p = h.server.players.get_mut(&world).expect("in the world");
        yalain_world::quals::set_int(&mut p.qualities, HEALTH, health);
        h.run(100);
    }
    assert!(seen > 0, "a victory played");
}

/// The vitae-healing skills read as the data defines them: Ease Memories and Calm Vitae take other
/// players alone, do no damage and are not marked harmful, so they are helpful skills; each puts
/// on its own effect, costs 650 and 520 vigor and recovers in 10 s, within 40 m.
/// Behaviour: server.skills.vitae-healing-skills-read
#[test]
fn the_vitae_healing_skills_read_as_helpful_skills_for_others_alone() {
    let t = Portal::open().skills();
    for (skill, effect, vigor) in [(296, 0x7000_0837, -650.0), (637, 0x7000_08EA, -520.0)] {
        let u = t.skills[&skill].usage.as_ref().expect("used");
        assert_eq!(u.valid_targets, 0x100, "{skill}: other players alone");
        assert!(yalain_world::skill_use::helpful(u), "{skill}");
        assert_eq!(u.target_effects, [effect], "{skill}");
        assert_eq!(
            (u.vigor_add, u.recovery, u.max_range),
            (vigor, 10.0, 40.0),
            "{skill}"
        );
    }
}

/// The training hall's quest reward reads as a raise for good: Master of Doctrine adds 50 to
/// vigor's own level and its greatest, with no duration, so it raises the greatest by 50; Courage,
/// which lasts, raises nothing for good.
/// Behaviour: server.effects.raise-for-good-read
#[test]
fn master_of_doctrine_reads_as_a_raise_of_vigors_greatest_for_good() {
    use yalain_world::player::quality;
    let t = Portal::open().effects(&[0x6F00_1F85, 0x7000_0717, 0x6F00_1DF7]);
    for state in [0x6F00_1F85, 0x7000_0717] {
        let d = t.get(state).expect("Master of Doctrine");
        assert_eq!(
            yalain_world::effects::raises_for_good(d, 1.0),
            [(quality::VIGOR_MAX, 50)],
            "{state:08X}"
        );
    }
    let courage = t.get(0x6F00_1DF7).expect("Courage");
    assert!(yalain_world::effects::raises_for_good(courage, 1.0).is_empty());
}

/// Fickle Fate reads as the install defines it: each of its 22 skills puts on one effect of its
/// own, which does nothing by its own data and lasts no time; its 14 outcomes (armor, damage,
/// experience, health, vigor and their heals, up or down) each last 900 s up and 300 s down. With
/// a rule picking among the outcomes, the skills' effect picks, and every outcome is read.
/// Behaviour: server.effects.fickle-fate-read
#[test]
fn fickle_fate_and_its_fourteen_outcomes_read_as_the_data_defines_them() {
    const FICKLE_FATE: u32 = 0x7000_1EC7;
    let p = Portal::open();
    let skills = p.skills();
    let users: Vec<_> = skills
        .skills
        .values()
        .filter_map(|d| d.usage.as_ref())
        .filter(|u| u.user_effects.contains(&FICKLE_FATE))
        .collect();
    assert_eq!(users.len(), 22, "one skill a class");
    let outcomes: Vec<u32> = (0x7000_1EC8..=0x7000_1ED5).collect();
    let t = p.effects(&[FICKLE_FATE]);
    let fate = t.get(FICKLE_FATE).expect("its effect");
    assert!(fate.duration.is_empty(), "it happens once");
    assert!(matches!(fate.kind, Kind::Other), "{:?}", fate.kind);
    let t = p.effects(&outcomes);
    let mut lasts: Vec<f32> = outcomes
        .iter()
        .map(|s| t.get(*s).and_then(|d| d.duration.at(1.0)).unwrap_or(0.0))
        .collect();
    lasts.sort_by(f32::total_cmp);
    assert_eq!(lasts, [[300.0; 7], [900.0; 7]].concat(), "7 down, 7 up");
    let rules = yalain_world::effect_defs::EffectRules {
        picks: std::collections::BTreeMap::from([(
            FICKLE_FATE,
            yalain_world::effect_defs::Pick {
                effects: outcomes.iter().map(|s| (*s, 1)).collect(),
                fellows: true,
                reach: Some(20),
            },
        )]),
        ..yalain_world::effect_defs::EffectRules::default()
    };
    let t = p.effects_ruled(&[FICKLE_FATE], &rules);
    assert!(matches!(
        t.get(FICKLE_FATE).map(|d| &d.kind),
        Some(Kind::Pick(_))
    ));
    assert!(
        outcomes.iter().all(|s| t.get(*s).is_some()),
        "each outcome read"
    );
}

/// The install's effects whose scripts scale the heals their holder receives read as heal scalings,
/// each with its vital and its factor by spellcraft from its own record: Fickle Fate's four (health
/// and vigor, ×1.2 to ×1.5 up and ×0.5 to ×0.8 down over spellcraft 1 to 10), Blighting Gaze's
/// (health, ×0.9 to ×0.5 over 1 to 150), the Corruptor's Touch (×0.9 to ×0.5 over 1 to 50) and
/// the Archon's (×1.05); an ordinary buff reads as none.
/// Behaviour: server.effects.heal-scales-read
#[test]
fn the_effects_that_scale_heals_read_with_their_vital_and_factor() {
    use yalain_world::effect_defs::vital;
    let states = [
        0x7000_1ED0,
        0x7000_1ECF,
        0x7000_1ED4,
        0x7000_1ED3,
        0x7000_1F27,
        0x7000_1FAA,
        0x7000_1D84,
        0x6F00_1DF7,
    ];
    let t = Portal::open().effects(&states);
    let read = |state: u32| match t.get(state).map(|d| &d.kind) {
        Some(Kind::HealScale { vital, factor }) => {
            Some((*vital, factor.at(1.0)?, factor.at(1000.0)?))
        }
        _ => None,
    };
    let near = |got: Option<(u32, f32, f32)>, want: (u32, f32, f32)| {
        got.is_some_and(|g| {
            g.0 == want.0 && (g.1 - want.1).abs() < 1e-4 && (g.2 - want.2).abs() < 1e-4
        })
    };
    for (state, want) in [
        (0x7000_1ED0, (vital::HEALTH, 1.2, 1.5)),
        (0x7000_1ECF, (vital::HEALTH, 0.5, 0.8)),
        (0x7000_1ED4, (vital::VIGOR, 1.2, 1.5)),
        (0x7000_1ED3, (vital::VIGOR, 0.5, 0.8)),
        (0x7000_1F27, (vital::HEALTH, 0.9, 0.5)),
        (0x7000_1FAA, (vital::HEALTH, 0.9, 0.5)),
        (0x7000_1D84, (vital::HEALTH, 1.05, 1.05)),
    ] {
        assert!(near(read(state), want), "{state:08X}: {:?}", read(state));
    }
    assert_eq!(read(0x6F00_1DF7), None, "Courage scales no heals");
}

/// An Inferno Drudge Cabal's look: its idles' clips at rest run 6.25 s and 4.54 s.
const DRUDGE: u32 = 0x4700_2327;

/// A drudge that notices a player with an idle (its class's chance 1) goes after the player when
/// its look's clip for that idle at rest is through: 4.54 s or 6.25 s by which of its two it played
/// (2017: fights a drudge began 4.86 to 4.96 s after the shorter, 27 of 51), the clip read from the
/// look at rest. Fixture: a made-up drudge of that look, in a camp beside where a character starts.
/// Behaviour: server.creatures.an-idle-holds-a-fight
#[test]
fn a_drudge_noticing_a_player_with_an_idle_goes_after_it_when_its_clip_is_through() {
    const TEMPLATE: u32 = 0x4700_2230;
    let p = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.timings = Some(yalain_world::timings::Timings::new(
        p.dat.clone(),
        p.ctx.clone(),
    ));
    let mut props = yalain_content::Props::default();
    props
        .set("GameplayStatistics_Level", yalain_content::Prop::Int(2))
        .set(
            "GameplayStatistics_MaxHealth",
            yalain_content::Prop::Int(460),
        )
        .set("AICombat_NaturalDamage", yalain_content::Prop::Float(1.0))
        .set("AI_PerceptionRadius", yalain_content::Prop::Float(20.0))
        .set("AI_AISuperClass", yalain_content::Prop::Word(6));
    let mut t = yalain_testkit::test_template(TEMPLATE, 0x1169, props);
    t.description.look = p.described(DRUDGE).expect("a drudge").description.look;
    h.server.catalog = yalain_testkit::test_catalog();
    h.server.catalog.insert(t);
    let spot = [61.0, 240.2, -44.6];
    h.server.spawns.camps.push(yalain_content::Camp {
        id: "made up".into(),
        cell: 0x0299_0109,
        origin: spot,
        radius: 0.0,
        population: 1,
        regen: 600.0,
        templates: vec![(TEMPLATE, 1)],
        spots: vec![(0x0299_0109, spot)],
        placed: "authored for the tests".into(),
        confidence: "authored".into(),
        moves: yalain_content::CampMoves::default(),
        name: None,
    });
    h.server
        .camps
        .push(yalain_world::spawn::CampState::default());
    h.server.creature_rows.notice_idle.insert(6, 1.0);
    let (b, me) = h.player_in_world("one", "Elara");
    h.bots[b].send(
        true,
        auberean_protocol::queue::WEENIE,
        &auberean_protocol::ClientMessage::SceneRenderingComplete(auberean_protocol::login::Empty),
    );
    let made = |h: &yalain_testkit::Harness| {
        h.server
            .things
            .by_id
            .values()
            .find(|t| t.template == TEMPLATE)
            .map(|t| t.id)
    };
    let drudge = made(&h).expect("the camp's drudge");
    if let Some(c) = h
        .server
        .things
        .get_mut(drudge)
        .and_then(|t| t.creature.as_mut())
    {
        c.next_idle = f64::INFINITY;
    }
    let creature = |h: &yalain_testkit::Harness| {
        h.server
            .things
            .get(drudge)
            .and_then(|t| t.creature.as_ref())
            .map(|c| (c.idle_until, c.mode, c.target))
            .expect("a creature")
    };
    assert!(
        h.run_until(400, |h| creature(h).0 > f64::NEG_INFINITY),
        "it noticed"
    );
    let noticed = h.now.0;
    let lasts = creature(&h).0 - noticed;
    assert!(
        [4.54, 6.25].iter().any(|c| (lasts - c).abs() < 0.3),
        "the clip of one of its idles: {lasts}"
    );
    assert_eq!(creature(&h).1, yalain_world::things::Mode::Idle);
    assert!(h.run_until(250, |h| creature(h).1
        == yalain_world::things::Mode::Chasing));
    let took = h.now.0 - noticed;
    assert!(
        took >= lasts - 0.3 && took <= lasts + 0.6,
        "when the idle is through: {took} of {lasts}"
    );
    assert_eq!(creature(&h).2, Some(me));
}

/// The creatures' health and vigor regeneration debuffs, whose data gives their 10 s a random
/// spread of 20 s, run their duration and a part of the spread drawn anew for each record, from 10
/// to 30 s; Wingfoot, whose data gives none, runs exactly its duration at its spellcraft.
/// Behaviour: server.effects.duration-spread
#[test]
fn a_debuffs_records_run_their_duration_and_a_random_part_of_its_spread() {
    use yalain_world::effects::{self, Cast};
    const HEALTH_REGEN_DOWN: u32 = 0x6F00_01A5;
    const VIGOR_REGEN_DOWN: u32 = 0x6F00_01A7;
    const WINGFOOT: u32 = 0x7000_08DB;
    let p = Portal::open();
    let mut h = yalain_testkit::Harness::new();
    h.server.effect_table = p.effects(&[HEALTH_REGEN_DOWN, VIGOR_REGEN_DOWN, WINGFOOT]);
    let (_, me) = h.player_in_world("one", "Elara");
    let world = *h.server.players.keys().next().expect("in the world");
    let timeouts = |h: &mut yalain_testkit::Harness, state: u32, n: usize| -> Vec<f32> {
        (0..n)
            .map(|i| {
                let cast = Cast {
                    caster: me + 1 + u64::try_from(i).unwrap_or(0),
                    spellcraft: 50.0,
                    ..Cast::default()
                };
                let clock = h.clock();
                assert!(effects::apply(
                    &mut h.server,
                    &mut h.net,
                    world,
                    state,
                    cast,
                    clock
                ));
                let p = &h.server.players[&world].play;
                p.effects
                    .iter()
                    .max_by_key(|e| e.eid)
                    .map(|e| e.timeout)
                    .expect("its record")
            })
            .collect()
    };
    for state in [HEALTH_REGEN_DOWN, VIGOR_REGEN_DOWN] {
        let t = timeouts(&mut h, state, 60);
        assert!(
            t.iter().all(|t| (10.0..30.0).contains(t)),
            "{state:08X}: {t:?}"
        );
        assert!(t.iter().any(|t| *t < 15.0), "{state:08X} some short: {t:?}");
        assert!(t.iter().any(|t| *t > 25.0), "{state:08X} some long: {t:?}");
    }
    let t = timeouts(&mut h, WINGFOOT, 10);
    assert!(
        t.iter().all(|t| (*t - 120.0).abs() < 1e-3),
        "Wingfoot: {t:?}"
    );
}

/// The tent quests' countdowns read as the install defines them: Infiltrate the Nursery's two last
/// 30 s at spellcraft 1 to 900 s at 50 and are kept from their holder's client; one's result moves
/// the quest to its third phase, the other's is a chain of the Olthoi's hotspot (25 health and
/// vigor a second, for good, within 300 m of its place in the nursery's landblock) and its popup.
/// The portal shard's countdown, shown to its holder, runs 300 s into a text in chat.
/// Behaviour: server.effects.countdowns-hotspots-and-texts-read
#[test]
fn the_tent_quests_countdowns_read_with_their_results_hotspots_and_popups() {
    use yalain_world::effect_defs::text_how;
    let p = Portal::open();
    let t = p.effects(&[0x6F00_0E1E, 0x6F00_0E1F, 0x6F00_0E4D, 0x6F00_0E8B]);
    for (countdown, result) in [
        (0x6F00_0E1E, 0x6F00_02C9),
        (0x6F00_0E1F, 0x6F00_02C8),
        (0x6F00_0E4D, 0x6F00_02CB),
    ] {
        let d = t.get(countdown).expect("a countdown");
        assert_eq!(
            d.kind,
            Kind::Countdown {
                result: Some(result)
            },
            "{countdown:08X}"
        );
        assert_eq!(
            (d.duration.at(1.0), d.duration.at(50.0)),
            (Some(30.0), Some(900.0))
        );
        assert!(!d.client_visible() && !d.removed_on_death() && !d.ends_at_logout);
    }
    assert_eq!(
        t.get(0x6F00_02C9).map(|d| d.kind.clone()),
        Some(Kind::Quest {
            quest: 0x8000_01DC,
            update: 0x2000_0003
        })
    );
    assert_eq!(
        t.get(0x6F00_02C8).map(|d| d.kind.clone()),
        Some(Kind::Instants(vec![0x6F00_0E20, 0x6F00_0E21]))
    );
    let hotspot = t.get(0x6F00_0E20).expect("the hotspot");
    assert_eq!(
        hotspot.kind,
        Kind::VitalOverTime {
            flags: 7,
            per_second: Scale(vec![(0.0, -25.0)])
        }
    );
    assert!(hotspot.duration.is_empty() && hotspot.removed_on_death() && hotspot.client_visible());
    let area = t.areas.get(&0x6F00_0E20).expect("its place");
    assert_eq!((area.at.cell, area.radius), (0x0AC8_011C, 300.0));
    assert!(area.holds(&area.at));
    let mut beside = area.at;
    beside.cell = 0x0AC7_011C;
    assert!(!area.holds(&beside), "another landblock");
    let Some(Kind::Text(popup)) = t.get(0x6F00_0E21).map(|d| d.kind.clone()) else {
        panic!("the popup")
    };
    assert_eq!(
        (popup.words, popup.kind, popup.how),
        ((0xA727_FC98, 0x2500_165E), 8, text_how::POPUP)
    );
    let shard = t.get(0x6F00_0E8B).expect("the portal shard's countdown");
    assert_eq!(
        (
            shard.kind.clone(),
            shard.duration.at(1.0),
            shard.client_visible()
        ),
        (
            Kind::Countdown {
                result: Some(0x6F00_0E8C)
            },
            Some(300.0),
            true
        )
    );
    let Some(Kind::Text(said)) = t.get(0x6F00_0E8C).map(|d| d.kind.clone()) else {
        panic!("the shard's text")
    };
    assert_eq!(
        (said.words, said.kind, said.how),
        ((0x39E6_919F, 0x2500_16EF), 8, text_how::CHAT)
    );
}
