//! Divergence: V-masked-weapon-amounts, V-one-description, V-open-lock-difficulty
//! What a player is told about a thing it looks at.
//! Fixture: synthetic dats and isolated world state.

use std::sync::Arc;

use empyrean_content::models::world::Weenie;
use empyrean_content::MemContent;
use empyrean_entity::enums::{
    PropertyBool, PropertyDataId, PropertyFloat, PropertyInt, PropertyString, WeenieType,
};
use empyrean_testkit::land;
use empyrean_world::factories::world_object_factory::create_new_world_object_by_wcid_in_world;
use empyrean_world::network::structure::appraise_info::{appraise_info_new, AppraiseInfo};

use crate::monsters::monster_ai::{CLOSE_SPELL, H, PLAYER};

const THING: u32 = 100;

fn weenie(name: &str, weenie_type: WeenieType) -> Weenie {
    Weenie::new(THING, name, weenie_type)
        .with_string(PropertyString::Name, name)
        .with_did(PropertyDataId::Setup, land::TEST_SETUP)
}

/// What a player reads about one of these, made fresh.
fn looked_at(kind: Weenie) -> AppraiseInfo {
    let mut h = H::new();
    h.w.content = Arc::new(MemContent::new().weenie(kind));
    h.player(10.0, 10.0);
    let thing = create_new_world_object_by_wcid_in_world(&mut h.w, THING).expect("a thing");
    let id = thing.guid;
    h.w.objects.insert(thing).expect("a new object");
    appraise_info_new(&mut h.w, id, PLAYER, true)
}

fn text(info: &AppraiseInfo, which: PropertyString) -> Option<&str> {
    info.properties_string.get(&which).map(String::as_str)
}

/// A scroll says which spell is on it and what the spell does, whatever its own row says.
#[test]
fn a_scroll_reads_as_its_spell() {
    let row = "When learned, this spell does something.";
    let scroll = weenie("Scroll", WeenieType::Scroll)
        .with_did(PropertyDataId::Spell, CLOSE_SPELL)
        .with_string(PropertyString::LongDesc, row);
    assert_eq!(
        text(&looked_at(scroll), PropertyString::LongDesc),
        Some("Inscribed spell: Close Bolt\nSends a bolt a short way.")
    );
    // a spell that the spell table hasn't got leaves the row's text
    let unknown = weenie("Scroll", WeenieType::Scroll)
        .with_did(PropertyDataId::Spell, 60_000)
        .with_string(PropertyString::LongDesc, row);
    assert_eq!(
        text(&looked_at(unknown), PropertyString::LongDesc),
        Some(row)
    );
}

/// Divergence: V-one-description
/// A thing with a long description is told by that alone; the short one is for a thing without.
#[test]
fn a_short_description_is_sent_only_without_a_long_one() {
    let short =
        || weenie("Note", WeenieType::Generic).with_string(PropertyString::ShortDesc, "A note.");
    let info = looked_at(short());
    assert_eq!(text(&info, PropertyString::ShortDesc), Some("A note."));
    let info = looked_at(short().with_string(PropertyString::LongDesc, "A long note."));
    assert_eq!(text(&info, PropertyString::ShortDesc), None);
    assert_eq!(text(&info, PropertyString::LongDesc), Some("A long note."));
}

/// Divergence: V-masked-weapon-amounts
/// A weapon says that it strikes harder or cleaves, as 1.0, and never by how much; one that does
/// neither says nothing of it.
#[test]
fn a_weapons_special_strikes_are_told_without_their_amounts() {
    let amounts = [
        PropertyFloat::CriticalFrequency,
        PropertyFloat::CriticalMultiplier,
        PropertyFloat::IgnoreArmor,
        PropertyFloat::ResistanceModifier,
    ];
    let mut special = weenie("Axe", WeenieType::MeleeWeapon);
    for amount in amounts {
        special = special.with_float(amount, 0.32);
    }
    let (special, plain) = (
        looked_at(special),
        looked_at(weenie("Axe", WeenieType::MeleeWeapon)),
    );
    for amount in amounts {
        assert_eq!(special.properties_float.get(&amount), Some(&1.0));
        assert_eq!(plain.properties_float.get(&amount), None);
    }
}

/// Divergence: V-open-lock-difficulty
/// A chest that locks itself again tells how hard its lock is while it stands unlocked too. One
/// that never locks says nothing of a lock, or its reader would take the number for a bonus.
#[test]
fn an_open_lock_still_tells_its_difficulty() {
    let chest = |locked: bool, locks: bool| {
        let info = looked_at(
            weenie("Chest", WeenieType::Chest)
                .with_int(PropertyInt::ResistLockpick, 150)
                .with_bool(PropertyBool::Locked, locked)
                .with_bool(PropertyBool::DefaultLocked, locks),
        );
        (
            info.properties_bool.get(&PropertyBool::Locked).copied(),
            info.properties_int
                .get(&PropertyInt::ResistLockpick)
                .copied(),
            info.properties_int
                .contains_key(&PropertyInt::AppraisalLockpickSuccessPercent),
        )
    };
    assert_eq!(chest(true, true), (Some(true), Some(150), true));
    assert_eq!(chest(false, true), (Some(false), Some(150), true));
    let never =
        looked_at(weenie("Chest", WeenieType::Chest).with_int(PropertyInt::ResistLockpick, 150));
    assert!(!never.properties_bool.contains_key(&PropertyBool::Locked));
    assert!(!never
        .properties_int
        .contains_key(&PropertyInt::ResistLockpick));
}
