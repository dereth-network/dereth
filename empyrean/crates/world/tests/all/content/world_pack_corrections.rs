//! Divergence: V335, V337, V338, V559, V-weapon-attack-skills
//! Tests of world pack corrections.
//! Fixture: isolated world state and the shared area fixtures.

#[cfg(feature = "real-content")]
mod recorded_content_real {
    mod real_content {
        use crate::support::creature_world::real_content::*;

        /// Every recorded script shift is read without changing the pack.
        #[test]
        fn every_recorded_script_shift_is_read_without_changing_the_pack() {
            use empyrean_content::corrections::{
                play_script_shift, play_script_shifts, PlayScriptShift,
            };
            use empyrean_entity::enums::PropertyDataId;

            let db = pack();
            let shifts = play_script_shifts(db.base());
            assert!(!shifts.is_empty(), "the pack exercises script corrections");
            for change in &shifts {
                assert_eq!(change.corrected, change.stored + 1, "{change:?}");
                let read = db
                    .get_cached_weenie(change.weenie_class_id)
                    .expect("in the pack");
                assert_eq!(
                    read.properties_did
                        .as_ref()
                        .and_then(|d| d.get(&PropertyDataId::PhysicsScript).copied()),
                    Some(change.corrected),
                    "{change:?}"
                );
                let stored = db
                    .base()
                    .get_stored_weenie(change.weenie_class_id)
                    .expect("in the pack");
                let script = stored
                    .weenie_properties_did
                    .iter()
                    .find(|d| d.r#type == PropertyDataId::PhysicsScript.0)
                    .map(|d| d.value);
                assert_eq!(
                    script,
                    Some(change.stored),
                    "the pack retains the original: {change:?}"
                );
            }
            let script = |wcid: u32| {
                let w = db
                    .get_cached_weenie(wcid)
                    .unwrap_or_else(|| panic!("{wcid} is in the pack"));
                w.properties_did
                    .as_ref()
                    .and_then(|d| d.get(&PropertyDataId::PhysicsScript).copied())
            };
            for (wcid, stored, retail) in [
                (301, 87, 88),
                (24557, 87, 88),
                (1499, 89, 90),
                (3768, 83, 84),
            ] {
                assert!(
                    shifts.contains(&PlayScriptShift {
                        weenie_class_id: wcid,
                        stored,
                        corrected: retail
                    }),
                    "{wcid}"
                );
                assert_eq!(script(wcid), Some(retail), "{wcid} reads retail's value");
                let kept = db.base().get_stored_weenie(wcid).expect("in the pack");
                assert_eq!(
                    play_script_shift(&kept),
                    Some(retail),
                    "{wcid}: the pack keeps ACE's value"
                );
            }
            for (wcid, value) in [
                (15871, 88),
                (49119, 87),
                (7982, 87),
                (1605, 84),
                (33527, 90),
            ] {
                assert!(
                    shifts.iter().all(|c| c.weenie_class_id != wcid),
                    "{wcid} is left alone"
                );
                assert_eq!(script(wcid), Some(value), "{wcid}");
            }
        }

        /// Every recorded emote correction is applied and other fields are preserved.
        #[test]
        fn every_recorded_emote_correction_is_applied_and_other_fields_are_preserved() {
            use empyrean_content::corrections::{
                emote_motion_shifts, stale_corrections, EmoteMotionField as F, EmoteMotionShift,
                Value, WEENIE_CORRECTIONS,
            };
            use empyrean_entity::enums::{MotionCommand as Mc, PlayScript, PropertyDataId};

            let db = pack();
            let shift = |weenie_class_id, emote_set, field, stored, corrected| EmoteMotionShift {
                weenie_class_id,
                emote_set,
                field,
                stored,
                corrected,
            };
            let changes = emote_motion_shifts(db.base());
            for expected in [
                shift(10980, 72549, F::Motion(0), 0x4300_0119, Mc::MeditateState.0),
                shift(10980, 72550, F::Substyle, 0x4300_0119, Mc::MeditateState.0),
                shift(24588, 89417, F::Motion(1), 0x4300_0117, Mc::CurtseyState.0),
                shift(25682, 49415, F::Motion(0), 0x1300_0116, Mc::WarmHands.0),
            ] {
                assert!(changes.contains(&expected), "{expected:?}");
            }

            let read = |wcid: u32| {
                db.get_weenie(wcid)
                    .unwrap_or_else(|| panic!("{wcid} is in the pack"))
            };
            let set = |w: &empyrean_content::models::world::Weenie, id: u32| {
                w.weenie_properties_emote
                    .iter()
                    .find(|e| e.id == id)
                    .cloned()
                    .unwrap_or_else(|| panic!("set {id}"))
            };
            let motion = |wcid: u32, id: u32, order: u32| {
                set(&read(wcid), id)
                    .weenie_properties_emote_action
                    .iter()
                    .find(|a| a.order == order)
                    .and_then(|a| a.motion)
            };
            let script = |wcid: u32, id: u32, order: u32| {
                set(&read(wcid), id)
                    .weenie_properties_emote_action
                    .iter()
                    .find(|a| a.order == order)
                    .and_then(|a| a.p_script)
            };
            for change in &changes {
                let row = set(&read(change.weenie_class_id), change.emote_set);
                let observed = match change.field {
                    F::Style => row.style,
                    F::Substyle => row.substyle,
                    F::Motion(order) => row
                        .weenie_properties_emote_action
                        .iter()
                        .find(|a| a.order == order)
                        .and_then(|a| a.motion),
                };
                assert_eq!(change.corrected, change.stored + 3, "{change:?}");
                assert_eq!(observed, Some(change.corrected), "{change:?}");
            }
            // changed
            assert_eq!(motion(25682, 49415, 0), Some(Mc::WarmHands.0));
            assert_eq!(motion(24588, 89417, 1), Some(Mc::CurtseyState.0));
            assert_eq!(motion(10980, 72549, 0), Some(Mc::MeditateState.0));
            assert_eq!(set(&read(10980), 72550).substyle, Some(Mc::MeditateState.0));
            // unchanged
            let noir = set(&read(25715), 49446);
            let noir: Vec<u32> = noir
                .weenie_properties_emote_action
                .iter()
                .filter_map(|a| a.motion)
                .collect();
            assert!(
                noir.contains(&Mc::NudgeLeft.0) && noir.contains(&Mc::SitState.0),
                "{noir:#X?}"
            );
            assert_eq!(motion(25715, 49446, 19), Some(Mc::NudgeLeft.0));
            assert_eq!(motion(24578, 729, 0), Some(Mc::ScanHorizon.0));
            assert_eq!(motion(8423, 69879, 0), Some(Mc::MeditateState.0));
            assert_eq!(motion(5772, 7956, 0), Some(Mc::DrudgeDance.0));
            assert_eq!(script(38947, 35844, 2), Some(138));
            assert_eq!(script(40091, 77624, 1), Some(138));
            // Restriction effects retain every value stored in the pack.
            for corrected in db.get_all_weenies() {
                let stored = db
                    .base()
                    .get_stored_weenie(corrected.class_id)
                    .expect("in the pack");
                let restriction = |w: &empyrean_content::models::world::Weenie| {
                    w.weenie_properties_did
                        .iter()
                        .find(|r| r.r#type == PropertyDataId::RestrictionEffect.0)
                        .map(|r| r.value)
                };
                assert_eq!(
                    restriction(&read(stored.class_id)),
                    restriction(&stored),
                    "{}",
                    stored.class_id
                );
            }

            let taunts: Vec<_> = WEENIE_CORRECTIONS
                .iter()
                .filter(|c| matches!(c.stored, Value::EmoteScript(..)))
                .collect();
            assert!(
                !taunts.is_empty(),
                "the correction table exercises taunt scripts"
            );
            for c in taunts {
                let Value::EmoteScript(a, Some(161)) = c.stored else {
                    panic!("{c:?}")
                };
                let kept = db
                    .base()
                    .get_stored_weenie(c.weenie_class_id)
                    .expect("in the pack");
                assert!(
                    stale_corrections(&kept).is_empty(),
                    "{c:?} no longer matches the pack"
                );
                assert_eq!(
                    script(c.weenie_class_id, a.emote_set, a.order),
                    Some(138),
                    "{c:?}"
                );
                let cached = db
                    .get_cached_weenie(c.weenie_class_id)
                    .expect("in the pack");
                let taunt = cached
                    .properties_emote
                    .as_ref()
                    .unwrap()
                    .iter()
                    .find(|e| e.category == empyrean_entity::enums::EmoteCategory::Taunt)
                    .expect("a Taunt set");
                assert_eq!(
                    taunt.properties_emote_action[0].p_script,
                    Some(PlayScript::LevelUp),
                    "{c:?}"
                );
            }
            // One of the family retail was not seen taunting with keeps ACE's value.
            assert_eq!(script(52519, 85961, 0), Some(161));
        }

        /// Every recorded correction applies and is reported.
        #[test]
        fn every_recorded_correction_applies_and_is_reported() {
            use empyrean_content::corrections::report::{CorrectionsReport, EntryState};
            use empyrean_content::corrections::{digest, weenie_corrections, SPELL_CORRECTIONS};

            let db = pack();
            let r = CorrectionsReport::of(db.base());
            let s = r.summary();
            let entries = weenie_corrections().len() + SPELL_CORRECTIONS.len();
            assert_eq!(
                (s.entries, s.applies, s.stale, s.absent),
                (entries, entries, 0, 0),
                "{}",
                r.render()
            );
            assert_eq!(
                (s.play_script_shifts, s.emote_motion_shifts),
                (r.play_script_shifts.len(), r.emote_motion_shifts.len())
            );
            for entry in &r.weenie_entries {
                assert_eq!(entry.state, EntryState::Applies, "{:?}", entry.correction);
            }
            assert_eq!(r.spell_entries.len(), SPELL_CORRECTIONS.len());
            for entry in &r.spell_entries {
                assert_eq!(entry.state, EntryState::Applies, "{:?}", entry.correction);
            }
            assert_eq!(r.digest, digest());
            let text = r.render();
            assert!(text.contains("\nevery entry applies\n"), "{text}");
            assert!(text.contains("  301 axebattle (Battle Axe): PhysicsScript 87 (BreatheLightning) -> 88 (Create)\n"), "{text}");
        }

        /// Divergence: V-weapon-attack-skills
        /// Each weapon ACE has on a retired melee skill and retail was seen attacking with is made
        /// with retail's skill, and with the kind its old skill stood for; its other numbers are
        /// ACE's, and the pack keeps what it stores. The Obsidian Dagger is not one of them and
        /// stays on Light Weapons.
        #[test]
        fn eighteen_weapons_are_made_with_retails_attack_skill() {
            use empyrean_entity::enums::{PropertyInt, Skill, WeaponType};

            let heavy = [23908, 4982, 6294, 528, 6174, 11997, 1427];
            let light = [22216, 8134];
            let finesse = [9026, 12029, 527, 10765, 1951, 8526, 6877, 535, 538];
            let weapons = [
                (Skill::HeavyWeapons, &heavy[..]),
                (Skill::LightWeapons, &light[..]),
                (Skill::FinesseWeapons, &finesse[..]),
            ];
            let retired = [
                (Skill::Axe, WeaponType::Axe),
                (Skill::Dagger, WeaponType::Dagger),
                (Skill::Mace, WeaponType::Mace),
                (Skill::Spear, WeaponType::Spear),
                (Skill::Staff, WeaponType::Staff),
                (Skill::Sword, WeaponType::Sword),
                (Skill::UnarmedCombat, WeaponType::Unarmed),
            ];
            let h = world();
            let db = pack();
            let made = |wcid: u32| {
                CtorEnv::with_world(&h.w, |env| {
                    let g = ObjectGuid::new(0x8000_0000 | wcid);
                    factory::create_new_world_object_by_wcid(env, wcid, g)
                })
                .expect("the weenie")
                .weapon_skill()
            };
            let ints = |w: &empyrean_content::models::world::Weenie| -> Vec<(u16, i32)> {
                w.weenie_properties_int
                    .iter()
                    .map(|r| (r.r#type, r.value))
                    .collect()
            };
            let mut seen = 0;
            for (skill, wcids) in weapons {
                for &wcid in wcids {
                    assert_eq!(made(wcid), skill, "{wcid}");
                    let stored = db.base().get_stored_weenie(wcid).expect("in the pack");
                    let mut want = ints(&stored);
                    let row = want
                        .iter_mut()
                        .find(|r| r.0 == PropertyInt::WeaponSkill.0)
                        .expect("a stored skill");
                    let old = retired.iter().find(|r| r.0 .0 == row.1);
                    let kind = old.expect("a retired skill").1;
                    row.1 = skill.0;
                    let stored_kind = want.iter().find(|r| r.0 == PropertyInt::WeaponType.0);
                    if wcid == 23908 {
                        assert_eq!(stored_kind.map(|r| r.1), Some(kind.0), "the Assault Axe");
                    } else {
                        assert_eq!(stored_kind, None, "{wcid}");
                        want.push((PropertyInt::WeaponType.0, kind.0));
                    }
                    let mut read = ints(&db.get_weenie(wcid).expect("in the pack"));
                    want.sort_unstable();
                    read.sort_unstable();
                    assert_eq!(read, want, "{wcid}: only the skill and kind change");
                    seen += 1;
                }
            }
            assert_eq!(seen, 18);
            assert_eq!(made(8788), Skill::LightWeapons, "the Obsidian Dagger");
        }

        /// Divergence: V559
        /// Every creature and summoned pet in the Deception tables reads with the value retail
        /// gave it, and one made in the world rolls against it; the pack keeps what it stores. A
        /// pet of a tier no pet was measured at keeps its own.
        #[test]
        fn creatures_read_with_retails_deception() {
            use empyrean_content::corrections::deception;
            use empyrean_entity::enums::Skill;
            use empyrean_world::world_objects::world_object_magic::creature_get_creature_skill_current;

            let db = pack();
            let mut rows = deception::parse(deception::TABLE).expect("the table reads");
            rows.extend(deception::parse_pets(deception::PET_TABLE).expect("the pet table reads"));
            for row in &rows {
                let read = db
                    .get_cached_weenie(row.weenie_class_id)
                    .unwrap_or_else(|| panic!("{row:?} is in the pack"));
                let level = read
                    .properties_skill
                    .as_ref()
                    .and_then(|s| s.get(&Skill::Deception))
                    .map(|s| s.init_level + u32::from(s.level_from_pp));
                assert_eq!(level, Some(row.retail), "{row:?}");
                let stored = db
                    .base()
                    .get_stored_weenie(row.weenie_class_id)
                    .expect("in the pack");
                let kept = stored
                    .weenie_properties_skill
                    .iter()
                    .find(|r| i32::from(r.r#type) == Skill::Deception.0)
                    .map(|r| r.init_level + u32::from(r.level_from_pp));
                assert_eq!(kept, row.stored, "the pack keeps its value: {row:?}");
            }

            // Elite Guardian (none stored), Iron Golem (80 stored), a level-125 golem no assessment
            // measured (430 stored) and a level-50 one (310, kept), made in the world.
            let mut h = world();
            for (wcid, retail) in [(34615, 250), (197, 140), (48881, 120), (49059, 310)] {
                let g = ObjectGuid::new(0x8000_0000 | wcid);
                let o = CtorEnv::with_world(&h.w, |env| {
                    factory::create_new_world_object_by_wcid(env, wcid, g)
                })
                .expect("the weenie");
                h.w.objects.insert(o).expect("a fresh guid");
                assert_eq!(
                    creature_get_creature_skill_current(&mut h.w, g, Skill::Deception),
                    retail,
                    "{wcid}"
                );
            }
        }

        /// Divergence: V559
        /// Every creature in the body armor table reads with the body retail showed at the nine
        /// places, and one made in the world shows retail's armor levels when assessed; the pack
        /// keeps what it stores.
        #[test]
        fn creatures_read_with_retails_body_armor() {
            use empyrean_content::corrections::body_armor;
            use empyrean_entity::enums::CombatBodyPart;
            use empyrean_world::network::structure::appraise_info::appraise_info_new;

            let db = pack();
            let rows = body_armor::parse(body_armor::TABLE).expect("the table reads");
            for row in &rows {
                let read = db
                    .get_cached_weenie(row.weenie_class_id)
                    .unwrap_or_else(|| panic!("{row:?} is in the pack"));
                let parts = read.properties_body_part.as_ref().expect("a body");
                for (k, want) in row.corrected.iter().enumerate() {
                    let place = CombatBodyPart(i32::try_from(k).unwrap());
                    assert_eq!(parts.get(&place).map(|p| p.base_armor), *want, "{row:?}");
                }
                let stored = db
                    .base()
                    .get_stored_weenie(row.weenie_class_id)
                    .expect("in the pack");
                for (k, want) in row.stored.iter().enumerate() {
                    let kept = stored
                        .weenie_properties_body_part
                        .iter()
                        .find(|p| usize::from(p.key) == k)
                        .map(|p| p.base_armor);
                    assert_eq!(kept, *want, "the pack keeps its body: {row:?}");
                }
            }

            // Olthoi Worker, Banderling Scout, Male Tusker and Crystal Lord wear nothing: assessed,
            // they show retail's readout, the Crystal Lord's -300 at every place as it is.
            let mut h = world();
            for wcid in [3, 6, 11, 35124] {
                let row = rows
                    .iter()
                    .find(|r| r.weenie_class_id == wcid)
                    .expect("in the table");
                let g = ObjectGuid::new(0x8000_0000 | wcid);
                let o = CtorEnv::with_world(&h.w, |env| {
                    factory::create_new_world_object_by_wcid(env, wcid, g)
                })
                .expect("the weenie");
                h.w.objects.insert(o).expect("a fresh guid");
                let levels = appraise_info_new(&mut h.w, g, ObjectGuid::new(0x5000_0001), true)
                    .armor_levels
                    .expect("armor levels");
                let shown = [
                    levels.head,
                    levels.chest,
                    levels.abdomen,
                    levels.upper_arm,
                    levels.lower_arm,
                    levels.hand,
                    levels.upper_leg,
                    levels.lower_leg,
                    levels.foot,
                ]
                .map(u32::cast_signed);
                assert_eq!(shown, row.readout, "{wcid}");
            }
        }

        /// Divergence: V559
        /// A creature retail never showed armor levels for had none at all: assessed on an
        /// end-of-retail world, a Crystal Golem (stored at -250 everywhere), a Thieving Thrungus
        /// (50) and a Young Olthoi (50 at the head) show none.
        #[test]
        fn a_crystal_golem_assessed_shows_no_armor_levels() {
            use empyrean_world::network::structure::appraise_info::appraise_info_new;

            let mut h = world();
            assert_eq!(pack().base().pack().era(), empyrean_common::era::EraId::Eor);
            for wcid in [14800, 29333, 29332] {
                let g = ObjectGuid::new(0x8000_0000 | wcid);
                let o = CtorEnv::with_world(&h.w, |env| {
                    factory::create_new_world_object_by_wcid(env, wcid, g)
                })
                .expect("the weenie");
                h.w.objects.insert(o).expect("a fresh guid");
                let shown = appraise_info_new(&mut h.w, g, ObjectGuid::new(0x5000_0001), true);
                assert!(shown.creature_profile.is_some(), "{wcid} is assessed");
                assert!(
                    shown.armor_levels.is_none(),
                    "{wcid}: {:?}",
                    shown.armor_levels
                );
            }
        }

        /// V327 on real content (V327): the Brewmaster's Bible pieces, Tusker Spit and the Healing
        /// Machine Base are created with the ItemType retail gave them
        /// in the retail captures, and the pieces
        /// retail made CraftCookingBase still count as crafting ingredients when dropped on death.
        #[test]
        fn corrected_items_are_created_with_retails_item_type() {
            use empyrean_entity::enums::ItemType;
            use empyrean_world::entity::death_item::{DeathItem, DeathItemCategory};

            let h = world();
            let cases = [
                (29065, ItemType::CraftCookingBase), // Healing Machine Base
                (29204, ItemType::CraftCookingBase), // Tusker Spit
                (29205, ItemType::Misc),             // Brewmaster's Front Cover
                (29206, ItemType::Misc),             // Brewmaster's Back Cover
                (29207, ItemType::Misc),             // Brewmaster's Pages
                (29208, ItemType::CraftCookingBase), // Brewmaster's Spine
                (29209, ItemType::CraftCookingBase), // Incomplete Brewmaster's Bible
                (29210, ItemType::CraftCookingBase), // Nearly Complete Brewmaster's Bible
            ];
            for (wcid, retail) in cases {
                let g = ObjectGuid::new(0x8000_0000 | wcid);
                let o = CtorEnv::with_world(&h.w, |env| {
                    factory::create_new_world_object_by_wcid(env, wcid, g)
                })
                .expect("the weenie");
                assert_eq!(o.item_type(), retail, "{wcid}");
                let category = if retail == ItemType::Misc {
                    DeathItemCategory::Misc
                } else {
                    DeathItemCategory::CraftingIngredient
                };
                assert_eq!(DeathItem::get_category(o.item_type()), category, "{wcid}");
            }
        }
    }
}
