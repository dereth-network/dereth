//! Not ACE (V-second-heritage-skills): a heritage's two sets of free skills. Each heritage starts
//! with the first, the creation table's. A world can give it a second (`[[heritage-skill]]` rows
//! with `second = true`, `dereth_assets::creation_rows`), and the `SetAltRacialSkills` emote, which
//! ACE leaves empty, swaps a character between them. `AlternateRacialSkills` keeps which it has.
//!
//! The sets end with the consolidation of the weapon skills: a character on its second set is then
//! refunded by it (`player_migrations::training`).

use dereth_assets::creation_rows::{CreationRow, SecondSkills};
use dereth_assets::tables::CharGen;
use dereth_rules::chargen::{default_skill_class, skill_costs, SkillAdvancementClass as Start};
use empyrean_common::dotnet::CsCast;
use empyrean_entity::enums::{ChatMessageType, PropertyInt, Skill, SkillAdvancementClass as Sac};
use empyrean_entity::ObjectGuid;

use crate::entity::offline_player::OfflinePlayer;
use crate::network::game_messages::messages::{
    game_message_private_update_property_int::game_message_private_update_property_int,
    game_message_private_update_skill::game_message_private_update_skill,
    game_message_system_chat::game_message_system_chat,
};
use crate::world_objects::player_skills::{
    augmentation_skill, send, specialize_skill_with, train_skill_with,
};
use crate::world_objects::player_xp::refund_xp;
use crate::world_objects::world_object::WorldObject;
use crate::World;

/// The second sets of a world's heritages.
#[derive(Debug)]
pub struct SecondSets {
    skills: SecondSkills,
    /// The creation table with each second set in its first set's place.
    table: CharGen,
}

/// A character's heritage, and which of its two sets of free skills it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    pub heritage: Option<i32>,
    pub second: bool,
}

impl From<&WorldObject> for Origin {
    fn from(o: &WorldObject) -> Self {
        Self {
            heritage: o.heritage(),
            second: is_second(o.get_property(PropertyInt::AlternateRacialSkills)),
        }
    }
}

impl From<&OfflinePlayer> for Origin {
    fn from(o: &OfflinePlayer) -> Self {
        Self {
            heritage: o.heritage(),
            second: is_second(o.get_property(PropertyInt::AlternateRacialSkills)),
        }
    }
}

fn is_second(alternate: Option<i32>) -> bool {
    alternate.is_some_and(|v| v != 0)
}

/// The second sets the world's rows make over its creation table; `None` when it has none, or has
/// no creation or skill table.
fn read(w: &World) -> Option<SecondSets> {
    let portal = w.dats.portal_dat();
    let (table, names) = (portal.try_char_gen()?, portal.try_skill_table()?);
    let mut rows = Vec::new();
    for r in w.content.get_world_table_rows() {
        match CreationRow::read_file(&r.rows) {
            Ok(file) => rows.extend(file),
            Err(e) => {
                log::error!(
                    "{}: {e}. The world has no second heritage skills.",
                    r.item()
                );
                return None;
            }
        }
    }
    match table.second_skills(&rows, &|name| names.skill_named(name)) {
        Ok(skills) if skills.is_empty() => None,
        Ok(skills) => Some(SecondSets {
            table: table.with_second_skills(&skills),
            skills,
        }),
        Err((_, e)) => {
            log::error!("The world's second heritage skills: {e}. It has none.");
            None
        }
    }
}

fn sets(w: &World) -> Option<&SecondSets> {
    w.second_heritage_skills
        .get_or_init(|| read(w).map(Box::new))
        .as_deref()
}

/// The second set of `heritage`, each skill with its costs to train and to specialize.
#[must_use]
pub fn second_set(w: &World, heritage: Option<i32>) -> Option<&[(u32, i32, i32)]> {
    let key: u32 = heritage?.cs_cast();
    sets(w)?.skills.get(&key).map(Vec::as_slice)
}

/// The creation table whose costs and free skills `who` follows: the world's, or on its heritage's
/// second set the one that has it. The sets are gone once the weapon skills are consolidated.
#[must_use]
pub fn creation_table(w: &World, who: Origin) -> Option<&CharGen> {
    if who.second && !w.era.features.consolidated_weapon_skills {
        if let Some(s) = sets(w) {
            return Some(&s.table);
        }
    }
    w.dats.portal_dat().try_char_gen().map(|t| &**t)
}

/// What the swap does to one skill.
struct Change {
    skill: Skill,
    was: Start,
    becomes: Start,
    /// The credits a trained and a specialized one had cost.
    paid: (i32, i32),
}

/// Each skill the two sets start `who` at differently.
fn changes(w: &World, who: Origin) -> Option<Vec<Change>> {
    let heritage: u32 = who.heritage?.cs_cast();
    let other = Origin {
        second: !who.second,
        ..who
    };
    let names = w.dats.portal_dat().try_skill_table()?;
    let (from, to) = (creation_table(w, who)?, creation_table(w, other)?);
    Some(
        names
            .skills
            .keys()
            .filter_map(|&id| {
                let was = default_skill_class(from, names, heritage, id);
                let becomes = default_skill_class(to, names, heritage, id);
                (was != becomes).then(|| Change {
                    skill: Skill(id.cs_cast()),
                    was,
                    becomes,
                    paid: skill_costs(from, names, heritage, id),
                })
            })
            .collect(),
    )
}

/// Takes `change`'s skill away, giving back the experience and the credits spent on it, then
/// starts it at what the other set gives.
fn restart(w: &mut World, this: ObjectGuid, change: &Change) {
    let by_augmentation = augmentation_skill(w, change.skill);
    let Some(o) = w.objects.get_mut(this) else {
        return;
    };
    let Some(cs) = o.get_creature_skill(change.skill, true) else {
        return;
    };
    let had = cs.advancement_class(o);
    let spent = cs.experience_spent(o);
    // An augmentation's specialization cost no credits, and stays the character's.
    let paid = match had {
        Sac::Specialized if !by_augmentation => change.paid.1,
        Sac::Trained | Sac::Specialized => change.paid.0,
        _ => 0,
    };
    cs.set_advancement_class(o, Sac::Untrained);
    cs.set_init_level(o, 0);
    cs.set_ranks(o, 0);
    cs.set_experience_spent(o, 0);
    let credits = o.available_skill_credits().map(|c| c + paid.max(0));
    o.set_available_skill_credits(credits);
    if spent > 0 {
        refund_xp(w, this, i64::from(spent));
    }
    if matches!(change.becomes, Start::Trained | Start::Specialized) {
        train_skill_with(w, this, change.skill, 0, false);
        if change.becomes == Start::Specialized {
            specialize_skill_with(w, this, change.skill, 0, false);
        }
    }
    let Some(o) = w.objects.get_mut(this) else {
        return;
    };
    let credits = o.available_skill_credits().unwrap_or(0);
    let mut messages = vec![
        game_message_private_update_skill(o, cs),
        game_message_private_update_property_int(o, PropertyInt::AvailableSkillCredits, credits),
    ];
    if had >= Sac::Trained {
        let text = format!(
            "Your {} {} skill has been removed.  All the experience and skill credits that you spent on this skill have been refunded to you.",
            had.to_dotnet_string().to_lowercase(),
            change.skill.to_sentence()
        );
        messages.push(game_message_system_chat(&text, ChatMessageType::Broadcast));
    }
    send(w, this, messages);
}

/// Swaps the player between its heritage's two sets of free skills: those of the set it has are
/// taken away and those of the other given, with the experience and the credits spent on either
/// returned. Nothing happens in a world that gives the heritage no second set, or where the weapon
/// skills are consolidated.
pub fn swap(w: &mut World, this: ObjectGuid) -> bool {
    let Some(who) = w.objects.get(this).map(Origin::from) else {
        return false;
    };
    if w.era.features.consolidated_weapon_skills || second_set(w, who.heritage).is_none() {
        return false;
    }
    let Some(changes) = changes(w, who) else {
        return false;
    };
    let alternate = i32::from(!who.second);
    if let Some(o) = w.objects.get_mut(this) {
        o.set_property(PropertyInt::AlternateRacialSkills, alternate);
    }
    let (gone, given): (Vec<_>, Vec<_>) = changes
        .iter()
        .partition(|c| (c.was as u8) > (c.becomes as u8));
    for change in gone {
        restart(w, this, change);
    }
    let text = if who.second {
        "Changing your secondary racial skills to primary racial skills."
    } else {
        "Changing your primary racial skills to secondary racial skills."
    };
    send(
        w,
        this,
        [game_message_system_chat(text, ChatMessageType::Broadcast)],
    );
    for change in given {
        restart(w, this, change);
    }
    true
}
