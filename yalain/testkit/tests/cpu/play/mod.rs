//! Playing: creatures, fights and deaths, missiles, quests, skills, trade, what people say and the
//! rolls; heals, buffs and effects; crafting and butchery; the basic attacks of each weapon.

mod airborne;
mod aligned_creatures;
mod allegiance;
mod allegiance_halls;
mod allegiance_management;
mod areas;
mod armor;
mod attack_speed;
mod attacks_on_people;
mod auras;
mod barrels_and_turrets;
mod binding;
mod books;
mod bought_untrainings;
mod butchery;
mod chained_effects;
mod chests;
mod combinations;
mod companions;
mod concealing;
mod conservation;
mod corpse_finds;
mod corpse_profiles;
mod corpse_rights;
mod corpse_rot;
mod countdowns;
mod crafting;
mod creature_areas;
mod creature_effects;
mod creature_foes;
mod creature_skill_effects;
mod creature_tactics;
mod creature_weapons;
mod creatures;
mod death_spawns;
mod death_treasures;
mod defended_devices;
mod doors;
mod drops;
mod dye_plants;
mod dying;
mod effect_grants;
mod effects;
mod escorts;
mod events;
mod experience;
mod failure_events;
mod falls;
mod fellowships;
mod fights;
mod focus;
mod focus_away;
mod follow;
mod forces;
mod gives;
mod guarded_objects;
mod hands;
mod hazards;
mod heal_scales;
mod hero_perks;
mod holds;
mod integrity;
mod interactions;
mod item_effects;
mod item_lives;
mod item_reuse;
mod items;
mod kill_quests;
mod kingdom_points;
mod kingdoms;
mod level_ups;
mod levers;
mod logging_off;
mod lying_client;
mod made_chests;
mod made_portals;
mod makes;
mod map_trips;
mod maps;
mod market;
mod marks;
mod master_camps;
mod mining;
mod missiles;
mod mounts;
mod next_target;
mod offerings;
mod own_requests;
mod pack;
mod pack_rat;
mod paper_doll;
mod patrols;
mod people_routes;
mod people_turn;
mod perk_effects;
mod pet_kinds;
mod pet_skills;
mod pets;
mod picked_effects;
mod placings;
mod plant_care;
mod player_fights;
mod popups;
mod portal_doors;
mod puzzles;
mod quest_fail_flags;
mod quest_uses;
mod quests;
mod raised_for_good;
mod ratings;
mod recalls;
mod recipe_lines;
mod regeneration;
mod reported_places;
mod resting;
mod resurrections;
mod rounds;
mod rules;
mod safe_passage;
mod sequences;
mod shifting_objects;
mod skill_aims;
mod skill_focus;
mod skill_grants;
mod skill_resets;
mod skills;
mod specials;
mod stack_numbers;
mod step_waits;
mod storms;
mod story;
mod summoned_portals;
mod swimming;
mod talk;
mod tallies;
mod thrown_misses;
mod trade;
mod trading;
mod treasure_pools;
mod treasure_values;
mod two_blows;
mod untraining;
mod vaults;
mod vitae_healing;
mod wanting_objects;
mod watchers;
mod weapons;
mod wearing;
mod workshops;
mod worn_effects;
mod wounded;

/// What a client was told of its experience: a chat-window text (its string id, with the
/// experience it names, if any), or a new total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Told {
    Text(u32, Option<u64>),
    Total(u64),
}

/// What a client was told of its experience since `from`, in the order the server sent it.
pub(crate) fn experience(h: &yalain_testkit::Harness, b: usize, from: usize) -> Vec<Told> {
    use auberean_protocol::ServerMessage;
    use auberean_script::native_object::VariableValue;
    use yalain_world::calls::Node;
    use yalain_world::progress::{q, var};
    h.sent_messages(b, from)
        .iter()
        .filter_map(|m| match m {
            ServerMessage::PlayerCall(c)
                if c.function.0 == yalain_world::session::function::SHOW_TEXT =>
            {
                let v = c
                    .args
                    .as_ref()
                    .and_then(|a| yalain_world::calls::values(&a.0).ok())
                    .unwrap_or_default();
                v.iter().find_map(|x| match x.root() {
                    Some(Node::TextInfo(t)) => Some(Told::Text(
                        t.string_id,
                        t.variables.iter().find_map(|v| match v.value {
                            VariableValue::Long(n) if v.id == var::XP => Some(n),
                            _ => None,
                        }),
                    )),
                    _ => None,
                })
            }
            ServerMessage::UpdateLongInt(x) if x.quality == q::TOTAL_XP => {
                Some(Told::Total(x.value))
            }
            _ => None,
        })
        .collect()
}
