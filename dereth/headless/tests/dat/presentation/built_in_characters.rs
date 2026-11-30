//! The character `enter` creates on a world is one that world's own creation takes: on a
//! February 2005 world, whose skills are the weapon skills from before their merging, and at the
//! end of retail.
//! Fixture: the shipped retail DAT records and the February 2005 ones.
//!
//! Behaviour: none (this client's own built-in characters)

use dereth_client_sdk::assets::tables::{CharGen, SkillTable};
use dereth_client_sdk::assets::Decode as _;
use dereth_client_sdk::contract::pregame::CharGenResultData;
use dereth_client_sdk::dat::RetailDatStore;
use dereth_client_sdk::primitives::{AssetSource as _, DataId, EraId};
use dereth_client_sdk::rules::chargen::{
    default_skill_class, skill_credits_used, SkillAdvancementClass,
};
use dereth_headless::run::character_for;
use dereth_headless::script::Role;

/// The world's character-creation and skill tables, as its creation reads them.
fn tables(store: &RetailDatStore) -> (CharGen, SkillTable) {
    let read = |id: u32| store.read(DataId(id)).expect("the table is in the files");
    let cg = CharGen::decode_payload_in(store.era(), DataId(0x0E00_0002), &read(0x0E00_0002))
        .expect("the character-creation table decodes");
    let skills =
        SkillTable::decode_payload_in(store.era(), DataId(0x0E00_0004), &read(0x0E00_0004))
            .expect("the skill table decodes");
    (cg, skills)
}

/// What a world drawn from `store` refuses in `c`, by its own tables: a trained skill it doesn't
/// have, a skill its heritage gets for nothing left below, more skill credits than the heritage
/// has, or attributes out of bounds.
fn refusals(store: &RetailDatStore, c: &CharGenResultData) -> Vec<String> {
    let (cg, skills) = tables(store);
    let heritage = c.heritage_group;
    let mut out = Vec::new();
    let mut levels = Vec::new();
    for (skill, &class) in (0u32..).zip(&c.skill_advancement_classes) {
        let floor = default_skill_class(&cg, &skills, heritage, skill);
        if class >= 2 && floor == SkillAdvancementClass::Inactive {
            out.push(format!(
                "skill {skill} is trained and the world has no such skill"
            ));
        }
        if floor as i32 >= SkillAdvancementClass::Trained as i32 && class < floor as i32 {
            out.push(format!(
                "skill {skill} is below {floor:?}, which it gets for nothing"
            ));
        }
        levels.push(match class {
            3 => SkillAdvancementClass::Specialized,
            2 => SkillAdvancementClass::Trained,
            1 => SkillAdvancementClass::Untrained,
            _ => SkillAdvancementClass::Inactive,
        });
    }
    let group = &cg.heritage_groups[&heritage];
    let used = skill_credits_used(&cg, &skills, heritage, &levels);
    if used > i32::try_from(group.skill_credits).expect("credits") {
        out.push(format!("{used} skill credits, of {}", group.skill_credits));
    }
    let attributes = [
        c.strength,
        c.endurance,
        c.coordination,
        c.quickness,
        c.focus,
        c.self_,
    ];
    if attributes.iter().any(|a| !(10..=100).contains(a))
        || attributes.iter().sum::<i32>() > i32::try_from(group.attribute_credits).expect("credits")
    {
        out.push(format!("attributes {attributes:?}"));
    }
    out
}

#[test]
fn a_february_2005_world_takes_the_built_in_soldier_and_caster() {
    let store = dereth_client_sdk::dat::testing::open_classic_store_or_fail();
    let soldier = character_for(&store, Some(EraId::Infiltration), "Pell", Role::Any);
    assert_eq!(refusals(&store, &soldier), Vec::<String>::new());
    assert_eq!(
        (
            soldier.skill_advancement_classes[44],
            soldier.skill_advancement_classes[11]
        ),
        (0, 2),
        "Sword, not Heavy Weapons"
    );
    let caster = character_for(&store, Some(EraId::Infiltration), "Pell", Role::Mage);
    assert_eq!(refusals(&store, &caster), Vec::<String>::new());
    assert_eq!(caster.skill_advancement_classes[34], 2, "War Magic");
    // With no era named, the files the world is drawn from say what it offers.
    assert_eq!(character_for(&store, None, "Pell", Role::Any), soldier);
}

#[test]
fn a_world_at_the_end_of_retail_takes_the_built_in_soldier_and_caster() {
    let store = dereth_client_sdk::dat::testing::open_store_or_fail();
    for era in [Some(EraId::Eor), Some(EraId::NewDereth), None] {
        let soldier = character_for(&store, era, "Pell", Role::Any);
        assert_eq!(refusals(&store, &soldier), Vec::<String>::new(), "{era:?}");
        assert_eq!(
            soldier.skill_advancement_classes[44], 2,
            "{era:?}: Heavy Weapons"
        );
        let caster = character_for(&store, era, "Pell", Role::Mage);
        assert_eq!(refusals(&store, &caster), Vec::<String>::new(), "{era:?}");
    }
}
