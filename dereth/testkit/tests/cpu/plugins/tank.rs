//! The Tank sample against VTank: its `/vt` commands, Force Buff, pause, targeting, debuffs,
//! melee, ghosts, routes, looting and buffing, each run from `dereth/plugins/tank` in a scripted
//! world, as VTank's public documentation says VTank does each.

use dereth_client_net::client_session::SessionEvent;
use dereth_plugin_host::PluginFiles;
use dereth_primitives::ObjectId;
use dereth_rules::slots::loc;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{read_package, ui_event, PluginRun, ScriptedObject, SCRIPTED_PLAYER};

use super::{samples, SharedFiles};

dereth_testkit::scenarios! {
    scenario_the_tank_equips_and_fights_in_the_selected_combat_style => the_tank_equips_and_fights_in_the_selected_combat_style ["plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style"],
    scenario_the_tank_favors_melee_threats_and_wounded_monsters => the_tank_favors_melee_threats_and_wounded_monsters ["plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters"],
    scenario_the_tank_exports_character_status_only_when_enabled => the_tank_exports_character_status_only_when_enabled ["plugins.samples.the-tank-exports-character-status-only-when-enabled"],
    scenario_the_tank_answers_vtanks_meta_and_profile_commands => the_tank_answers_vtanks_meta_and_profile_commands ["plugins.samples.the-tank-answers-vtanks-meta-and-profile-commands"],
    scenario_the_tank_force_buffs_every_buff_once_held_by_a_pause_and_ended_by_a_cancel => the_tank_force_buffs_every_buff_once_held_by_a_pause_and_ended_by_a_cancel ["plugins.samples.the-tank-force-buffs-every-buff-once-held-by-a-pause-and-ended-by-a-cancel"],
    scenario_the_tank_keeps_a_keep_up_to_rules_items_until_the_pack_holds_its_count => the_tank_keeps_a_keep_up_to_rules_items_until_the_pack_holds_its_count ["plugins.samples.the-tank-keeps-a-keep-up-to-rules-items-until-the-pack-holds-its-count"],
    scenario_the_tank_waits_at_a_checkpoint_until_the_server_places_it_there => the_tank_waits_at_a_checkpoint_until_the_server_places_it_there ["plugins.samples.the-tank-waits-at-a-checkpoint-until-the-server-places-it-there"],
    scenario_the_tank_uses_an_npc_until_it_speaks_and_a_use_npc_waypoints_npc_once => the_tank_uses_an_npc_until_it_speaks_and_a_use_npc_waypoints_npc_once ["plugins.samples.the-tank-uses-an-npc-until-it-speaks-and-a-use-npc-waypoints-npc-once"],
    scenario_the_tank_reads_the_unknown_scrolls_it_can_learn => the_tank_reads_the_unknown_scrolls_it_can_learn ["plugins.samples.the-tank-reads-the-unknown-scrolls-it-can-learn"],
    scenario_the_tanks_monster_expressions_read_species_health_shield_and_settings => the_tanks_monster_expressions_read_species_health_shield_and_settings ["plugins.samples.the-tanks-monster-expressions-read-species-health-shield-and-settings"],
    scenario_the_tank_picks_its_target_by_turning_or_range_and_the_players_selection => the_tank_picks_its_target_by_turning_or_range_and_the_players_selection ["plugins.samples.the-tank-picks-its-target-by-turning-or-range-and-the-players-selection"],
    scenario_the_tank_debuffs_each_monster_first_with_its_extra_vuln_and_recasts_before_they_end => the_tank_debuffs_each_monster_first_with_its_extra_vuln_and_recasts_before_they_end ["plugins.samples.the-tank-debuffs-each-monster-first-with-its-extra-vuln-and-recasts-before-they-end"],
    scenario_the_tank_times_an_item_buff_by_the_characters_age => the_tank_times_an_item_buff_by_the_characters_age ["plugins.samples.the-tank-times-an-item-buff-by-the-characters-age"],
    scenario_the_tank_pauses_and_resumes_its_run_where_it_was => the_tank_pauses_and_resumes_its_run_where_it_was ["plugins.samples.the-tank-pauses-and-resumes-its-run-where-it-was"],
    scenario_the_tank_tries_a_corpse_that_will_not_open_again_then_leaves_it => the_tank_tries_a_corpse_that_will_not_open_again_then_leaves_it ["plugins.samples.the-tank-tries-a-corpse-that-will-not-open-again-then-leaves-it"],
    scenario_the_tank_runs_a_reversed_route_backwards_and_stops_navigating_far_off_it => the_tank_runs_a_reversed_route_backwards_and_stops_navigating_far_off_it ["plugins.samples.the-tank-runs-a-reversed-route-backwards-and-stops-navigating-far-off-it"],
    scenario_the_tank_swings_at_the_power_its_weapon_recklessness_and_attack_bar_say => the_tank_swings_at_the_power_its_weapon_recklessness_and_attack_bar_say ["plugins.samples.the-tank-swings-at-the-power-its-weapon-recklessness-and-attack-bar-say"],
    scenario_the_tank_leaves_a_ghost_monster_alone_for_good => the_tank_leaves_a_ghost_monster_alone_for_good ["plugins.samples.the-tank-leaves-a-ghost-monster-alone-for-good"],
    scenario_the_tank_answers_vtanks_information_and_log_commands => the_tank_answers_vtanks_information_and_log_commands ["plugins.samples.the-tank-answers-vtanks-information-and-log-commands"],
    scenario_the_tank_leaves_out_excluded_buffs_scarabs_and_items_and_rebuffs_together => the_tank_leaves_out_excluded_buffs_scarabs_and_items_and_rebuffs_together ["plugins.samples.the-tank-leaves-out-excluded-buffs-scarabs-and-items-and-rebuffs-together"],
    scenario_the_tank_casts_random_protections_on_players_nearby => the_tank_casts_random_protections_on_players_nearby ["plugins.samples.the-tank-casts-random-protections-on-players-nearby"],
    scenario_the_tank_sets_an_option_in_every_profile => the_tank_sets_an_option_in_every_profile ["plugins.samples.the-tank-sets-an-option-in-every-profile"],
    scenario_the_tank_walks_round_walls_and_through_doors_to_a_monster_and_leaves_one_no_route_reaches => the_tank_walks_round_walls_and_through_doors_to_a_monster_and_leaves_one_no_route_reaches ["plugins.samples.the-tank-walks-round-walls-and-through-doors-to-a-monster-and-leaves-one-no-route-reaches"],
    scenario_the_tank_fights_a_monster_in_sight_before_one_behind_a_wall => the_tank_fights_a_monster_in_sight_before_one_behind_a_wall ["plugins.samples.the-tank-fights-a-monster-in-sight-before-one-behind-a-wall"],
    scenario_the_tank_walks_round_a_wall_to_a_monster_a_step_away_across_it_before_attacking => the_tank_walks_round_a_wall_to_a_monster_a_step_away_across_it_before_attacking ["plugins.samples.the-tank-walks-round-a-wall-to-a-monster-a-step-away-across-it-before-attacking"],
    scenario_the_tank_walks_round_someone_in_the_way_of_its_charge_before_attacking => the_tank_walks_round_someone_in_the_way_of_its_charge_before_attacking ["plugins.samples.the-tank-walks-round-someone-in-the-way-of-its-charge-before-attacking"],
    scenario_the_tank_chooses_its_next_target_itself_when_a_fallen_monsters_body_goes_mid_swing => the_tank_chooses_its_next_target_itself_when_a_fallen_monsters_body_goes_mid_swing ["plugins.samples.the-tank-chooses-its-next-target-itself-when-a-fallen-monsters-body-goes-mid-swing"],
    scenario_the_tank_walks_on_toward_a_monster_hidden_below_a_ramps_edge_until_it_sees_it => the_tank_walks_on_toward_a_monster_hidden_below_a_ramps_edge_until_it_sees_it ["plugins.samples.the-tank-walks-on-toward-a-monster-it-cannot-see-until-it-does"],
    scenario_the_tank_walks_a_route_leg_round_a_corner_along_the_clients_route => the_tank_walks_a_route_leg_round_a_corner_along_the_clients_route ["plugins.samples.the-tank-walks-a-route-leg-round-a-corner-along-the-clients-route"],
    scenario_the_tank_takes_up_a_route_set_again_mid_leg_from_its_nearest_waypoint => the_tank_takes_up_a_route_set_again_mid_leg_from_its_nearest_waypoint ["plugins.samples.the-tank-takes-up-a-route-set-again-mid-leg-from-its-nearest-waypoint"],
    scenario_the_tank_rings_a_crowd_and_casts_streaks_and_arcs_as_its_rows_and_settings_say => the_tank_rings_a_crowd_and_casts_streaks_and_arcs_as_its_rows_and_settings_say ["plugins.samples.the-tank-rings-a-crowd-and-casts-streaks-and-arcs-as-its-rows-and-settings-say"],
    scenario_the_tank_casts_void_curses_and_damage_over_time_and_drains_and_harms => the_tank_casts_void_curses_and_damage_over_time_and_drains_and_harms ["plugins.samples.the-tank-casts-void-curses-and-damage-over-time-and-drains-and-harms"],
    scenario_the_tank_debuffs_with_a_wand_before_melee_and_holds_a_shield_beside_its_sword => the_tank_debuffs_with_a_wand_before_melee_and_holds_a_shield_beside_its_sword ["plugins.samples.the-tank-debuffs-with-a-wand-before-melee-and-holds-a-shield-beside-its-sword"],
    scenario_the_tank_dispels_a_heavy_vulnerability_with_an_item_or_its_spell => the_tank_dispels_a_heavy_vulnerability_with_an_item_or_its_spell ["plugins.samples.the-tank-dispels-a-heavy-vulnerability-with-an-item-or-its-spell"],
    scenario_the_tank_takes_up_the_weapon_for_a_monsters_damage_and_a_striking_one_on_a_vulned_monster => the_tank_takes_up_the_weapon_for_a_monsters_damage_and_a_striking_one_on_a_vulned_monster ["plugins.samples.the-tank-takes-up-the-weapon-for-a-monsters-damage-and-a-striking-one-on-a-vulned-monster"],
    scenario_the_tank_throws_grenades_at_a_crowd_casts_fists_ahead_and_picks_a_random_damage_type => the_tank_throws_grenades_at_a_crowd_casts_fists_ahead_and_picks_a_random_damage_type ["plugins.samples.the-tank-throws-grenades-at-a-crowd-casts-fists-ahead-and-picks-a-random-damage-type"],
    scenario_the_tank_side_steps_its_casts_looks_again_after_turning_and_backs_off_to_buff => the_tank_side_steps_its_casts_looks_again_after_turning_and_backs_off_to_buff ["plugins.samples.the-tank-side-steps-its-casts-looks-again-after-turning-and-backs-off-to-buff"],
    scenario_a_metas_chat_capture_takes_the_colors_asked_and_its_persistent_seconds_outlast_a_stop => a_metas_chat_capture_takes_the_colors_asked_and_its_persistent_seconds_outlast_a_stop ["plugins.automation.a-metas-chat-capture-takes-the-colors-asked-and-its-persistent-seconds-outlast-a-stop"],
}

pub(crate) const TANK: &str = "network.dereth.tank";

/// A Tank run in a scripted world that allows its automation, its data folder `files`, its run
/// `run` (made by the caller to add its scripted spells), the world's objects `objects`.
pub(crate) fn tank_in(
    mut run: PluginRun,
    files: &SharedFiles,
    objects: Vec<ScriptedObject>,
) -> PluginRun {
    run = run.with_files(Box::new(files.clone()));
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_world("Tester", objects);
    run.advance(0.5);
    run
}

/// A Tank in a scripted world of `objects`, its data folder shared with the test.
pub(crate) fn tank(objects: Vec<ScriptedObject>) -> (PluginRun, SharedFiles) {
    let files = SharedFiles::default();
    let run = tank_in(PluginRun::new(), &files, objects);
    (run, files)
}

/// A monster of the scripted world at map coordinates `(ns, ew)`.
pub(crate) fn monster(id: u32, name: &str, ns: f64, ew: f64) -> ScriptedObject {
    ScriptedObject {
        id,
        name: name.into(),
        obj_type: item_type::CREATURE,
        bitfield: bitfield::ATTACKABLE,
        place: Some((ns, ew)),
        ..ScriptedObject::default()
    }
}

/// An item in the character's pack.
pub(crate) fn held(id: u32, name: &str, obj_type: u32) -> ScriptedObject {
    ScriptedObject {
        id,
        name: name.into(),
        obj_type,
        container: Some(SCRIPTED_PLAYER),
        ..ScriptedObject::default()
    }
}

/// A wand in the pack, which the Tank takes up to cast.
pub(crate) fn wand() -> ScriptedObject {
    ScriptedObject {
        locations: Some(loc::HELD),
        ..held(0x8000_00B0, "Wand", item_type::CASTER)
    }
}

/// Whether a console line contains `s`.
pub(crate) fn logged(run: &PluginRun, s: &str) -> bool {
    run.console(TANK).iter().any(|l| l.contains(s))
}

/// How many messages the client sent that read `s`.
pub(crate) fn sent_count(run: &PluginRun, s: &str) -> usize {
    run.sent().iter().filter(|x| *x == s).count()
}

/// The Tank fights `monster` until it swings at it; the monster then falls and its corpse
/// `corpse` comes where it stood, with `contents` in it.
pub(crate) fn kill(
    run: &mut PluginRun,
    monster: u32,
    corpse: ScriptedObject,
    contents: Vec<ScriptedObject>,
) {
    let swing = format!("melee_attack {monster:#x}");
    for _ in 0..60 {
        if run.sent().contains(&swing) {
            break;
        }
        run.advance(0.5);
    }
    assert!(
        run.sent().contains(&swing),
        "a swing at the monster: {:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    run.remove(monster);
    let mut all = vec![corpse];
    all.extend(contents);
    run.spawn(all);
}

/// A corpse of `name` at map coordinates `(ns, ew)`: a container that opens.
pub(crate) fn corpse(id: u32, name: &str, ns: f64, ew: f64) -> ScriptedObject {
    ScriptedObject {
        id,
        name: format!("Corpse of {name}"),
        obj_type: item_type::CONTAINER,
        bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
        place: Some((ns, ew)),
        ..ScriptedObject::default()
    }
}

/// An item in container `container`.
pub(crate) fn inside(id: u32, name: &str, obj_type: u32, container: u32) -> ScriptedObject {
    ScriptedObject {
        id,
        name: name.into(),
        obj_type,
        container: Some(container),
        ..ScriptedObject::default()
    }
}

/// One rule of a meta: its condition kind and its data's cells, its action kind and its data's
/// cells, and its state; each cell a type tag and its value.
pub(crate) type Rule<'a> = (i32, Vec<String>, i32, Vec<String>, &'a str);

/// A VTank meta file's text, in its own layout: its rules.
pub(crate) fn met(rules: &[Rule<'_>]) -> String {
    let mut out: Vec<String> = [
        "1", "CondAct", "5", "CType", "AType", "CData", "AData", "State", "n", "n", "n", "n", "n",
    ]
    .map(str::to_owned)
    .to_vec();
    out.push(rules.len().to_string());
    for (c, cd, a, ad, state) in rules {
        out.extend(["i".to_owned(), c.to_string(), "i".to_owned(), a.to_string()]);
        out.extend(cd.iter().cloned());
        out.extend(ad.iter().cloned());
        out.extend(["s".to_owned(), (*state).to_owned()]);
    }
    out.join("\r\n") + "\r\n"
}

pub(crate) fn int(v: i64) -> Vec<String> {
    vec!["i".into(), v.to_string()]
}

pub(crate) fn text(v: &str) -> Vec<String> {
    vec!["s".into(), v.into()]
}

// The meta's condition and action kinds, by the numbers the file stores.
pub(crate) const NEVER: i32 = 0;
pub(crate) const ALWAYS: i32 = 1;
const DIED: i32 = 8;
pub(crate) const NONE: i32 = 0;
const SET_STATE: i32 = 1;
pub(crate) const CHAT: i32 = 2;
const WALK: i32 = 4;

/// VTank's commands a meta types, answered by the Tank: the meta's state set, a death faked, an
/// expression run and its variable listed (the meta functions weighing a spell against the
/// character's skill and reading the macro's own settings), a line echoed, an option read back (one
/// the Tank has not got too), another meta loaded in place of the running one and saved under
/// another name, the loot profile switched and saved, the settings saved as a profile and as one
/// of the character's own and that read back, and the meta functions listed.
fn the_tank_answers_vtanks_meta_and_profile_commands() {
    let files = SharedFiles::default();
    let mut put = files.clone();
    let a = met(&[
        (NEVER, int(0), NONE, int(0), "Default"),
        (DIED, int(0), SET_STATE, text("Dead"), "Hunt"),
    ]);
    let b = met(&[(ALWAYS, int(0), CHAT, text("/vt echo b runs"), "Default")]);
    put.write(TANK, "metas/a.met", a.as_bytes())
        .expect("in memory");
    put.write(TANK, "metas/b.met", b.as_bytes())
        .expect("in memory");
    let mut run = tank_in(PluginRun::new(), &files, Vec::new());
    run.set_skill("Creature Enchantment", 250);
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableBuffing false",
        "/tank meta a.met",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(1.0);
    for line in [
        "/tank vt setmetastate Hunt",
        "/tank vt fakedeath",
        "/tank vt mexec $x=2+3",
        "/tank vt dumpmetavars",
        "/tank vt echo plain words",
        "/tank vt opt set WhoYouGonnaCall true",
        "/tank vt opt get WhoYouGonnaCall",
        "/tank vt opt get AttackPower",
        // Might of the Lugians is pitched at 300: not within the hunting threshold of 250; Strength
        // Self I, at 1, within the buffing one.
        "/tank vt mexec getcancastspell_hunt[2087]",
        "/tank vt mexec getcancastspell_buff[1]",
        "/tank vt mexec vtgetsetting[AttackPower]",
    ] {
        run.type_line(line);
        run.advance(0.5);
    }
    let printed = run.printed();
    let said = |s: &str| printed.iter().any(|l| l == s);
    assert!(said("[Tank] meta state Hunt"), "{printed:#?}");
    assert!(
        logged(&run, "meta: Default -> Hunt"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(
        logged(&run, "meta: Hunt -> Dead"),
        "the faked death moves the meta on: {:#?}",
        run.console(TANK)
    );
    assert!(said("[Tank] mexec: 5"), "{printed:#?}");
    assert!(said("[Tank] x = 5"), "{printed:#?}");
    assert!(said("plain words"), "{printed:#?}");
    assert!(
        said("[Tank] WhoYouGonnaCall = true"),
        "kept, though the Tank has no such option: {printed:#?}"
    );
    assert!(said("[Tank] AttackPower = 60"), "{printed:#?}");
    assert!(
        said("[Tank] mexec: False") && said("[Tank] mexec: True") && said("[Tank] mexec: 60"),
        "the skill against the thresholds, and the macro's own setting: {printed:#?}"
    );
    // Another meta in place of the one running; saved as another file.
    run.type_line("/tank vt meta load b");
    run.advance(1.0);
    assert!(
        run.printed().iter().any(|l| l == "b runs"),
        "the new meta runs: {:#?}",
        run.printed()
    );
    for line in [
        "/tank vt meta save c",
        "/tank vt loot load basic",
        "/tank vt loot save mine",
        "/tank vt settings save one",
        "/tank vt settings savechar two",
        "/tank vt settings loadchar two",
        "/tank vt listmetafunctions",
    ] {
        run.type_line(line);
        run.advance(0.5);
    }
    let read = |path: &str| {
        files
            .clone()
            .read(TANK, path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    assert_eq!(read("metas/c.met"), Some(b.clone()), "the meta saved as c");
    assert_eq!(
        read("profiles/mine.utl"),
        std::fs::read_to_string(samples().join("tank/profiles/basic.utl")).ok(),
        "the loot profile saved as mine"
    );
    assert!(read("one.usd").is_some_and(|t| t.contains("Settings")));
    assert!(read("characters/Tester/two.usd").is_some_and(|t| t.contains("Settings")));
    let printed = run.printed();
    assert!(
        printed.iter().any(|l| l == "[Tank] loot profile basic.utl"),
        "{printed:#?}"
    );
    assert!(
        printed
            .iter()
            .any(|l| l.starts_with("[Tank] settings characters/Tester/two.usd: ")),
        "{printed:#?}"
    );
    assert!(
        printed
            .iter()
            .any(|l| l.starts_with("[Tank] ") && l.ends_with(" meta functions:")),
        "{printed:#?}"
    );
    note_asserted("plugins.samples.the-tank-answers-vtanks-meta-and-profile-commands");
}

/// Behaviour: plugins.samples.the-tank-force-buffs-every-buff-once-held-by-a-pause-and-ended-by-a-cancel
#[test]
fn a_buff_can_spend_the_last_of_a_new_characters_mana_and_the_hunt_continues() {
    let (mut run, _) = tank(vec![wand()]);
    run.set_vitals((15, 15), (30, 30), (10, 10));
    run.casts_land(true);
    for line in [
        "/tank route new once",
        "/tank route add 42.20N 33.84E",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(25.0);
    let log = run.console(TANK);
    assert!(!logged(&run, "resting at"), "{log:?}");
    assert!(
        run.sent().iter().any(|s| s == "cast 2087 0x50000001"),
        "{log:?}"
    );
    assert!(!logged(&run, "15 mana wanted"), "{log:?}");
    assert!(logged(&run, "route: finished"), "{log:?}");
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_weapon_hunter_walks_during_mana_recovery_and_buffs_when_ready() {
    let mut gear = blades();
    gear.pop();
    gear.push(wand());
    let (mut run, _) = tank(gear);
    run.set_vitals((15, 15), (30, 30), (2, 10));
    run.casts_land(true);
    for line in [
        "/tank set CombatStyle 1h",
        "/tank route new once",
        "/tank route add 42.20N 33.96E",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(4.0);
    let log = run.console(TANK);
    assert!(
        !run.moves().is_empty() && !logged(&run, "resting at"),
        "{log:?}"
    );
    assert!(
        !run.sent().iter().any(|s| s.starts_with("cast ")),
        "{log:?}"
    );
    run.set_vitals((15, 15), (30, 30), (10, 10));
    run.advance(23.0);
    assert!(
        logged(&run, "route: finished") && logged(&run, "buff: "),
        "{:?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-buffs-at-the-level-its-skill-reaches-and-climbs-as-it-rises
#[test]
fn the_tank_refills_mana_while_it_can_still_afford_stamina_to_mana() {
    let (mut run, _) = tank(vec![wand()]);
    run.casts_land(true);
    for buff in [2087, 1133, 2215] {
        run.set_spell_mana(buff, 30);
    }
    run.set_spell_mana(1676, 20);
    // Enough for the next buff, but not for it and a Stamina to Mana after it.
    run.set_vitals((100, 100), (100, 100), (40, 100));
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank forcebuff");
    run.advance(1.0);
    let sent = run.sent();
    let first = sent.iter().find(|s| s.starts_with("cast "));
    assert_eq!(
        first.map(String::as_str),
        Some("cast 1676 0x50000001"),
        "{:#?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-buffs-at-the-level-its-skill-reaches-and-climbs-as-it-rises
#[test]
fn a_tank_with_mana_conversion_holds_back_only_what_its_casts_have_been_taking() {
    let (mut run, _) = tank(vec![wand()]);
    run.casts_land(true);
    run.set_skill("Mana Conversion", 300);
    let buffs = [2087, 1133, 2215];
    for buff in buffs {
        run.set_spell_mana(buff, 30);
    }
    run.set_spell_mana(1676, 20);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank forcebuff");
    // Each cast takes 3 of the spell's 30 mana.
    let mut mana = 100;
    let mut seen = 0;
    for _ in 0..400 {
        run.advance(0.04);
        let cast = buffs
            .iter()
            .map(|b| sent_count(&run, &format!("cast {b} 0x50000001")))
            .sum::<usize>();
        if cast > seen {
            seen = cast;
            mana -= 3;
            run.set_vitals((100, 100), (100, 100), (mana, 100));
        }
    }
    assert_eq!(seen, 3, "{:#?}", run.console(TANK));
    // Too little for a buff and a Stamina to Mana at full price, plenty at this character's.
    run.set_vitals((100, 100), (100, 100), (30, 100));
    run.type_line("/tank forcebuff");
    run.advance(6.0);
    assert_eq!(
        sent_count(&run, "cast 1676 0x50000001"),
        0,
        "{:?}",
        run.sent()
    );
}

/// Between fights the Tank takes its stamina back with Revitalize, which costs mana. A character
/// whose mana does not hold a buff, a refill and that Revitalize still gets its buffs, rather than
/// Stamina to Mana and Revitalize in turn without end.
///
/// Behaviour: plugins.samples.the-tank-buffs-at-the-level-its-skill-reaches-and-climbs-as-it-rises
#[test]
fn the_tank_goes_on_buffing_with_too_little_mana_to_hold_a_refill_back() {
    const BUFFS: [u32; 3] = [2087, 1133, 2215];
    const BUFF: u32 = 70;
    const TO_MANA: u32 = 60;
    const REVITALIZE: u32 = 70;
    const MOST: (u32, u32) = (200, 270);
    let (mut run, _) = tank(vec![wand()]);
    run.casts_land(true);
    for buff in BUFFS {
        run.set_spell_mana(buff, BUFF as i32);
    }
    run.set_spell_mana(1676, TO_MANA as i32);
    run.set_spell_mana(1177, REVITALIZE as i32);
    let (mut stamina, mut mana) = MOST;
    run.set_vitals((100, 100), (stamina, MOST.0), (mana, MOST.1));
    run.type_line("/tank set EnableNav false");
    // Every buff stays due.
    run.type_line("/tank set RebuffTimeRemainingSeconds 100000");
    run.type_line("/tank start");
    let (mut seen, mut buffed) = (0, 0);
    for _ in 0..600 {
        run.advance(0.1);
        let casts: Vec<String> = run.sent()[seen..].to_vec();
        seen += casts.len();
        for cast in casts {
            if cast.starts_with("cast 1676 ") {
                mana = mana.saturating_sub(TO_MANA) + stamina / 2 * 3 / 2;
                stamina -= stamina / 2;
            } else if cast.starts_with("cast 1177 ") {
                mana = mana.saturating_sub(REVITALIZE);
                stamina += 120;
            } else if cast.starts_with("cast ") {
                mana = mana.saturating_sub(BUFF);
                buffed += 1;
            }
            (stamina, mana) = (stamina.min(MOST.0), mana.min(MOST.1));
        }
        run.set_vitals((100, 100), (stamina, MOST.0), (mana, MOST.1));
    }
    assert!(buffed > 5, "{buffed} buffs in a minute: {:?}", run.sent());
}

/// VTank's Force Buff: every buff is cast again at once, whatever time it has left, each once; a
/// pause holds the sequence and the resumed run carries it on without casting again what it has
/// cast; a cancel ends it; and with the macro stopped, a run for the buffs alone casts them and
/// stops.
fn the_tank_force_buffs_every_buff_once_held_by_a_pause_and_ended_by_a_cancel() {
    let (mut run, _) = tank(vec![wand()]);
    run.casts_land(true);
    let buffs = [
        "cast 2087 0x50000001",
        "cast 1133 0x50000001",
        "cast 2215 0x50000001",
    ];
    let counts = |run: &PluginRun| buffs.map(|b| sent_count(run, b));
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank start");
    run.advance(4.0);
    assert_eq!(counts(&run), [1, 1, 1], "{:?}", run.sent());
    // Each is up: a force buff casts each again, once.
    run.type_line("/tank forcebuff");
    run.advance(4.0);
    assert_eq!(counts(&run), [2, 2, 2], "{:#?}", run.console(TANK));
    assert!(logged(&run, "force buff: done, 3 buffs cast"));
    // Paused after its first cast, it waits; resumed, it casts the other two only.
    run.type_line("/tank forcebuff");
    for _ in 0..40 {
        if counts(&run)[0] == 3 {
            break;
        }
        run.frame();
    }
    run.type_line("/tank pause");
    let held = counts(&run);
    run.advance(4.0);
    assert_eq!(counts(&run), held, "nothing cast while paused");
    run.type_line("/tank start");
    run.advance(4.0);
    assert_eq!(
        counts(&run),
        [3, 3, 3],
        "resumed where it left off: {:#?}",
        run.console(TANK)
    );
    // Cancelled while paused: nothing is cast once resumed.
    run.type_line("/tank pause");
    run.type_line("/tank forcebuff");
    run.type_line("/tank cancelforcebuff");
    run.type_line("/tank start");
    run.advance(4.0);
    assert_eq!(counts(&run), [3, 3, 3], "{:#?}", run.console(TANK));
    // With the macro stopped: a run for the buffs alone, which stops when they are cast.
    run.type_line("/tank stop");
    run.advance(1.0);
    run.type_line("/tank forcebuff");
    run.advance(5.0);
    assert_eq!(counts(&run), [4, 4, 4], "{:#?}", run.console(TANK));
    assert!(
        logged(&run, "stopped: the force buff is done"),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-force-buffs-every-buff-once-held-by-a-pause-and-ended-by-a-cancel",
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_tank_keeps_its_wand_in_hand_from_one_buff_to_the_next() {
    let mut objects = armed();
    objects.push(wand());
    let (mut run, _) = tank(objects);
    run.casts_land(true);
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank set CombatStyle 1h");
    // Every buff stays due, so the buffing outlasts the look at what is in hand.
    run.type_line("/tank set RebuffTimeRemainingSeconds 100000");
    run.type_line("/tank start");
    run.advance(20.0);
    let sent = run.sent();
    let first = sent.iter().position(|s| s.starts_with("cast "));
    let last = sent.iter().rposition(|s| s.starts_with("cast "));
    let (Some(first), Some(last)) = (first, last) else {
        panic!("no buffs cast: {sent:?}");
    };
    assert!(last > first, "{sent:?}");
    assert!(
        !sent[first..last]
            .iter()
            .any(|s| s.starts_with("wield 0x800000d0")),
        "the sword came back between buffs: {:#?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-buffs-at-the-level-its-skill-reaches-and-climbs-as-it-rises
#[test]
fn a_tank_told_no_buff_spells_keeps_its_default_buffs() {
    let (mut run, _) = tank(vec![wand()]);
    run.casts_land(true);
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank set BuffSpells none");
    run.type_line("/tank start");
    run.advance(8.0);
    assert!(
        run.sent().iter().any(|s| s.starts_with("cast ")),
        "{:#?}",
        run.console(TANK)
    );
}

/// A loot profile's keep-up-to rule: the Tank takes the rule's items from a corpse until the pack
/// holds the rule's count, counting what it held before, and leaves the rest.
fn the_tank_keeps_a_keep_up_to_rules_items_until_the_pack_holds_its_count() {
    const MONSTER: u32 = 0x8000_0080;
    const CORPSE: u32 = 0x8000_0081;
    // Any gem (class 11): keep up to 2.
    let profile = "UTL\r\n1\r\n1\r\nGems\r\n\r\n0;10;7\r\n2\r\n4\r\n11\r\n";
    let files = SharedFiles::default();
    files
        .clone()
        .write(TANK, "profiles/gems.utl", profile.as_bytes())
        .expect("in memory");
    let mut run = tank_in(
        PluginRun::new(),
        &files,
        vec![
            monster(MONSTER, "Drudge Skulker", 42.2, 33.8001),
            held(0x8000_00E0, "Opal", item_type::GEM),
        ],
    );
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableBuffing false",
        "/tank profile gems.utl",
        "/tank start",
    ] {
        run.type_line(line);
    }
    let gems = [0x8000_0083, 0x8000_0084, 0x8000_0085];
    kill(
        &mut run,
        MONSTER,
        corpse(CORPSE, "Drudge Skulker", 42.2, 33.8001),
        gems.iter()
            .map(|id| inside(*id, "Black Garnet", item_type::GEM, CORPSE))
            .collect(),
    );
    run.advance(15.0);
    let taken = gems
        .iter()
        .filter(|g| run.container_of(**g) == Some(SCRIPTED_PLAYER))
        .count();
    assert_eq!(
        taken,
        1,
        "one gem taken, to the count of two: {:#?}",
        run.console(TANK)
    );
    assert!(
        logged(&run, "left Black Garnet: 2 held of Gems's 2"),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-keeps-a-keep-up-to-rules-items-until-the-pack-holds-its-count",
    );
}

/// The server's word on where the character stands (`Movement_PositionEvent`, `0xF748`), at map
/// coordinates `(ns, ew)`.
fn server_places_player(ns: f64, ew: f64) -> SessionEvent {
    use dereth_protocol::movement::{MovementPositionEvent, PositionPack};
    use dereth_protocol::types::space::{Origin, Vec3};
    let p = dereth_plugin_host::places::from_coords(ns, ew, 0.0).expect("on the map");
    ui_event(&MovementPositionEvent {
        id: ObjectId(SCRIPTED_PLAYER),
        position: PositionPack {
            origin: Origin {
                objcell_id: p.cell.0,
                origin: Vec3 {
                    x: p.frame.origin.x,
                    y: p.frame.origin.y,
                    z: p.frame.origin.z,
                },
            },
            ..PositionPack::default()
        },
    })
}

/// A checkpoint waypoint (VTank's): the Tank walks to it and waits there, stepping forward now
/// and then, until the server places the character on it; then the route goes on.
fn the_tank_waits_at_a_checkpoint_until_the_server_places_it_there() {
    let (mut run, _) = tank(Vec::new());
    run.type_line("/tank route new once");
    run.type_line("/tank route add");
    run.place_player(42.2, 33.81);
    run.type_line("/tank route checkpoint");
    run.place_player(42.2, 33.8);
    for line in [
        "/tank set EnableCombat false",
        "/tank set EnableBuffing false",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(15.0);
    assert!(
        !logged(&run, "route: finished"),
        "it waits for the server: {:#?}",
        run.console(TANK)
    );
    assert!(
        run.moves().iter().any(|m| m == "hold forward"),
        "it steps forward while it waits: {:?}",
        run.moves()
    );
    run.server_says(&[server_places_player(42.2, 33.81)]);
    run.advance(2.0);
    assert!(
        logged(&run, "route: the server has the character at checkpoint 2")
            && logged(&run, "route: finished"),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-waits-at-a-checkpoint-until-the-server-places-it-there",
    );
}

/// An NPC Talk waypoint (VTank's) uses the NPC again and again until the NPC tells the character
/// something; a Use Portal/NPC waypoint naming an NPC uses it once and goes on, waiting for no
/// teleport.
fn the_tank_uses_an_npc_until_it_speaks_and_a_use_npc_waypoints_npc_once() {
    use dereth_protocol::comms::CommunicationHearDirectSpeech;
    const NPC: u32 = 0x8000_0070;
    let crier = ScriptedObject {
        id: NPC,
        name: "Town Crier".into(),
        obj_type: item_type::CREATURE,
        // An NPC stands where it is: used, it is not picked up.
        bitfield: bitfield::STUCK,
        place: Some((42.2, 33.81)),
        ..ScriptedObject::default()
    };
    let (mut run, _) = tank(vec![crier]);
    run.type_line("/tank route new once");
    run.type_line("/tank route add");
    run.select(NPC);
    run.type_line("/tank route talk");
    run.type_line("/tank route portal");
    run.select(SCRIPTED_PLAYER);
    run.type_line("/tank route points");
    assert!(
        run.printed()
            .iter()
            .any(|l| l == "[Tank] Route: once, 3 waypoints: point, use_npc, portal"),
        "{:#?}",
        run.printed()
    );
    for line in [
        "/tank set EnableCombat false",
        "/tank set EnableBuffing false",
        "/tank start",
    ] {
        run.type_line(line);
    }
    let used = format!("use {NPC:#x}");
    run.advance(20.0);
    let before = sent_count(&run, &used);
    assert!(
        before >= 2 && !logged(&run, "route: finished"),
        "used again and again until it speaks: {:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    run.server_says(&[ui_event(&CommunicationHearDirectSpeech {
        message: "Hear ye!".into(),
        sender_name: "Town Crier".into(),
        sender_id: ObjectId(NPC),
        target_id: ObjectId(SCRIPTED_PLAYER),
        text_type: dereth_client_model::chat::text_type::SPEECH_DIRECT,
        secret_flags: 0,
    })]);
    run.advance(5.0);
    assert!(
        logged(&run, "route: Town Crier told the character something")
            && logged(&run, "route: finished"),
        "{:#?}",
        run.console(TANK)
    );
    // The NPC Talk waypoint's last use, then the Use Portal/NPC waypoint's one.
    assert!(sent_count(&run, &used) <= before + 2, "{:?}", run.sent());
    assert!(
        !logged(&run, "did not take the character"),
        "no teleport waited for"
    );
    note_asserted(
        "plugins.samples.the-tank-uses-an-npc-until-it-speaks-and-a-use-npc-waypoints-npc-once",
    );
}

/// ReadUnknownScrolls: of a corpse's scrolls the profile does not keep, the Tank takes and reads
/// one of a spell the character does not know and can learn (its skill within 15 of the spell's
/// difficulty), after the corpse is looted; one of a spell it knows it leaves. Switched off, it
/// reads none.
fn the_tank_reads_the_unknown_scrolls_it_can_learn() {
    const MONSTER: u32 = 0x8000_0080;
    const CORPSE: u32 = 0x8000_0081;
    const UNKNOWN: u32 = 0x8000_0086;
    const KNOWN: u32 = 0x8000_0087;
    let scroll = |id: u32, name: &str, spell: u32| ScriptedObject {
        dids: vec![(28, spell)],
        ..inside(id, name, item_type::WRITABLE, CORPSE)
    };
    let hunt = |read: bool| {
        let files = SharedFiles::default();
        let mut run = tank_in(
            PluginRun::new().with_spells(&[(3000, "Fire Vulnerability Other I", 2)], false),
            &files,
            vec![monster(MONSTER, "Drudge Skulker", 42.2, 33.8001)],
        );
        run.set_skill("Life Magic", 50);
        for line in [
            "/tank set EnableNav false",
            "/tank set EnableBuffing false",
            &format!("/tank set ReadUnknownScrolls {read}"),
            "/tank profile basic.utl",
            "/tank start",
        ] {
            run.type_line(line);
        }
        kill(
            &mut run,
            MONSTER,
            corpse(CORPSE, "Drudge Skulker", 42.2, 33.8001),
            vec![
                scroll(UNKNOWN, "Scroll of Fire Vulnerability Other I", 3000),
                scroll(KNOWN, "Scroll of Imperil Other I", 23),
            ],
        );
        run.advance(15.0);
        run
    };
    let run = hunt(true);
    let sent = run.sent();
    let read = sent.iter().position(|s| *s == format!("use {UNKNOWN:#x}"));
    let looted = run
        .console(TANK)
        .iter()
        .position(|l| l.contains("looted Corpse of Drudge Skulker"));
    assert!(
        read.is_some() && run.container_of(UNKNOWN) == Some(SCRIPTED_PLAYER),
        "the unknown scroll taken and read: {sent:?} (console {:#?})",
        run.console(TANK)
    );
    assert!(looted.is_some(), "{:#?}", run.console(TANK));
    assert!(
        logged(
            &run,
            "read Scroll of Fire Vulnerability Other I (Fire Vulnerability Other I)"
        ),
        "{:#?}",
        run.console(TANK)
    );
    assert!(
        !sent.contains(&format!("use {KNOWN:#x}")) && run.container_of(KNOWN) == Some(CORPSE),
        "the known spell's scroll is left: {sent:?}"
    );
    let off = hunt(false);
    assert!(
        !off.sent().contains(&format!("use {UNKNOWN:#x}")),
        "switched off, none is read: {:?}",
        off.sent()
    );
    note_asserted("plugins.samples.the-tank-reads-the-unknown-scrolls-it-can-learn");
}

/// The monster list's expressions read VTank's variables: a species by its name and a maximum
/// health from the monster's appraisal make a drudge the first fought; a monster of a species, one
/// wielding a shield and one a setting rules out are left alone.
fn the_tanks_monster_expressions_read_species_health_shield_and_settings() {
    // Ids in the order a search finds them; monsters of one priority the character turns equally
    // to face are fought in that order.
    const MOSSWART: u32 = 0x8000_008D;
    const BOG: u32 = 0x8000_008E;
    const RAT: u32 = 0x8000_008F;
    const BEARER: u32 = 0x8000_0091;
    const SHIELD: u32 = 0x8000_0092;
    const PROWLER: u32 = 0x8000_0095;
    let (mut run, _) = tank(vec![
        monster(MOSSWART, "Mosswart", 42.2, 33.8001),
        // Of the mosswarts' species (4).
        ScriptedObject {
            ints: vec![(2, 4)],
            ..monster(BOG, "Bog Thing", 42.2, 33.8002)
        },
        monster(RAT, "Rat", 42.2, 33.8003),
        monster(BEARER, "Shield Bearer", 42.2, 33.8004),
        ScriptedObject {
            id: SHIELD,
            name: "Buckler".into(),
            obj_type: item_type::ARMOR,
            ..ScriptedObject::default()
        },
        // A drudge (species 3) of 150 health.
        ScriptedObject {
            ints: vec![(2, 3)],
            health: Some((150, 150)),
            ..monster(PROWLER, "Drudge Prowler", 42.2, 33.8005)
        },
    ]);
    // The bearer wields its shield, as the server describes a creature's gear.
    if let Some(w) = run.world_mut().tables.weenies.get_mut(ObjectId(SHIELD)) {
        w.pwd.wielder_id = Some(ObjectId(BEARER));
    }
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableBuffing false",
        "/tank monster priority 3 species==Drudge&&maxhp>=100",
        "/tank monster priority -1 species==Mosswart",
        "/tank monster priority -1 hasshield==true",
        "/tank monster priority -1 setting_AttackPower>50&&name==Rat",
    ] {
        run.type_line(line);
    }
    // Each looked at first: what only an appraisal tells is asked for and comes.
    for id in [MOSSWART, BOG, RAT, BEARER, PROWLER] {
        run.select(id);
        run.type_line("/tank vt testmonster");
        run.advance(0.3);
    }
    run.type_line("/tank start");
    run.advance(7.0);
    // Without repeating attacks the server ends each swing with ActionCancelled.
    // The living drudge still has priority until it leaves.
    assert!(
        sent_count(&run, &format!("melee_attack {PROWLER:#x}")) >= 3,
        "{:?}",
        run.sent()
    );
    assert_eq!(sent_count(&run, &format!("melee_attack {MOSSWART:#x}")), 0);
    run.remove(PROWLER);
    run.advance(5.0);
    let console = run.console(TANK);
    let first = console
        .iter()
        .find(|l| l.contains(" target "))
        .cloned()
        .unwrap_or_default();
    assert!(
        first.contains("target Drudge Prowler"),
        "the drudge first, by its species and health: {console:#?}"
    );
    let sent = run.sent();
    let swung = |id: u32| sent.contains(&format!("melee_attack {id:#x}"));
    assert!(swung(MOSSWART), "{sent:?}");
    assert!(
        !swung(BOG) && !swung(BEARER) && !swung(RAT),
        "the mosswart by species, the shield bearer and the rat left alone: {sent:?}"
    );
    note_asserted(
        "plugins.samples.the-tanks-monster-expressions-read-species-health-shield-and-settings",
    );
}

/// TargetSelectMethod: of two monsters of one priority, by range the nearer is fought first, by
/// turning the one the character faces; and with TargetLock, the monster the player selects.
fn the_tank_picks_its_target_by_turning_or_range_and_the_players_selection() {
    const AHEAD: u32 = 0x8000_0090;
    const BESIDE: u32 = 0x8000_0091;
    let first_target = |lines: &[&str], select: bool| {
        // One 6 m north (ahead of the character, which faces north), one 3 m east.
        let (mut run, _) = tank(vec![
            monster(AHEAD, "Drudge Ahead", 42.2 + 6.0 / 240.0, 33.8),
            monster(BESIDE, "Drudge Beside", 42.2, 33.8 + 3.0 / 240.0),
        ]);
        run.type_line("/tank set EnableNav false");
        run.type_line("/tank set EnableBuffing false");
        for line in lines {
            run.type_line(line);
        }
        if select {
            run.select(BESIDE);
        }
        run.type_line("/tank start");
        run.advance(3.0);
        let console = run.console(TANK);
        console
            .iter()
            .find(|l| l.contains("target Drudge"))
            .cloned()
            .unwrap_or_else(|| panic!("no target: {console:#?}"))
    };
    assert!(first_target(&["/tank set TargetSelectMethod 1"], false).contains("Drudge Beside"));
    assert!(first_target(&["/tank set TargetSelectMethod 2"], false).contains("Drudge Ahead"));
    assert!(
        first_target(&["/tank set TargetSelectMethod 3"], false).contains("Drudge Ahead"),
        "both: by turning near by"
    );
    assert!(
        first_target(&[], false).contains("Drudge Beside"),
        "by default a monster in melee reach takes precedence over a small turn"
    );
    assert!(
        first_target(
            &[
                "/tank set TargetSelectMethod 2",
                "/tank set TargetLock true"
            ],
            true
        )
        .contains("Drudge Beside"),
        "the selected monster first"
    );
    note_asserted(
        "plugins.samples.the-tank-picks-its-target-by-turning-or-range-and-the-players-selection",
    );
}

/// DebuffEachFirst: with Priority, every monster of the target's priority in reach is debuffed
/// before the first attack spell; a row's extra vulnerability (VTank's Ex. Vuln) is cast with its
/// debuffs; and a debuff is cast again DebuffPrecastSeconds before its spell's duration runs out.
fn the_tank_debuffs_each_monster_first_with_its_extra_vuln_and_recasts_before_they_end() {
    const DRUDGE: u32 = 0x8000_0090;
    const MITE: u32 = 0x8000_0091;
    let fight = |lines: &[&str], secs: f64| {
        let files = SharedFiles::default();
        let mut run = tank_in(
            PluginRun::new().with_spells(&[(3001, "Fire Vulnerability Other I", 2)], true),
            &files,
            vec![
                monster(DRUDGE, "Drudge", 42.2, 33.8001),
                monster(MITE, "Mite", 42.2, 33.8002),
                wand(),
            ],
        );
        for line in [
            "/tank set EnableNav false",
            "/tank set EnableBuffing false",
            "/tank set Weapon Wand",
            "/tank monster imperil on <DEFAULT>",
        ] {
            run.type_line(line);
        }
        for line in lines {
            run.type_line(line);
        }
        run.type_line("/tank start");
        run.advance(secs);
        run
    };
    let run = fight(
        &[
            "/tank set DebuffEachFirst 2",
            "/tank monster imperil on Drudge",
            "/tank monster exvuln fire Drudge",
        ],
        8.0,
    );
    let console = run.console(TANK);
    let at = |s: &str| console.iter().position(|l| l.ends_with(s));
    let first_bolt = run.sent().iter().position(|s| s == "cast 27");
    let imperils = run.sent().iter().filter(|s| *s == "cast 23").count();
    let bolts_after =
        first_bolt.map(|b| run.sent()[..b].iter().filter(|s| *s == "cast 23").count());
    assert!(
        at("Imperil Other I on Drudge").is_some() && at("Imperil Other I on Mite").is_some(),
        "both imperiled: {console:#?}"
    );
    assert_eq!(
        bolts_after,
        Some(2),
        "both imperiled before the first bolt ({imperils} imperils): {:?}",
        run.sent()
    );
    assert!(
        at("Fire Vulnerability Other I on Drudge").is_some(),
        "the extra vuln: {console:#?}"
    );
    // A debuff of a half-hour spell, cast again so long before it ends that it is due at once.
    let run = fight(&["/tank set DebuffPrecastSeconds 1797"], 12.0);
    let recast = run
        .console(TANK)
        .iter()
        .filter(|l| l.contains("Imperil Other I on "))
        .count();
    assert!(recast >= 2, "{:#?}", run.console(TANK));
    note_asserted(
        "plugins.samples.the-tank-debuffs-each-monster-first-with-its-extra-vuln-and-recasts-before-they-end",
    );
}

/// The character's age (its integer property 125, seconds played).
fn set_age(run: &mut PluginRun, age: i32) {
    if let Some(q) = run.world_mut().player_qualities_mut() {
        q.ints.get_or_insert_with(Default::default).insert(125, age);
    }
    run.frame();
}

/// An item buff's time runs as the character plays (its age), not by the clock: the Tank casts it
/// again once the character has played the spell's duration less RebuffTimeRemainingSeconds
/// since, and not before.
fn the_tank_times_an_item_buff_by_the_characters_age() {
    const ARMOR: u32 = 0x8000_00C0;
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::new().with_item_spells(&[(51, "Impenetrability I")]),
        &files,
        vec![
            ScriptedObject {
                locations: Some(0x0000_0200),
                bitfield: bitfield::ATTACKABLE,
                worn: true,
                ..held(ARMOR, "Breastplate", item_type::ARMOR)
            },
            wand(),
        ],
    );
    run.casts_land(true);
    set_age(&mut run, 1000);
    for line in [
        "/tank set EnableNav false",
        "/tank set BuffSpells Nothing",
        "/tank start",
    ] {
        run.type_line(line);
    }
    let cast = format!("cast 51 {ARMOR:#x}");
    run.advance(10.0);
    assert_eq!(sent_count(&run, &cast), 1, "{:#?}", run.console(TANK));
    // Played 1,000 s of its 1,800: not yet.
    set_age(&mut run, 2000);
    run.advance(5.0);
    assert_eq!(sent_count(&run, &cast), 1, "{:#?}", run.console(TANK));
    // Played 1,600 s: within the 300 s it is recast before it ends.
    set_age(&mut run, 2600);
    run.advance(8.0);
    assert_eq!(sent_count(&run, &cast), 2, "{:#?}", run.console(TANK));
    note_asserted("plugins.samples.the-tank-times-an-item-buff-by-the-characters-age");
}

/// The number of attacks the run's tally counts, as `/tank status` tells it.
fn attacks(run: &mut PluginRun) -> u32 {
    run.type_line("/tank status");
    let line = run
        .printed()
        .iter()
        .rev()
        .find(|l| l.starts_with("[Tank] "))
        .cloned()
        .unwrap_or_default();
    line.split(", ")
        .find_map(|part| part.strip_suffix(" attacks"))
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or_else(|| panic!("no attacks in {line:?}"))
}

/// VTank's Run Macro switch is a pause: paused, the Tank does nothing and the plugin bar says so;
/// started again, it resumes the same run (its tally kept) rather than starting a new one.
fn the_tank_pauses_and_resumes_its_run_where_it_was() {
    const MONSTER: u32 = 0x8000_0080;
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::new().with_repeating_attacks(),
        &files,
        vec![monster(MONSTER, "Drudge Skulker", 42.2, 33.8001)],
    );
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank start");
    run.advance(6.0);
    assert!(attacks(&mut run) > 0, "{:#?}", run.console(TANK));
    run.type_line("/tank pause");
    run.advance(1.5);
    let paused = attacks(&mut run);
    run.advance(5.0);
    assert_eq!(attacks(&mut run), paused, "nothing while paused");
    assert!(
        run.bar()
            .iter()
            .any(|l| l.starts_with("network.dereth.tank	paused	")),
        "{:?}",
        run.bar()
    );
    run.type_line("/tank start");
    run.advance(4.0);
    assert!(
        attacks(&mut run) > paused,
        "it fights on, its tally kept: {:#?}",
        run.console(TANK)
    );
    let started = run
        .console(TANK)
        .iter()
        .filter(|l| l.contains(" started: "))
        .count();
    assert_eq!(started, 1, "the same run: {:#?}", run.console(TANK));
    assert!(logged(&run, "resumed: by you"));
    note_asserted("plugins.samples.the-tank-pauses-and-resumes-its-run-where-it-was");
}

/// Behaviour: plugins.samples.the-tank-pauses-and-resumes-its-run-where-it-was
#[test]
fn an_explicit_stop_supersedes_a_delayed_login_start() {
    for stop in [true, false] {
        let (mut run, _) = tank(Vec::new());
        run.type_line("/tank set StartOnLogin true");
        run.unload(TANK);
        run.load(read_package(&samples().join("tank")));
        run.advance(0.5);
        if stop {
            run.type_line("/tank stop");
        }
        run.advance(12.0);
        assert_eq!(
            logged(&run, "starting by itself"),
            !stop,
            "{:?}",
            run.console(TANK)
        );
    }
}

/// A kill's corpse that does not open is tried again CorpseOpenTimeoutSeconds later, and after
/// BlacklistCorpseOpenAttemptCount tries left alone.
fn the_tank_tries_a_corpse_that_will_not_open_again_then_leaves_it() {
    const MONSTER: u32 = 0x8000_0080;
    const CORPSE: u32 = 0x8000_0081;
    let (mut run, _) = tank(vec![monster(MONSTER, "Drudge Skulker", 42.2, 33.8001)]);
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableBuffing false",
        "/tank set CorpseOpenTimeoutSeconds 3",
        "/tank set BlacklistCorpseOpenAttemptCount 3",
        "/tank profile basic.utl",
        "/tank start",
    ] {
        run.type_line(line);
    }
    // A corpse the server shows nothing of when it is used.
    kill(
        &mut run,
        MONSTER,
        ScriptedObject {
            obj_type: item_type::MISC,
            ..corpse(CORPSE, "Drudge Skulker", 42.2, 33.8001)
        },
        Vec::new(),
    );
    run.advance(25.0);
    let used = sent_count(&run, &format!("use {CORPSE:#x}"));
    assert_eq!(
        used,
        3,
        "{:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    assert!(
        logged(
            &run,
            "Corpse of Drudge Skulker would not open (3 tries): left for 600 s"
        ),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-tries-a-corpse-that-will-not-open-again-then-leaves-it",
    );
}

/// VTank's reverse route runs the route's points the other way round: from the first point the
/// Tank goes to the last. And a character further off its route than NavFarStopRange has
/// navigation turned off.
fn the_tank_runs_a_reversed_route_backwards_and_stops_navigating_far_off_it() {
    let route = |run: &mut PluginRun| {
        // The start; a point 24 m north; one 24 m east.
        run.type_line("/tank route new circular");
        run.type_line("/tank route add 42.2N 33.8E");
        run.type_line("/tank route add 42.3N 33.8E");
        run.type_line("/tank route add 42.2N 33.9E");
        run.type_line("/tank set EnableCombat false");
        run.type_line("/tank set EnableBuffing false");
    };
    let (mut run, _) = tank(Vec::new());
    route(&mut run);
    run.type_line("/tank vt reverseroute true");
    run.type_line("/tank start");
    run.advance(5.0);
    let (ns, ew, _) = run.player_place().expect("placed");
    assert!(
        ew > 33.83 && (ns - 42.2).abs() < 0.01,
        "toward the last point (east), not the second (north): {ns} {ew} (console {:#?})",
        run.console(TANK)
    );
    assert!(logged(&run, "route: starting at waypoint 1 of 3, reversed"));
    // Far off the route (the route 24 m away, NavFarStopRange 10 m): navigation off.
    let (mut run, _) = tank(Vec::new());
    route(&mut run);
    run.place_player(42.2, 33.7);
    run.type_line("/tank set NavFarStopRange 0.04");
    run.type_line("/tank start");
    run.advance(5.0);
    let (_, ew, _) = run.player_place().expect("placed");
    assert!((ew - 33.7).abs() < 0.001, "it did not walk: {ew}");
    assert!(
        logged(&run, "further than NavFarStopRange: navigation off"),
        "{:#?}",
        run.console(TANK)
    );
    run.type_line("/tank settings");
    run.advance(0.5);
    assert!(run
        .printed()
        .iter()
        .any(|l| l == "[Tank] EnableNav = false"));
    note_asserted(
        "plugins.samples.the-tank-runs-a-reversed-route-backwards-and-stops-navigating-far-off-it",
    );
}

/// The power of each melee swing: with AutoAttackPower, a sword that both thrusts and slashes is
/// swung under the thrust mark at a monster set to pierce and over it at one set to slash; with
/// UseRecklessness and Recklessness trained, the power stays within Recklessness's band; VTank's
/// /vt setattackbar sets it; and its /vt equipitemsfor takes a step at a time toward wielding the
/// monster's weapon.
fn the_tank_swings_at_the_power_its_weapon_recklessness_and_attack_bar_say() {
    use dereth_client_model::Request;
    const MONSTER: u32 = 0x8000_0080;
    let power = |lines: &[&str], skill: bool| {
        let (mut run, _) = tank(vec![
            monster(MONSTER, "Drudge Skulker", 42.2, 33.8001),
            ScriptedObject {
                // A thrust and a slash.
                ints: vec![(47, 0x6)],
                locations: Some(loc::MELEE_WEAPON),
                worn: true,
                ..held(0x8000_00D0, "Sword", item_type::MELEE_WEAPON)
            },
        ]);
        if skill {
            run.set_skill("Recklessness", 100);
        }
        run.type_line("/tank set EnableNav false");
        run.type_line("/tank set EnableBuffing false");
        for line in lines {
            run.type_line(line);
        }
        run.type_line("/tank start");
        run.advance(6.0);
        run.requests()
            .iter()
            .find_map(|r| match r {
                Request::TargetedMeleeAttack(m) => Some(m.power_level),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no swing: {:#?}", run.console(TANK)))
    };
    let pierce = power(&["/tank monster damage pierce Drudge Skulker"], false);
    assert!(pierce < 0.33, "thrust: {pierce}");
    let slash = power(&["/tank monster damage slash Drudge Skulker"], false);
    assert!((slash - 0.6).abs() < 0.01, "slash, at AttackPower: {slash}");
    let reckless = power(
        &[
            "/tank set AttackPower 100",
            "/tank set UseRecklessness true",
        ],
        true,
    );
    assert!((reckless - 0.8).abs() < 0.01, "{reckless}");
    let bar = power(
        &[
            "/tank set AutoAttackPower false",
            "/tank vt setattackbar 0.45",
        ],
        false,
    );
    assert!((bar - 0.45).abs() < 0.01, "{bar}");
    // VTank's /vt equipitemsfor: a step at a time toward the monster's weapon.
    const AXE: u32 = 0x8000_00D1;
    let (mut run, _) = tank(vec![ScriptedObject {
        locations: Some(loc::MELEE_WEAPON),
        ..held(AXE, "Axe", item_type::MELEE_WEAPON)
    }]);
    run.type_line("/tank monster weapon Axe Drudge Skulker");
    run.type_line("/tank vt equipitemsfor Drudge Skulker");
    run.advance(1.0);
    run.type_line("/tank vt equipitemsfor Drudge Skulker");
    run.advance(1.0);
    assert!(
        run.sent().contains(&format!("wield {AXE:#x} 0x100000")),
        "{:?}",
        run.sent()
    );
    let printed = run.printed();
    assert!(
        printed.iter().any(|l| l == "[Tank] wielding Axe")
            && printed.iter().any(|l| l == "[Tank] Axe is wielded"),
        "{printed:#?}"
    );
    note_asserted(
        "plugins.samples.the-tank-swings-at-the-power-its-weapon-recklessness-and-attack-bar-say",
    );
}

/// A ghost (a monster the client shows that the server does not have) is left alone for good:
/// one whose health does not change in GhostDeleteHPTrackerSeconds of fighting it (with the
/// health tracker on), one whose casts never begin GhostMonsterSpellAttemptCount times running,
/// and one the player marks with VTank's /vt deletemonster.
fn the_tank_leaves_a_ghost_monster_alone_for_good() {
    const MONSTER: u32 = 0x8000_0080;
    let swing = format!("melee_attack {MONSTER:#x}");
    // The health tracker: no change in 5 s of fighting.
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::new().with_repeating_attacks(),
        &files,
        vec![monster(MONSTER, "Drudge Skulker", 42.2, 33.8001)],
    );
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableBuffing false",
        "/tank set DeleteGhostMonstersByHPTracker true",
        "/tank set GhostDeleteHPTrackerSeconds 5",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(9.0);
    assert!(
        logged(
            &run,
            "Drudge Skulker is a ghost (its health has not changed in 5 s of fighting)"
        ),
        "{:#?}",
        run.console(TANK)
    );
    let swings = attacks(&mut run);
    run.advance(40.0);
    assert_eq!(attacks(&mut run), swings, "left alone for good");
    // Casts that never begin (the server finds no such target).
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::new().with_cast_failures(vec![0x0403; 4]),
        &files,
        vec![monster(MONSTER, "Drudge Skulker", 42.2, 33.8001), wand()],
    );
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableBuffing false",
        "/tank set Weapon Wand",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(15.0);
    assert!(
        logged(
            &run,
            "Drudge Skulker is a ghost (4 casts at it never began)"
        ),
        "{:#?}",
        run.console(TANK)
    );
    // Marked by the player.
    let (mut run, _) = tank(vec![monster(MONSTER, "Drudge Skulker", 42.2, 33.8001)]);
    run.select(MONSTER);
    run.type_line("/tank vt deletemonster");
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank start");
    run.advance(5.0);
    assert!(!run.sent().contains(&swing), "{:?}", run.sent());
    assert!(run
        .printed()
        .iter()
        .any(|l| l == "[Tank] Drudge Skulker is left alone until the client lets it go"));
    note_asserted("plugins.samples.the-tank-leaves-a-ghost-monster-alone-for-good");
}

/// VTank's information commands: the selected item against the loot profile, its properties, the
/// selected monster against the monster list, a spell against the casting thresholds, pets,
/// the monster variables, the game's tables written to the data folder, and the log's types
/// switched off and on.
fn the_tank_answers_vtanks_information_and_log_commands() {
    const GEM: u32 = 0x8000_00E0;
    const MONSTER: u32 = 0x8000_0080;
    let (mut run, files) = tank(vec![
        ScriptedObject {
            value: 3000,
            ints: vec![(19, 3000)],
            ..held(GEM, "Black Garnet", item_type::GEM)
        },
        monster(MONSTER, "Drudge Skulker", 42.2, 33.85),
    ]);
    run.type_line("/tank profile basic.utl");
    run.select(GEM);
    for line in [
        "/tank vt testitem",
        "/tank vt propertydump",
        "/tank vt testspell 2087",
        "/tank vt testpet",
        "/tank vt listmonstervariables",
        "/tank vt dumpspecies",
        "/tank vt dumpspells",
    ] {
        run.type_line(line);
        run.advance(1.0);
    }
    run.select(MONSTER);
    run.type_line("/tank vt testmonster");
    run.advance(0.5);
    let printed = run.printed();
    let said = |s: &str| printed.iter().any(|l| l.contains(s));
    assert!(
        said("[Tank] Black Garnet: rule Valuables, kept"),
        "{printed:#?}"
    );
    assert!(said("int 19 = 3000"), "{printed:#?}");
    assert!(
        said("[Tank] Might of the Lugians (2087): known; hunting"),
        "{printed:#?}"
    );
    assert!(said("[Tank] no pet now: SummonPets is off"), "{printed:#?}");
    assert!(said("hasshield"), "{printed:#?}");
    assert!(
        said("[Tank] Drudge Skulker: row <DEFAULT>, priority 1, attack, damage auto"),
        "{printed:#?}"
    );
    let read = |path: &str| {
        files
            .clone()
            .read(TANK, path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    assert!(read("dumps/species.txt").contains("3\tDrudge"));
    assert!(read("dumps/spells.txt").contains("2087\tMight of the Lugians"));
    // The log's Misc lines off, then on again.
    run.type_line("/tank vt log Misc off");
    run.type_line("/tank vt setattackbar 0.5");
    run.advance(0.2);
    assert!(
        !logged(&run, "attack bar at 50%"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(run
        .printed()
        .iter()
        .any(|l| l.starts_with("[Tank] log: ") && l.contains("Misc off") && l.contains("Loot on")));
    run.type_line("/tank vt log Misc on");
    run.type_line("/tank vt setattackbar 0.4");
    run.advance(0.2);
    assert!(
        logged(&run, "attack bar at 40%"),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted("plugins.samples.the-tank-answers-vtanks-information-and-log-commands");
}

/// The buffs left out: a buff the player excluded is never cast, an excluded scarab leaves out its
/// level's spells (Might of the Lugians, level 7, gives way to Strength Self I), an item listed as
/// never buffed is not; and after a buff is cast, the others are recast BuffCastRecast_Seconds
/// earlier for a while, so buffs running low are cast together.
fn the_tank_leaves_out_excluded_buffs_scarabs_and_items_and_rebuffs_together() {
    const ARMOR: u32 = 0x8000_00C0;
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::new().with_item_spells(&[(51, "Impenetrability I")]),
        &files,
        vec![
            ScriptedObject {
                locations: Some(0x0000_0200),
                bitfield: bitfield::ATTACKABLE,
                worn: true,
                ..held(ARMOR, "Breastplate", item_type::ARMOR)
            },
            wand(),
        ],
    );
    run.casts_land(true);
    for line in [
        "/tank set EnableNav false",
        "/tank set ExcludedBuffs Armor Self",
        "/tank set BlacklistedSpellComps Platinum Scarab",
        "/tank set NoBuffItems Breastplate",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(6.0);
    let sent = run.sent();
    let cast = |s: &str| sent.iter().filter(|x| *x == s).count();
    assert_eq!(cast("cast 1 0x50000001"), 1, "Strength Self I: {sent:?}");
    assert_eq!(cast("cast 2087 0x50000001"), 0, "not Might of the Lugians");
    assert_eq!(cast("cast 1133 0x50000001"), 0, "not Armor Self");
    assert_eq!(cast("cast 2215 0x50000001"), 1, "Blade Protection Self");
    assert_eq!(
        cast(&format!("cast 51 {ARMOR:#x}")),
        0,
        "not the breastplate"
    );
    // Armor Self let back in: it is cast, and for a while the others are due 1,600 s earlier, so
    // the two with their half hour still on are cast again with it.
    run.type_line("/tank set BuffCastRecast_Seconds 1600");
    run.type_line("/tank set BuffCastRecastReset_Seconds 3");
    run.type_line("/tank set ExcludedBuffs none");
    run.advance(6.0);
    let sent = run.sent();
    let cast = |s: &str| sent.iter().filter(|x| *x == s).count();
    assert_eq!(cast("cast 1133 0x50000001"), 1, "{:#?}", run.console(TANK));
    assert_eq!(cast("cast 1 0x50000001"), 2, "{:#?}", run.console(TANK));
    assert_eq!(cast("cast 2215 0x50000001"), 2, "{:#?}", run.console(TANK));
    note_asserted(
        "plugins.samples.the-tank-leaves-out-excluded-buffs-scarabs-and-items-and-rebuffs-together",
    );
}

/// RandomHelperBuffs: with nothing to fight, every RandomHelperIntervalSeconds the Tank casts a
/// protection it knows on a player nearby; switched off, none, and none on a player of another
/// world, whom no spell reaches.
fn the_tank_casts_random_protections_on_players_nearby() {
    let help = |on: bool, (id, name): (u32, &str)| {
        let files = SharedFiles::default();
        let mut run = tank_in(
            PluginRun::new().with_spells(&[(3002, "Blade Protection Other I", 2)], true),
            &files,
            vec![
                ScriptedObject {
                    id,
                    name: name.into(),
                    obj_type: item_type::CREATURE,
                    bitfield: bitfield::PLAYER,
                    place: Some((42.2, 33.8002)),
                    ..ScriptedObject::default()
                },
                wand(),
            ],
        );
        run.casts_land(true);
        for line in [
            "/tank set EnableNav false",
            "/tank set BuffSpells Nothing",
            &format!("/tank set RandomHelperBuffs {on}"),
            "/tank set RandomHelperIntervalSeconds 5",
            "/tank start",
        ] {
            run.type_line(line);
        }
        run.advance(13.0);
        run
    };
    let bob = (0x5000_0002, "Bob");
    let run = help(true, bob);
    let casts = run
        .sent()
        .iter()
        .filter(|s| s.starts_with("cast 3002"))
        .count();
    assert!(
        casts >= 2,
        "{:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    assert!(
        logged(&run, "helper buff: Blade Protection Other I on Bob"),
        "{:#?}",
        run.console(TANK)
    );
    for (on, who) in [(false, bob), (true, (0x6000_0001, "Bob@coldeve"))] {
        let sent = help(on, who).sent();
        assert!(!sent.iter().any(|s| s.starts_with("cast 3002")), "{who:?}");
    }
    note_asserted("plugins.samples.the-tank-casts-random-protections-on-players-nearby");
}

/// VTank's /vt opt setinall sets an option now and in each settings profile in the data folder,
/// the rest of each profile as it was; and a follow route, which the Tank does not walk, is
/// refused with why, not an error.
fn the_tank_sets_an_option_in_every_profile() {
    let usd = [
        "2",
        "Settings",
        "2",
        "Setting",
        "Value",
        "y",
        "n",
        "1", //
        "s",
        "AttackDistance",
        "d",
        "0.05", //
        "MyMonsters",
        "3",
        "MonsterName",
        "AttackPriority",
        "Attack",
        "y",
        "n",
        "n",
        "1", //
        "s",
        "Drudge Skulker",
        "i",
        "4",
        "b",
        "True",
        "",
    ]
    .join("\r\n");
    let files = SharedFiles::default();
    let mut put = files.clone();
    put.write(TANK, "p1.usd", usd.as_bytes())
        .expect("in memory");
    put.write(TANK, "p2.usd", usd.as_bytes())
        .expect("in memory");
    let mut run = tank_in(PluginRun::new(), &files, Vec::new());
    run.type_line("/tank vt opt setinall AttackPower 75");
    run.advance(0.5);
    assert!(
        run.printed()
            .iter()
            .any(|l| l == "[Tank] AttackPower = 75, and in 2 settings profiles"),
        "{:#?}",
        run.printed()
    );
    for name in ["p1.usd", "p2.usd"] {
        let text = put
            .read(TANK, name)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .expect("kept");
        assert!(
            text.contains("s\r\nAttackPower\r\ni\r\n75\r\n") && text.contains("Drudge Skulker"),
            "{name}: {text}"
        );
    }
    run.type_line("/tank import p1.usd");
    run.type_line("/tank monsters");
    run.advance(0.5);
    assert!(
        run.printed()
            .iter()
            .any(|l| l.contains("2 settings and 1 monster rows read")),
        "the profile reads, its monster list kept: {:#?}",
        run.printed()
    );
    note_asserted("plugins.samples.the-tank-sets-an-option-in-every-profile");
}

/// A meta's chat capture (VTank's ChatMessageCapture) with a color list matches only lines of those
/// chat types and keeps the matched line's type in `capturecolor`; its "seconds in state (P)"
/// condition counts from when the state was entered, a stop and start between, where the plain
/// one counts from the start.
fn a_metas_chat_capture_takes_the_colors_asked_and_its_persistent_seconds_outlast_a_stop() {
    use dereth_plugin_host::Package;
    use dereth_protocol::comms::CommunicationTextboxString;
    let main = r#"
local meta = require("dereth.meta")
local m = meta.new({ start = "Wait", states = {
	Wait = {
		{ meta.chat_capture("^(?<who>\\w+) waves", "3;5"), meta.lua(function(ctx)
			print("captured", ctx.meta.vars.capturegroup_who, ctx.meta.vars.capturecolor)
			ctx.meta:set_state("Timed")
		end) },
	},
	Timed = {
		{ meta.seconds_in_state_ge(3), meta.lua(function(ctx) print("plain at 3") ctx.meta:set_state("Done") end) },
		{ meta.seconds_in_state_persist_ge(3), meta.lua(function(ctx) print("persistent at 3") ctx.meta:set_state("Done") end) },
	},
	Done = {},
} })
on("context.begin", function() m:start() end)
commands.add("restart", "stop and start the meta", function()
	m:stop()
	m:start()
end)
"#;
    let mut run = PluginRun::new();
    run.load(Package {
        origin: "capture".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.capture\"\nname = \"Capture\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    });
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    let line = |text: &str, ty: u32| {
        ui_event(&CommunicationTextboxString {
            text: text.into(),
            text_type: ty,
        })
    };
    // Of type 2 (speech): not one of the colors asked.
    run.server_says(&[line("Alba waves", 2)]);
    run.advance(4.5);
    assert!(
        run.console("test.capture").is_empty(),
        "{:?}",
        run.console("test.capture")
    );
    // Of type 5, five seconds after the meta began: the state it enters counts from its entry.
    run.server_says(&[line("Bob waves", 5)]);
    run.advance(1.0);
    assert_eq!(run.console("test.capture"), ["captured\tBob\t5"]);
    // Stopped and started a second and a half into its state: the persistent count reaches 3 s
    // first.
    run.advance(0.5);
    run.type_line("/restart");
    run.advance(2.5);
    assert_eq!(
        run.console("test.capture"),
        ["captured\tBob\t5", "persistent at 3"],
        "{:?}",
        run.console("test.capture")
    );
    note_asserted(
        "plugins.automation.a-metas-chat-capture-takes-the-colors-asked-and-its-persistent-seconds-outlast-a-stop",
    );
}

/// A place `east` and `north` metres from where the scripted character starts, as map coordinates.
fn off(east: f64, north: f64) -> (f64, f64) {
    (42.2 + north / 240.0, 33.8 + east / 240.0)
}

/// A monster of the scripted world `east` and `north` metres from the character's start.
fn monster_at(id: u32, name: &str, east: f64, north: f64) -> ScriptedObject {
    let (ns, ew) = off(east, north);
    monster(id, name, ns, ew)
}

/// How many console lines contain `s`.
fn logged_count(run: &PluginRun, s: &str) -> usize {
    run.console(TANK).iter().filter(|l| l.contains(s)).count()
}

/// Run the Tank `secs` seconds after `lines`, with navigation on and buffing off.
fn hunt(run: &mut PluginRun, lines: &[&str], secs: f64) {
    run.type_line("/tank set EnableBuffing false");
    for line in lines {
        run.type_line(line);
    }
    run.type_line("/tank start");
    run.advance(secs);
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_hurt_patrol_leaves_a_fight_to_recover_only_when_the_walk_back_is_safe() {
    for case in [
        "clear",
        "wall",
        "exit",
        "guard",
        "disabled",
        "light wound",
        "low mana",
        "enough mana",
        "pause",
        "already safe",
    ] {
        let mut objects = Vec::new();
        if case == "exit" {
            objects.push(ScriptedObject {
                id: 0x8000_5304,
                name: "Exit".into(),
                obj_type: item_type::PORTAL,
                place: Some(off(-6., 0.)),
                ..ScriptedObject::default()
            });
        }
        if case.ends_with("mana") {
            objects.push(wand());
        }
        if case == "guard" {
            objects.push(monster_at(0x8000_5305, "Guard", -23., 0.));
        }
        let (mut run, _) = tank(objects);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        hunt(
            &mut run,
            &[
                "/tank monster priority -1 name==Guard",
                "/tank route new once",
                "/tank route add 42.2N 33.96E",
            ],
            0.5,
        );
        for step in -10..=0 {
            let (ns, ew) = off(f64::from(step) * 2., 0.);
            run.place_player(ns, ew);
            run.advance(0.35);
        }
        if case == "wall" {
            run.wall(off(-6., -6.), off(-6., 6.));
        } else if case == "disabled" {
            run.type_line("/tank set RetreatWhenHurt false");
        } else if case == "already safe" {
            run.set_vitals((55, 100), (100, 100), (100, 100));
            run.advance(0.25);
            let (ns, ew) = off(20., 0.);
            run.place_player(ns, ew);
        }
        let start = run.player_place().unwrap();
        if case.ends_with("mana") {
            run.type_line("/tank set CombatStyle war");
            run.set_vitals(
                (95, 100),
                (100, 100),
                (if case == "low mana" { 30 } else { 77 }, 100),
            );
        } else if case != "already safe" {
            run.set_vitals(
                (if case == "light wound" { 78 } else { 55 }, 100),
                (100, 100),
                (100, 100),
            );
        }
        for _ in 0..120 {
            run.advance(0.1);
            if logged(&run, "moving back to rest") || logged(&run, "sitting to recover") {
                break;
            }
        }
        if case == "pause" {
            run.type_line("/tank pause");
        }
        run.advance(6.);
        let back = (start.1 - run.player_place().unwrap().1) * 240.;
        assert_eq!(
            back > 8.,
            matches!(case, "clear" | "low mana"),
            "{case} {back}: {:?} {:?}",
            run.console(TANK),
            run.moves()
        );
        if case == "clear" {
            for _ in 0..50 {
                if logged(&run, "sitting to recover") {
                    break;
                }
                run.advance(0.1);
            }
            assert!(
                logged(&run, "sitting to recover"),
                "{:?}",
                run.console(TANK)
            );
            run.set_vitals((95, 100), (100, 100), (100, 100));
            run.advance(6.);
            assert!(
                run.player_place().unwrap().1 > start.1,
                "{:?}",
                run.console(TANK)
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-walks-round-walls-and-through-doors-to-a-monster-and-leaves-one-no-route-reaches
#[test]
fn stuck_recovery_only_steps_back_on_clear_recent_ground_and_never_leaves_autorun_on() {
    for case in [
        "clear", "wall", "portal", "guard", "pause", "stop", "no trail",
    ] {
        let mut objects = vec![monster_at(0x8000_0083, "Drudge", 0., 12.)];
        if case == "guard" {
            objects.push(monster_at(0x8000_0084, "Guard", -3., 0.));
        }
        if case == "portal" {
            objects.push(ScriptedObject {
                id: 0x8000_5304,
                name: "Exit".into(),
                obj_type: item_type::PORTAL,
                place: Some(off(-3., 0.)),
                ..ScriptedObject::default()
            });
        }
        let (mut run, _) = tank(objects);
        run.wall(off(-4., 6.), off(4., 6.));
        hunt(&mut run, &["/tank set EnableCombat false"], 0.5);
        if case != "no trail" {
            for east in -5..=0 {
                let (ns, ew) = off(f64::from(east), 0.);
                run.place_player(ns, ew);
                run.advance(0.4);
            }
        }
        if case == "wall" {
            run.wall(off(-1., -2.), off(-1., 2.));
        }
        if case == "guard" {
            run.type_line("/tank monster priority -1 name==Guard");
        }
        run.type_line("/tank set EnableCombat true");
        let (ns, ew) = off(0., 0.);
        for _ in 0..300 {
            run.place_player(ns, ew);
            run.advance(0.1);
            if logged(&run, "stuck:") {
                break;
            }
        }
        assert!(logged(&run, "stuck:"), "{case}: {:?}", run.console(TANK));
        match case {
            "stop" => run.type_line("/tank stop"),
            "pause" => run.type_line("/tank pause"),
            _ => {}
        }
        run.advance(3.);
        let west = (ew - run.player_place().unwrap().1) * 240.;
        let moves = run.moves();
        assert!(
            !moves
                .iter()
                .rev()
                .find(|m| m.starts_with("autorun "))
                .is_some_and(|m| m == "autorun on"),
            "{case}: {moves:?}"
        );
        if case == "clear" {
            assert!(
                (1.0..=5.0).contains(&west),
                "{west}: {:?} {:?}",
                run.moves(),
                run.console(TANK)
            );
        } else {
            assert!(
                west.abs() < 1.,
                "{case} {west}: {:?} {:?}",
                run.moves(),
                run.console(TANK)
            );
        }
    }
}

/// A walk round a wall to a monster that makes no headway (pressing into a door it took for open,
/// say) is given up after a while, and the monster left alone, rather than walked at for minutes.
/// Behaviour: plugins.samples.the-tank-walks-round-walls-and-through-doors-to-a-monster-and-leaves-one-no-route-reaches
#[test]
fn a_walk_to_a_monster_that_makes_no_headway_is_given_up() {
    const MONSTER: u32 = 0x8000_0083;
    let (mut run, _) = tank(vec![monster_at(MONSTER, "Drudge Skulker", 0.0, 12.0)]);
    run.wall(off(-4.0, 6.0), off(4.0, 6.0));
    hunt(&mut run, &[], 0.0);
    let (ns, ew) = off(0.0, 0.0);
    let mut t = 0.0;
    while t < 60.0 && !logged(&run, "leaving Drudge Skulker alone") {
        run.place_player(ns, ew);
        run.advance(0.2);
        t += 0.2;
    }
    assert!(
        logged(
            &run,
            "leaving Drudge Skulker alone for 30 s (cannot reach it: stuck)"
        ),
        "{:#?}",
        run.console(TANK)
    );
    assert!(t < 40.0, "given up after {t:.0} s");
}

/// The owner's ask for the Tank's approach: a monster behind a wall is walked to along the
/// client's route round the wall's end, and one behind a closed door in a wall's gap along the
/// route through the door, which the Tank opens on the way; each is then fought. A monster walled
/// in, which no route reaches, is left alone, and a monster that can be reached is fought after it.
fn the_tank_walks_round_walls_and_through_doors_to_a_monster_and_leaves_one_no_route_reaches() {
    const MONSTER: u32 = 0x8000_0080;
    const DOOR: u32 = 0x8000_0081;
    const OTHER: u32 = 0x8000_0082;
    let swing = format!("melee_attack {MONSTER:#x}");
    // Round a wall: eight metres of wall six metres north, the monster twelve metres north.
    let (mut run, _) = tank(vec![monster_at(MONSTER, "Drudge Skulker", 0.0, 12.0)]);
    run.wall(off(-4.0, 6.0), off(4.0, 6.0));
    hunt(&mut run, &[], 15.0);
    assert!(
        logged(&run, "route to Drudge Skulker: 4 corners"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(
        run.sent().contains(&swing),
        "the monster behind the wall reached and fought: {:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    // Through a door: the wall has a gap the door stands in.
    let door = ScriptedObject {
        id: DOOR,
        name: "Door".into(),
        obj_type: item_type::MISC,
        place: Some(off(0.0, 6.0)),
        door: Some(dereth_testkit::plugins::ScriptedDoor { locked: false }),
        ..ScriptedObject::default()
    };
    let (mut run, _) = tank(vec![monster_at(MONSTER, "Drudge Skulker", 0.0, 12.0), door]);
    run.wall(off(-6.0, 6.0), off(-1.2, 6.0));
    run.wall(off(1.2, 6.0), off(6.0, 6.0));
    hunt(&mut run, &[], 15.0);
    let sent = run.sent();
    let used = sent.iter().position(|s| *s == format!("use {DOOR:#x}"));
    let swung = sent.iter().position(|s| *s == swing);
    assert!(
        used.is_some() && swung.is_some() && used < swung,
        "the door opened on the way, then the monster fought: {sent:?} (console {:#?})",
        run.console(TANK)
    );
    assert!(logged(&run, "opening Door on the way to Drudge Skulker"));
    // Walled in: no route reaches it; it is left alone, and the one that comes is fought.
    let (mut run, _) = tank(vec![monster_at(MONSTER, "Drudge Skulker", 0.0, 12.0)]);
    run.wall(off(-2.0, 10.0), off(2.0, 10.0));
    run.wall(off(2.0, 10.0), off(2.0, 14.0));
    run.wall(off(2.0, 14.0), off(-2.0, 14.0));
    run.wall(off(-2.0, 14.0), off(-2.0, 10.0));
    hunt(&mut run, &[], 4.0);
    assert!(
        logged(
            &run,
            "leaving Drudge Skulker alone for 30 s (cannot reach it: no_route)"
        ),
        "{:#?}",
        run.console(TANK)
    );
    run.spawn(vec![monster_at(OTHER, "Drudge Lurker", 5.0, 0.0)]);
    run.advance(6.0);
    assert!(
        run.sent().contains(&format!("melee_attack {OTHER:#x}")) && !run.sent().contains(&swing),
        "{:?}",
        run.sent()
    );
    note_asserted(
        "plugins.samples.the-tank-walks-round-walls-and-through-doors-to-a-monster-and-leaves-one-no-route-reaches",
    );
}

/// The owner's L-shaped hallway: a route of two waypoints, the second round the corner, out of
/// sight of the first. The Tank walks the leg along the client's route from the start, up the
/// hallway and round the corner, and reaches the waypoint never stuck; with VTank's straight legs
/// (NavStraightLegs) it runs straight at it, into the corner's wall, and is stuck there first.
fn the_tank_walks_a_route_leg_round_a_corner_along_the_clients_route() {
    // A hallway two metres wide, ten metres north and then ten metres east; the first waypoint at
    // its foot, the second at the end of its arm, east round the corner.
    let hallway = |run: &mut PluginRun| {
        run.wall(off(-1.0, -2.0), off(-1.0, 11.0));
        run.wall(off(-1.0, 11.0), off(12.0, 11.0));
        run.wall(off(1.0, -2.0), off(1.0, 9.0));
        run.wall(off(1.0, 9.0), off(12.0, 9.0));
        let (a, b) = (off(0.0, 0.0), off(10.0, 10.0));
        run.type_line("/tank route new once");
        run.type_line(&format!("/tank route add {:.6}N {:.6}E", a.0, a.1));
        run.type_line(&format!("/tank route add {:.6}N {:.6}E", b.0, b.1));
        run.type_line("/tank set EnableCombat false");
        run.type_line("/tank set EnableBuffing false");
    };
    let end = off(10.0, 10.0);
    let near_end = |run: &PluginRun| {
        let (ns, ew, _) = run.player_place().expect("placed");
        dereth_primitives::num::math::hypot((ns - end.0) * 240.0, (ew - end.1) * 240.0) < 2.5
    };
    let (mut run, _) = tank(Vec::new());
    hallway(&mut run);
    run.type_line("/tank start");
    run.advance(15.0);
    assert!(
        near_end(&run),
        "round the corner at the second waypoint: {:?} (console {:#?})",
        run.player_place(),
        run.console(TANK)
    );
    assert!(
        logged(
            &run,
            "waypoint 2 is out of sight; walking the client's route to it"
        ),
        "{:#?}",
        run.console(TANK)
    );
    assert!(logged(&run, "route: finished"), "{:#?}", run.console(TANK));
    assert!(
        !logged(&run, "stuck") && !logged(&run, "round to waypoint"),
        "never stuck: {:#?}",
        run.console(TANK)
    );
    // VTank's straight legs: straight at the waypoint, into the wall, stuck there first and
    // only then round it.
    let (mut run, _) = tank(Vec::new());
    hallway(&mut run);
    run.type_line("/tank set NavStraightLegs true");
    run.type_line("/tank start");
    run.advance(15.0);
    assert!(
        logged(&run, "travelling round to waypoint 2"),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-walks-a-route-leg-round-a-corner-along-the-clients-route",
    );
}

/// A route set again while one of its legs is walked (a meta entering the state it is in anew
/// hands the Tank the same route) is taken up from its nearest waypoint once the walk ends, and
/// runs on to its end.
fn the_tank_takes_up_a_route_set_again_mid_leg_from_its_nearest_waypoint() {
    // The L-shaped hallway, and a meta whose one state walks a route of two waypoints: at the
    // hallway's foot, and round its corner.
    let mut lines: Vec<String> = ["[None]", "1", "uTank2 NAV 1.2", "4", "2"]
        .map(String::from)
        .to_vec();
    for (ns, ew) in [off(0.0, 0.0), off(10.0, 10.0)] {
        lines.extend([
            "0".into(),
            format!("{ew:.6}"),
            format!("{ns:.6}"),
            "0".into(),
            "0".into(),
        ]);
    }
    let route = lines.join("\r\n");
    // The route's bytes, the line break the file puts after them counted in.
    let walk = vec!["ba".to_owned(), (route.len() + 2).to_string(), route];
    let files = SharedFiles::default();
    let mut put = files.clone();
    put.write(
        TANK,
        "metas/walk.met",
        met(&[(ALWAYS, int(0), WALK, walk, "Default")]).as_bytes(),
    )
    .expect("in memory");
    let mut run = tank_in(PluginRun::new(), &files, Vec::new());
    run.wall(off(-1.0, -2.0), off(-1.0, 11.0));
    run.wall(off(-1.0, 11.0), off(12.0, 11.0));
    run.wall(off(1.0, -2.0), off(1.0, 9.0));
    run.wall(off(1.0, 9.0), off(12.0, 9.0));
    for line in [
        "/tank set EnableCombat false",
        "/tank set EnableBuffing false",
        "/tank meta walk.met",
        "/tank start",
    ] {
        run.type_line(line);
    }
    // Under way round the corner, the meta enters its state again.
    let rounding = "waypoint 2 is out of sight; walking the client's route to it";
    for _ in 0..100 {
        if logged(&run, rounding) {
            break;
        }
        run.advance(0.1);
    }
    assert!(logged(&run, rounding), "{:#?}", run.console(TANK));
    run.type_line("/tank vt setmetastate Default");
    run.advance(15.0);
    assert_eq!(
        logged_count(&run, "route from the meta: once, 2 waypoints"),
        2,
        "premise: the meta handed the route over again mid-leg: {:#?}",
        run.console(TANK)
    );
    assert!(
        !logged(&run, "error:"),
        "no error in the step: {:#?}",
        run.console(TANK)
    );
    assert!(
        logged(&run, "route: starting at waypoint 2 of 2"),
        "taken up again from the waypoint nearest: {:#?}",
        run.console(TANK)
    );
    assert!(logged(&run, "route: finished"), "{:#?}", run.console(TANK));
    let end = off(10.0, 10.0);
    let (ns, ew, _) = run.player_place().expect("placed");
    assert!(
        dereth_primitives::num::math::hypot((ns - end.0) * 240.0, (ew - end.1) * 240.0) < 2.5,
        "at the second waypoint: {:?}",
        run.player_place()
    );
    note_asserted(
        "plugins.samples.the-tank-takes-up-a-route-set-again-mid-leg-from-its-nearest-waypoint",
    );
}

/// A monster within melee distance but across a wall is walked to round the wall's end before it
/// is attacked: the server's charge would go the long way round and give up.
fn the_tank_walks_round_a_wall_to_a_monster_a_step_away_across_it_before_attacking() {
    const MONSTER: u32 = 0x8000_0080;
    let swing = format!("melee_attack {MONSTER:#x}");
    // The monster 2.6 m north, within melee distance; a wall between, 1.3 m north, 8 m long.
    let (mut run, _) = tank(vec![monster_at(MONSTER, "Drudge Skulker", 0.0, 2.6)]);
    run.wall(off(-4.0, 1.3), off(4.0, 1.3));
    hunt(&mut run, &[], 15.0);
    assert!(
        logged(&run, "route to Drudge Skulker:"),
        "walked to along the client's route: {:#?}",
        run.console(TANK)
    );
    // Where the swing is made from: past the wall's end, where the monster is in sight.
    let (ns, ew, _) = run.player_place().expect("placed");
    let (north, east) = ((ns - 42.2) * 240.0, (ew - 33.8) * 240.0);
    assert!(
        east.abs() > 4.0 || north > 1.3,
        "round the wall's end: {east:.1} m east, {north:.1} m north"
    );
    assert!(
        run.sent().contains(&swing),
        "and the monster fought there: {:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-walks-round-a-wall-to-a-monster-a-step-away-across-it-before-attacking",
    );
}

/// The Training Academy's hive ramp: a monster just beyond the attack distance, hidden below the
/// ramp's edge, which cuts the line of sight but not the walk. The Tank walks on toward it, past
/// the edge, until it is in sight, and fights it; it does not stand at the attack distance
/// waiting for a line of sight that never comes.
fn the_tank_walks_on_toward_a_monster_hidden_below_a_ramps_edge_until_it_sees_it() {
    const MONSTER: u32 = 0x8000_0080;
    let (mut run, _) = tank(vec![monster_at(MONSTER, "Young Olthoi", 0.0, 7.4)]);
    run.screen(off(-6.0, 4.0), off(6.0, 4.0));
    hunt(&mut run, &[], 15.0);
    assert!(
        run.sent().contains(&format!("melee_attack {MONSTER:#x}")),
        "walked on into sight of it and fought it: {:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    let (ns, _, _) = run.player_place().expect("placed");
    assert!(
        (ns - 42.2) * 240.0 > 4.0,
        "past the ramp's edge: {:.1} m north",
        (ns - 42.2) * 240.0
    );
    note_asserted("plugins.samples.the-tank-walks-on-toward-a-monster-it-cannot-see-until-it-does");
}

/// A townsperson of the scripted world (a creature no one may attack) `east` and `north` metres
/// from the character's start.
fn person_at(id: u32, name: &str, east: f64, north: f64) -> ScriptedObject {
    ScriptedObject {
        bitfield: 0,
        ..monster_at(id, name, east, north)
    }
}

/// Behaviour: plugins.samples.the-tank-walks-round-someone-in-the-way-of-its-charge-before-attacking
#[test]
fn a_melee_hunter_checks_the_charge_through_a_crowd_without_exhausting_the_callback() {
    let mut objects = vec![monster_at(0x8000_0080, "Sparring Golem", 0.0, 5.0)];
    objects.extend((0..2000).map(|i| person_at(0x8001_0000 + i, "Observer", 3.0, 2.0)));
    let mut run = tank_in(
        PluginRun::on_a_work_clock(1.5),
        &SharedFiles::default(),
        objects,
    );
    hunt(&mut run, &["/tank monitor on"], 4.0);
    let lines = run.console(TANK);
    assert!(!logged(&run, "time budget"), "{lines:?}");
    assert_eq!(run.status(TANK), "running", "{lines:?}");
    assert!(sent_count(&run, "melee_attack 0x80000080") > 0, "{lines:?}");
}

/// Where the character stood when it first swung at `monster`, in metres east and north of its
/// start, the Tank run on for at most `secs` seconds.
fn first_swing_from(run: &mut PluginRun, monster: u32, secs: f64) -> Option<(f64, f64)> {
    let swing = format!("melee_attack {monster:#x}");
    let mut left = secs;
    while left > 0.0 {
        if run.sent().contains(&swing) {
            let (ns, ew, _) = run.player_place()?;
            return Some(((ew - 33.8) * 240.0, (ns - 42.2) * 240.0));
        }
        run.advance(0.1);
        left -= 0.1;
    }
    None
}

/// The Training Academy's Sparring Golem: a monster in sight within the attack distance, with the
/// Training Master standing across the straight line to it. From there a melee attack is a charge
/// straight at the monster, which his body stops short (the server charges on into him until the
/// attack gives up as out of reach), so the Tank walks round him first and swings only once nobody
/// stands in the way. Neither someone standing off the line nor a player of another world on it,
/// whom a charge goes through, holds the swing up.
fn the_tank_walks_round_someone_in_the_way_of_its_charge_before_attacking() {
    const GOLEM: u32 = 0x8000_0080;
    const MASTER: u32 = 0x8000_0081;
    // The golem 5 m north, in sight and within the attack distance; the Master halfway, on the line.
    let (mut run, _) = tank(vec![
        monster_at(GOLEM, "Sparring Golem", 0.0, 5.0),
        person_at(MASTER, "Training Master", 0.0, 2.5),
    ]);
    hunt(&mut run, &[], 0.1);
    let (east, north) = first_swing_from(&mut run, GOLEM, 15.0).unwrap_or_else(|| {
        panic!(
            "the golem fought: {:?} (console {:#?})",
            run.sent(),
            run.console(TANK)
        )
    });
    assert!(
        north > 2.5 || east.abs() > 1.0,
        "the first swing made past the Master, not charged through him: from {east:.1} m east, \
         {north:.1} m north (console {:#?})",
        run.console(TANK)
    );
    assert!(
        run.moves().iter().any(|m| m.starts_with("travel ")),
        "walked round him by the client's travel, which goes round people standing on the way, \
         not straight into him: {:?}",
        run.moves()
    );
    // The Master three metres east of the line, or a player of another world on it: the swing is
    // made at once, from the start.
    let visitor = ScriptedObject {
        bitfield: bitfield::PLAYER,
        ..person_at(0x6000_0001, "Bob@coldeve", 0.0, 2.5)
    };
    for other in [person_at(MASTER, "Training Master", 3.0, 2.5), visitor] {
        let who = other.name.clone();
        let (mut run, _) = tank(vec![monster_at(GOLEM, "Sparring Golem", 0.0, 5.0), other]);
        hunt(&mut run, &[], 0.1);
        let (east, north) = first_swing_from(&mut run, GOLEM, 15.0).expect("the golem fought");
        assert!(
            north < 0.5 && east.abs() < 0.5,
            "swung at once from where it stood, {who} there: {east:.1} m east, {north:.1} m north"
        );
    }
    note_asserted(
        "plugins.samples.the-tank-walks-round-someone-in-the-way-of-its-charge-before-attacking",
    );
}

/// A kill in the Training Academy's hive: the Tank's swing at a monster that has just fallen is
/// still charging when its body goes, and the client's automatic targeting selects the next
/// monster, twelve metres off. The swing is dropped rather than sent there (the server would
/// charge across the room, "You charged too far!"); the Tank chooses its next target itself and
/// walks within reach of it before swinging.
fn the_tank_chooses_its_next_target_itself_when_a_fallen_monsters_body_goes_mid_swing() {
    const FALLEN: u32 = 0x8000_0080;
    const NEXT: u32 = 0x8000_0082;
    const CORPSE: u32 = 0x8000_0090;
    let (mut run, _) = tank(vec![
        monster_at(FALLEN, "Young Olthoi", 0.0, 1.5),
        monster_at(NEXT, "Young Olthoi Soldier", 12.0, 0.0),
    ]);
    hunt(&mut run, &[], 0.1);
    // The first swing ends the attack sequence (the monster fell); the Tank swings again, and the
    // client charges that swing.
    let fallen = format!("melee_attack {FALLEN:#x}");
    let mut charging = false;
    for _ in 0..300 {
        run.advance(1.0 / 30.0);
        let building = run.world_mut().combat.build_in_progress;
        if sent_count(&run, &fallen) == 1 && building {
            charging = true;
            break;
        }
    }
    assert!(
        charging,
        "premise: a second swing at the fallen monster charging: {:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    // Its body goes, its corpse comes, and the client selects the next monster.
    let (ns, ew) = off(0.0, 1.5);
    run.remove(FALLEN);
    run.spawn(vec![corpse(CORPSE, "Young Olthoi", ns, ew)]);
    run.select(NEXT);
    let (east, north) = first_swing_from(&mut run, NEXT, 15.0).unwrap_or_else(|| {
        panic!(
            "the next monster fought: {:?} (console {:#?})",
            run.sent(),
            run.console(TANK)
        )
    });
    assert_eq!(sent_count(&run, &fallen), 1, "{:?}", run.sent());
    let off_it = dereth_primitives::num::math::hypot(12.0 - east, north);
    assert!(
        off_it <= 8.0,
        "swung at from within the attack distance, not charged at from where the other fell: \
         {off_it:.1} m off it (console {:#?})",
        run.console(TANK)
    );
    assert!(
        logged(&run, "target_gone"),
        "the swing dropped: {:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-chooses-its-next-target-itself-when-a-fallen-monsters-body-goes-mid-swing",
    );
}

/// VTank's wall detection: of two monsters of one priority, the nearer behind a wall (a bolt would
/// hit the wall), the Tank fights the one in a straight line of sight first.
fn the_tank_fights_a_monster_in_sight_before_one_behind_a_wall() {
    const NEAR: u32 = 0x8000_0080;
    const FAR: u32 = 0x8000_0081;
    let (mut run, _) = tank(vec![
        monster_at(NEAR, "Drudge Near", 0.0, 5.0),
        monster_at(FAR, "Drudge Far", 6.0, 0.0),
        wand(),
    ]);
    run.wall(off(-3.0, 3.0), off(3.0, 3.0));
    hunt(
        &mut run,
        &[
            "/tank set EnableNav false",
            "/tank set Weapon Wand",
            "/tank set TargetSelectMethod 1",
        ],
        6.0,
    );
    let console = run.console(TANK);
    let first = console
        .iter()
        .find(|l| l.contains(" target "))
        .cloned()
        .unwrap_or_default();
    assert!(
        first.contains("target Drudge Far"),
        "the monster in sight first, though the other is nearer: {console:#?}"
    );
    assert!(
        logged(&run, "Flame Bolt I at Drudge Far") && !logged(&run, "at Drudge Near"),
        "{console:#?}"
    );
    note_asserted("plugins.samples.the-tank-fights-a-monster-in-sight-before-one-behind-a-wall");
}

/// The fire ring, arc and streak of the scripted world, by id.
const RING: u32 = 4001;
const ARC: u32 = 4002;
const STREAK: u32 = 4003;

/// A caster Tank knowing a fire ring, arc and streak, with monsters `monsters`.
fn mage(monsters: Vec<ScriptedObject>) -> PluginRun {
    let files = SharedFiles::default();
    let mut all = monsters;
    all.push(wand());
    let mut run = tank_in(
        PluginRun::new()
            .with_spells(
                &[
                    (RING, "Cassius' Ring of Fire", 1),
                    (ARC, "Flame Arc I", 1),
                    (STREAK, "Flame Streak I", 1),
                ],
                true,
            )
            .with_categories(&[(RING, 226)]),
        &files,
        all,
    );
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank set Weapon Wand");
    run.type_line("/tank monster damage fire <DEFAULT>");
    run
}

/// VTank's rings, arcs and streaks: a row marked for rings casts the ring once MinimumRingTargets
/// monsters are within RingDistance, and a bolt with fewer; one marked for rings that does not
/// attack rings with a single monster near; a row marked for streaks casts the streak; with
/// UseArcs the arc is cast at monsters ArcRange away or more, the bolt at nearer ones.
fn the_tank_rings_a_crowd_and_casts_streaks_and_arcs_as_its_rows_and_settings_say() {
    let crowd = || {
        (0..4)
            .map(|i| monster_at(0x8000_0080 + i, "Drudge", 1.0 + f64::from(i), 1.0))
            .collect::<Vec<_>>()
    };
    let mut run = mage(crowd());
    hunt(&mut run, &["/tank monster ring on <DEFAULT>"], 4.0);
    assert!(
        run.sent().contains(&format!("cast {RING}")) && logged(&run, "ring: Cassius' Ring of Fire"),
        "four near: a ring: {:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    let mut run = mage(crowd());
    hunt(
        &mut run,
        &[
            "/tank monster ring on <DEFAULT>",
            "/tank set MinimumRingTargets 5",
        ],
        4.0,
    );
    assert!(
        !run.sent().contains(&format!("cast {RING}")) && logged(&run, "Flame Bolt I at Drudge"),
        "four of five: the bolt: {:#?}",
        run.console(TANK)
    );
    // Rings, not attacks: one monster in ring range is enough.
    let mut run = mage(vec![monster_at(0x8000_0080, "Drudge", 2.0, 2.0)]);
    hunt(
        &mut run,
        &[
            "/tank monster ring on <DEFAULT>",
            "/tank monster attack off <DEFAULT>",
        ],
        4.0,
    );
    assert!(
        run.sent().contains(&format!("cast {RING}")),
        "{:#?}",
        run.console(TANK)
    );
    let mut run = mage(vec![monster_at(0x8000_0080, "Drudge", 2.0, 2.0)]);
    hunt(&mut run, &["/tank monster streak on <DEFAULT>"], 4.0);
    assert!(
        logged(&run, "Flame Streak I at Drudge") && !logged(&run, "Flame Bolt I at"),
        "{:#?}",
        run.console(TANK)
    );
    // Arcs at range: five metres off, with arcs from four metres, then from ten.
    let mut run = mage(vec![monster_at(0x8000_0080, "Drudge", 0.0, 5.0)]);
    hunt(
        &mut run,
        &["/tank set UseArcs true", "/tank set ArcRange 0.0167"],
        4.0,
    );
    assert!(
        logged(&run, "Flame Arc I at Drudge") && !logged(&run, "Flame Bolt I at"),
        "{:#?}",
        run.console(TANK)
    );
    let mut run = mage(vec![monster_at(0x8000_0080, "Drudge", 0.0, 5.0)]);
    hunt(
        &mut run,
        &["/tank set UseArcs true", "/tank set ArcRange 0.0417"],
        4.0,
    );
    assert!(
        logged(&run, "Flame Bolt I at Drudge") && !logged(&run, "Flame Arc I at"),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-rings-a-crowd-and-casts-streaks-and-arcs-as-its-rows-and-settings-say",
    );
}

/// The void curses and damage over time, VTank's FC, Cp, DC and Cs: a curse is recast
/// DebuffPrecastSeconds before it runs out as any debuff is, while damage over time is recast only
/// once it has run its course. Drain Auto drains the monster's health, and its mana when the
/// character's runs low; Harm casts the harm spell.
fn the_tank_casts_void_curses_and_damage_over_time_and_drains_and_harms() {
    const DOT: u32 = 5387;
    const CURSE: u32 = 5371;
    let caster = |spells: &[(u32, &str, u32)]| {
        let files = SharedFiles::default();
        let mut run = tank_in(
            PluginRun::new().with_spells(spells, true),
            &files,
            vec![monster_at(0x8000_0080, "Drudge", 0.0, 2.0), wand()],
        );
        run.type_line("/tank set EnableNav false");
        run.type_line("/tank set Weapon Wand");
        run
    };
    let mut run = caster(&[(DOT, "Corrosion I", 5), (CURSE, "Festering Curse I", 5)]);
    hunt(
        &mut run,
        &[
            "/tank monster attack off <DEFAULT>",
            "/tank monster corrosion on <DEFAULT>",
            "/tank monster festering on <DEFAULT>",
            // Every debuff here lasts half an hour: this is due again at once.
            "/tank set DebuffPrecastSeconds 1797",
        ],
        12.0,
    );
    assert!(
        logged_count(&run, "Festering Curse I on Drudge") >= 2,
        "the curse recast before it runs out: {:#?}",
        run.console(TANK)
    );
    assert_eq!(
        logged_count(&run, "Corrosion I on Drudge"),
        1,
        "damage over time runs its course: {:#?}",
        run.console(TANK)
    );
    let mut run = caster(&[
        (1237, "Drain Health Other I", 2),
        (1260, "Drain Mana Other I", 2),
    ]);
    hunt(&mut run, &["/tank monster damage drain <DEFAULT>"], 3.0);
    assert!(
        logged(&run, "Drain Health Other I at Drudge"),
        "{:#?}",
        run.console(TANK)
    );
    // Under its top-off mark, above the in-fight one: drained from the monster, not restored.
    run.set_vitals((100, 100), (100, 100), (40, 100));
    run.advance(3.0);
    assert!(
        logged(&run, "Drain Mana Other I at Drudge"),
        "mana low: drained from the monster: {:#?}",
        run.console(TANK)
    );
    let mut run = caster(&[(7, "Harm Other I", 2)]);
    hunt(&mut run, &["/tank monster damage harm <DEFAULT>"], 3.0);
    assert!(
        logged(&run, "Harm Other I at Drudge"),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-casts-void-curses-and-damage-over-time-and-drains-and-harms",
    );
}

/// A sword, a wand and a buckler in the pack; the sword wielded.
fn armed() -> Vec<ScriptedObject> {
    vec![
        ScriptedObject {
            locations: Some(loc::MELEE_WEAPON),
            worn: true,
            ..held(0x8000_00D0, "Sword", item_type::MELEE_WEAPON)
        },
        wand(),
        ScriptedObject {
            locations: Some(loc::SHIELD),
            ..held(0x8000_00D2, "Buckler", item_type::ARMOR)
        },
    ]
}

/// VTank's SwitchWandsToDebuff: a monster its row fights with a sword is debuffed with a wand
/// first, then the sword is taken up again; and the row's offhand, a shield, is taken up beside
/// the sword. Without the setting, the sword fights at once, undebuffed.
fn the_tank_debuffs_with_a_wand_before_melee_and_holds_a_shield_beside_its_sword() {
    const MONSTER: u32 = 0x8000_0080;
    let fight = |switch: bool| {
        let mut objects = armed();
        objects.push(monster_at(MONSTER, "Drudge", 0.0, 1.0));
        let (mut run, _) = tank(objects);
        hunt(
            &mut run,
            &[
                "/tank set EnableNav false",
                "/tank set Weapon Sword",
                &format!("/tank set SwitchWandsToDebuff {switch}"),
                "/tank monster imperil on <DEFAULT>",
                "/tank monster offhand Buckler <DEFAULT>",
            ],
            10.0,
        );
        run
    };
    let run = fight(true);
    let sent = run.sent();
    let at = |s: &str| sent.iter().position(|x| x == s);
    let wand_up = at("wield 0x800000b0 0x1000000");
    let imperil = at("cast 23");
    let sword_back = sent
        .iter()
        .enumerate()
        .skip(imperil.unwrap_or(sent.len()))
        .find(|(_, s)| s.starts_with("wield 0x800000d0"))
        .map(|(i, _)| i);
    let shield = at("wield 0x800000d2 0x200000");
    let swing = at(&format!("melee_attack {MONSTER:#x}"));
    assert!(
        wand_up < imperil
            && imperil < sword_back
            && sword_back < swing
            && shield.is_some()
            && shield < swing
            && wand_up.is_some(),
        "the wand to debuff, then the sword and the shield to fight: {sent:?} (console {:#?})",
        run.console(TANK)
    );
    let run = fight(false);
    assert!(
        !run.sent().contains(&"cast 23".to_owned())
            && run.sent().contains(&format!("melee_attack {MONSTER:#x}")),
        "{:?}",
        run.sent()
    );
    note_asserted(
        "plugins.samples.the-tank-debuffs-with-a-wand-before-melee-and-holds-a-shield-beside-its-sword",
    );
}

/// VTank's dispelling: with a vulnerability of level 7 on the character, UseDispelItems uses a Gem
/// of Stillness from the pack, and CastDispelSelf casts Eradicate Life Magic Self; a level 6
/// vulnerability is left.
fn the_tank_dispels_a_heavy_vulnerability_with_an_item_or_its_spell() {
    use dereth_protocol::qualities::MagicUpdateEnchantment;
    use dereth_protocol::types::qualities::Enchantment;
    const GEM: u32 = 0x8000_00E0;
    let vulned = |level7: bool, lines: &[&str], gem: bool| {
        let files = SharedFiles::default();
        let mut objects = vec![wand()];
        if gem {
            objects.push(held(GEM, "Gem of Stillness", item_type::GEM));
        }
        let mut run = tank_in(
            PluginRun::new().with_spells(
                &[
                    (2000, "Fire Vulnerability Other VII", 2),
                    (2001, "Fire Vulnerability Other VI", 2),
                    (3194, "Eradicate Life Magic Self", 2),
                ],
                true,
            ),
            &files,
            objects,
        );
        run.server_says(&[ui_event(&MagicUpdateEnchantment(Enchantment {
            id: if level7 { 2000 } else { 2001 },
            category_word: 2000,
            duration: 300.0,
            // An additive lowering, as a vulnerability's.
            smod: dereth_protocol::types::qualities::StatMod {
                kind: 0x0000_8001,
                key: 1,
                value: -10.0,
            },
            ..Default::default()
        }))]);
        hunt(&mut run, lines, 4.0);
        run
    };
    let run = vulned(true, &["/tank set UseDispelItems true"], true);
    assert!(
        run.sent().contains(&format!("use {GEM:#x}")),
        "{:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    assert!(logged(
        &run,
        "dispelling Fire Vulnerability Other VII with Gem of Stillness"
    ));
    let run = vulned(true, &["/tank set CastDispelSelf true"], false);
    assert!(
        run.sent().contains(&"cast 3194 0x50000001".to_owned()),
        "{:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    let run = vulned(
        false,
        &[
            "/tank set UseDispelItems true",
            "/tank set CastDispelSelf true",
        ],
        true,
    );
    assert!(
        !run.sent().contains(&format!("use {GEM:#x}"))
            && !run.sent().iter().any(|s| s.starts_with("cast 3194")),
        "a level 6 vulnerability is left: {:?}",
        run.sent()
    );
    note_asserted(
        "plugins.samples.the-tank-dispels-a-heavy-vulnerability-with-an-item-or-its-spell",
    );
}

/// VTank's automatic weapon choice: for a row whose weapon is auto, of the weapons the Weapons
/// setting names the one striking with the row's damage type is taken up, a rending one first; on
/// a monster made vulnerable, a critical-strike one first.
fn the_tank_takes_up_the_weapon_for_a_monsters_damage_and_a_striking_one_on_a_vulned_monster() {
    const MONSTER: u32 = 0x8000_0080;
    let sword = |id: u32, name: &str, damage: i32, imbued: i32| ScriptedObject {
        ints: vec![(45, damage), (179, imbued)],
        locations: Some(loc::MELEE_WEAPON),
        ..held(id, name, item_type::MELEE_WEAPON)
    };
    let fight = |lines: &[&str]| {
        let files = SharedFiles::default();
        let mut run = tank_in(
            PluginRun::new().with_spells(&[(3001, "Fire Vulnerability Other I", 2)], true),
            &files,
            vec![
                sword(0x8000_00D1, "Frost Sword", 0x8, 0),
                sword(0x8000_00D2, "Strike Sword", 0x10, 0x1),
                sword(0x8000_00D3, "Fire Sword", 0x10, 0x200),
                wand(),
                monster_at(MONSTER, "Drudge", 0.0, 1.0),
            ],
        );
        hunt(
            &mut run,
            &[
                &[
                    "/tank set EnableNav false",
                    "/tank set Weapons Frost Sword, Strike Sword, Fire Sword",
                    "/tank monster damage fire <DEFAULT>",
                    "/tank monster weapon auto <DEFAULT>",
                ][..],
                lines,
            ]
            .concat(),
            10.0,
        );
        run
    };
    let run = fight(&[]);
    assert!(
        logged(&run, "taking up Fire Sword") && !logged(&run, "taking up Strike Sword"),
        "the fire-rending sword: {:#?}",
        run.console(TANK)
    );
    let run = fight(&[
        "/tank set SwitchWandsToDebuff true",
        "/tank monster vuln on <DEFAULT>",
    ]);
    assert!(
        logged(&run, "Fire Vulnerability Other I on Drudge")
            && logged(&run, "taking up Strike Sword"),
        "vulned: the critical-strike sword: {:#?}",
        run.console(TANK)
    );
    // Keep the appraisal tied to its id even if a sword of the same name is in hand.
    let (mut run, _) = tank(vec![
        sword(0x8000_00D1, "Sword", 0x8, 0),
        sword(0x8000_00D2, "Sword", 0x10, 0x200),
        sword(0x8000_00D3, "Sword", 0x10, 0),
        monster_at(MONSTER, "Drudge", 0.0, 1.0),
    ]);
    hunt(
        &mut run,
        &[
            "/tank monster damage fire <DEFAULT>",
            "/tank monster weapon auto <DEFAULT>",
        ],
        7.0,
    );
    assert_eq!(
        sent_count(&run, "wield 0x800000d2 0x100000"),
        1,
        "{:?}",
        run.sent()
    );
    note_asserted(
        "plugins.samples.the-tank-takes-up-the-weapon-for-a-monsters-damage-and-a-striking-one-on-a-vulned-monster",
    );
}

/// VTank's grenades, Tusker Fists and Random damage type: a fighter whose row is marked for rings
/// throws a grenade the Consumables list names at a crowd, and swings with fewer about; a row set
/// to fists faces the monster and casts Tusker Fists ahead; a row set to random fights with a
/// damage type of those the character has a spell of.
fn the_tank_throws_grenades_at_a_crowd_casts_fists_ahead_and_picks_a_random_damage_type() {
    const BOMB: u32 = 0x8000_00F0;
    let crowd = || {
        (0..4)
            .map(|i| monster_at(0x8000_0080 + i, "Drudge", 1.0 + f64::from(i), 1.0))
            .collect::<Vec<_>>()
    };
    let thrower = |lines: &[&str]| {
        let mut objects = crowd();
        objects.push(ScriptedObject {
            locations: Some(loc::MISSILE_WEAPON),
            stack: Some(10),
            ..held(BOMB, "Fire Bomb", item_type::MISSILE_WEAPON)
        });
        let (mut run, _) = tank(objects);
        hunt(
            &mut run,
            &[
                &[
                    "/tank set EnableNav false",
                    "/tank set Consumables Fire Bomb",
                    "/tank monster ring on <DEFAULT>",
                    "/tank monster damage fire <DEFAULT>",
                ][..],
                lines,
            ]
            .concat(),
            6.0,
        );
        run
    };
    // The grenade taken up to throw (the throw itself is the client's missile attack).
    let run = thrower(&[]);
    assert!(
        run.sent().contains(&format!("wield {BOMB:#x} 0x400000"))
            && logged(&run, "throwing Fire Bomb at Drudge"),
        "{:?} (console {:#?})",
        run.sent(),
        run.console(TANK)
    );
    let run = thrower(&["/tank set MinimumRingTargets 5"]);
    assert!(
        !logged(&run, "throwing Fire Bomb")
            && !run.sent().contains(&format!("wield {BOMB:#x} 0x400000"))
            && run.sent().iter().any(|s| s.starts_with("melee_attack")),
        "{:#?}",
        run.console(TANK)
    );
    // Fists: four metres east of the character, which faces north.
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::new().with_spells(&[(2934, "Tusker Fists", 1)], true),
        &files,
        vec![monster_at(0x8000_0080, "Drudge", 4.0, 0.0), wand()],
    );
    hunt(
        &mut run,
        &[
            "/tank set EnableNav false",
            "/tank set Weapon Wand",
            "/tank monster damage fists <DEFAULT>",
        ],
        4.0,
    );
    let moves = run.moves();
    assert!(
        moves.iter().any(|m| m == "face 90") && run.sent().contains(&"cast 2934".to_owned()),
        "faced, then the fists: {moves:?} {:?}",
        run.sent()
    );
    // Random, knowing fire's bolt alone.
    let files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::new(),
        &files,
        vec![monster_at(0x8000_0080, "Drudge", 0.0, 2.0), wand()],
    );
    hunt(
        &mut run,
        &[
            "/tank set EnableNav false",
            "/tank set Weapon Wand",
            "/tank monster damage random <DEFAULT>",
        ],
        4.0,
    );
    assert!(
        logged(&run, "Drudge: fire, at random") && logged(&run, "Flame Bolt I at Drudge"),
        "{:#?}",
        run.console(TANK)
    );
    note_asserted(
        "plugins.samples.the-tank-throws-grenades-at-a-crowd-casts-fists-ahead-and-picks-a-random-damage-type",
    );
}

/// VTank's DoJiggle, breakable turn and fast-cast buffs: with DoJiggle the caster side-steps after
/// its casts; with the breakable turn, having turned to a monster off to the side it fights one of
/// higher priority that came meanwhile instead; with fast-cast buffs it moves backward while it
/// buffs. Each off, it does none of these.
fn the_tank_side_steps_its_casts_looks_again_after_turning_and_backs_off_to_buff() {
    const A: u32 = 0x8000_0080;
    const BOSS: u32 = 0x8000_0081;
    let jiggle = |on: bool| {
        let (mut run, _) = tank(vec![monster_at(A, "Drudge", 0.0, 5.0), wand()]);
        hunt(
            &mut run,
            &[
                "/tank set EnableNav false",
                "/tank set Weapon Wand",
                &format!("/tank set DoJiggle {on}"),
            ],
            5.0,
        );
        run.moves()
            .iter()
            .any(|m| m == "hold strafe_left" || m == "hold strafe_right")
    };
    assert!(jiggle(true), "side-steps");
    assert!(!jiggle(false));
    // The breakable turn: a monster off to the side; a boss comes while the Tank turns to it.
    let turn = |on: bool| {
        let (mut run, _) = tank(vec![monster_at(A, "Drudge", 5.0, 0.0), wand()]);
        for line in [
            "/tank set EnableNav false",
            "/tank set EnableBuffing false",
            "/tank set Weapon Wand",
            "/tank monster priority 3 Drudge Boss",
            &format!("/tank set BreakableTurn {on}"),
            "/tank start",
        ] {
            run.type_line(line);
        }
        for _ in 0..90 {
            if logged(&run, "target Drudge (") {
                break;
            }
            run.advance(1.0 / 30.0);
        }
        run.spawn(vec![monster_at(BOSS, "Drudge Boss", 0.0, -5.0)]);
        run.advance(4.0);
        run
    };
    let at_first = |run: &PluginRun| {
        run.console(TANK)
            .iter()
            .any(|l| l.ends_with("Flame Bolt I at Drudge"))
    };
    let run = turn(true);
    assert!(
        logged(&run, "turned to Drudge; Drudge Boss comes first")
            && !at_first(&run)
            && logged(&run, "Flame Bolt I at Drudge Boss"),
        "{:#?}",
        run.console(TANK)
    );
    let run = turn(false);
    assert!(
        at_first(&run),
        "without it, the cast at the first goes: {:#?}",
        run.console(TANK)
    );
    // Fast-cast buffs: backward while buffing.
    let backs = |on: bool| {
        let (mut run, _) = tank(vec![wand()]);
        run.casts_land(true);
        run.type_line("/tank set EnableNav false");
        run.type_line(&format!("/tank set FastCastBuffs {on}"));
        run.type_line("/tank start");
        run.advance(4.0);
        run.moves().iter().any(|m| m == "hold backward")
    };
    assert!(backs(true), "backward while buffing");
    assert!(!backs(false));
    note_asserted(
        "plugins.samples.the-tank-side-steps-its-casts-looks-again-after-turning-and-backs-off-to-buff",
    );
}

/// Behaviour: plugins.samples.the-tank-exports-character-status-only-when-enabled
#[test]
fn the_status_report_distinguishes_a_minimized_window_from_a_gap_in_updates() {
    use dereth_client_runtime::frame_hook::ScreenFacts;
    let mut files = SharedFiles::default();
    let mut run = tank_in(
        PluginRun::with_config(|c| c.facts.push("window")),
        &files,
        vec![],
    );
    run.set_screen_facts(Some(ScreenFacts {
        minimized: true,
        ..Default::default()
    }));
    run.type_line("/tank monitor on");
    run.advance(3.0);
    let path = files.list(TANK).pop().unwrap();
    let read = |files: &mut SharedFiles| -> serde_json::Value {
        serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap()
    };
    let row = read(&mut files);
    assert_eq!(row["window"], "minimized");
    assert!(row.get("update_gap").is_none());
    run.set_screen_facts(Some(ScreenFacts::default()));
    let mut run = run.with_frame_rate(0.0625);
    run.advance(16.0);
    let mut run = run.with_frame_rate(10.0);
    run.advance(3.0);
    let row = read(&mut files);
    assert_eq!(row["window"], "background");
    assert!(row["update_gap"].as_u64().unwrap() >= 15, "{row}");
    run.set_screen_facts(Some(ScreenFacts {
        foreground: true,
        ..Default::default()
    }));
    run.advance(65.0);
    let row = read(&mut files);
    assert_eq!(row["window"], "foreground");
    assert!(row.get("update_gap").is_none());
    run.scripted_logout();
    let row = read(&mut files);
    assert!(row.get("window").is_none() && row.get("update_gap").is_none());
}

/// Behaviour: plugins.samples.the-tank-exports-character-status-only-when-enabled
#[test]
fn a_failed_status_write_retries_the_current_character_until_the_player_disables_it() {
    #[derive(Debug)]
    struct BusyFile(SharedFiles, bool);
    impl PluginFiles for BusyFile {
        fn list(&mut self, plugin: &str) -> Vec<String> {
            self.0.list(plugin)
        }
        fn read(&mut self, plugin: &str, path: &str) -> Option<Vec<u8>> {
            self.0.read(plugin, path)
        }
        fn write(&mut self, plugin: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
            if path.starts_with("monitor/") && std::mem::take(&mut self.1) {
                return Err("file busy".into());
            }
            self.0.write(plugin, path, bytes)
        }
    }
    let mut files = SharedFiles::default();
    let mut run = PluginRun::new().with_files(Box::new(BusyFile(files.clone(), true)));
    run.load(read_package(&samples().join("tank")));
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    run.type_line("/tank monitor on");
    assert!(files.list(TANK).is_empty());
    run.set_vitals((77, 100), (70, 100), (80, 100));
    run.advance(4.0);
    let path = files.list(TANK).pop().expect("retried the failed export");
    let bytes = files.read(TANK, &path).expect("snapshot");
    let frame: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    assert_eq!(frame["health"], 77);
    run.type_line("/tank monitor off");
    run.set_vitals((66, 100), (70, 100), (80, 100));
    run.advance(4.0);
    assert_eq!(files.read(TANK, &path).as_ref(), Some(&bytes));
}

fn the_tank_exports_character_status_only_when_enabled() {
    use dereth_protocol::combat::{
        AttackerNotification, DefenderNotification, EvasionAttackerNotification,
        EvasionDefenderNotification,
    };
    use dereth_protocol::comms::CommunicationTextboxString;
    let mut foe = monster_at(0x8000_2700, "Sentry", 1.0, 0.0);
    foe.health = Some((25, 100));
    let (mut run, mut files) = tank(vec![foe]);
    let xp = |run: &mut PluginRun, total, unassigned| {
        let stats = run
            .world_mut()
            .player_qualities_mut()
            .unwrap()
            .int64s
            .get_or_insert_with(Default::default);
        stats.insert(1, total);
        stats.insert(2, unassigned);
        run.frame();
    };
    xp(&mut run, 9_000_000, 0);
    run.set_vitals((90, 100), (70, 100), (80, 100));
    run.advance(2.0);
    assert!(files.list(TANK).is_empty());
    run.type_line("/tank monitor on");
    run.set(TANK, "main.quick:EnableNav", false.into());
    run.type_line("/tank start");
    let magic = |text: &str| {
        ui_event(&CommunicationTextboxString {
            text: text.into(),
            text_type: 7,
        })
    };
    xp(&mut run, 9_030_000, 30_000);
    xp(&mut run, 9_030_000, 0);
    xp(&mut run, 9_110_000, 80_000);
    // Deliver the two sources in separate frames. Raw notifications and
    // combat text from a single frame are delivered on different queues.
    run.server_says(&[magic("Sentry singes you for 5 points with Flame Bolt I.")]);
    run.advance(0.3);
    run.server_says(&[
        magic("Critical hit! You scorch Sentry for 27 points with Flame Bolt I."),
        magic("With Drain Health I you drain 14 points of Health from Sentry."),
        magic("With Drain Mana I you drain 9 points of mana from Sentry."),
        magic("Sentry resists your spell"),
        ui_event(&CommunicationTextboxString {
            text: "You burn Sentry for 99 points with Flame Bolt I.".into(),
            text_type: 2,
        }),
        ui_event(&AttackerNotification {
            defender_name: "Sentry".into(),
            damage: 18,
            critical: 1,
            ..Default::default()
        }),
        ui_event(&DefenderNotification {
            attacker_name: "Sentry".into(),
            damage: 6,
            ..Default::default()
        }),
        ui_event(&EvasionAttackerNotification {
            defender_name: "Sentry".into(),
        }),
        ui_event(&EvasionDefenderNotification {
            attacker_name: "Sentry".into(),
        }),
    ]);
    run.advance(2.0);
    let path = files
        .list(TANK)
        .into_iter()
        .find(|p| p.ends_with(&format!("-{SCRIPTED_PLAYER:08x}.json")))
        .expect("monitor file");
    let bytes = files.read(TANK, &path).expect("status snapshot");
    let frame: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    assert_eq!(frame["character"], "Tester");
    assert_eq!(frame["running"], true);
    assert_eq!(frame["health"], 90);
    assert_eq!(frame["xp_gained"], 110_000);
    assert_eq!(frame["navigation"], false);
    assert_eq!(frame["style"], "auto");
    assert_eq!(frame["summon"], false);
    for (key, value) in [
        ("hits", 1),
        ("damage", 18),
        ("criticals", 1),
        ("misses", 1),
        ("damage_taken", 6),
        ("hits_taken", 1),
        ("evades", 1),
        ("spell_hits", 2),
        ("spell_damage", 41),
        ("spell_damage_taken", 5),
        ("spells_resisted", 1),
        ("last_hit", 6),
        ("damage_6s", 11),
    ] {
        assert_eq!(frame[key], value, "{key}: {frame}");
    }
    assert_eq!(frame["target"], "Sentry", "{frame}");
    assert_eq!(frame["last_hit_kind"], "weapon", "{frame}");
    assert_eq!(frame["last_attacker"], "Sentry", "{frame}");
    assert!(
        (frame["dx"].as_f64().unwrap() - 1.0).abs() < 0.05,
        "{frame}"
    );
    assert!(frame["dy"].as_f64().unwrap().abs() < 0.05, "{frame}");
    assert!(frame["started_at"].is_number());
    assert!(frame.get("preview").is_none());
    assert_eq!(frame["target_health"], 0.25, "{frame}");
    assert!(
        (frame["target_distance"].as_f64().unwrap() - 1.0).abs() < 0.05,
        "{frame}"
    );
    assert!(frame.get("account").is_none());
    run.spawn(vec![
        monster_at(0x8000_2701, "Scout", 7.0, 2.0),
        monster_at(0x8000_2702, "Distant", 30.0, 0.0),
    ]);
    run.receive_buff(0x5000_1234, 2, 1800.0);
    run.advance(6.0);
    run.server_says(&[magic("Scout singes you for 24 points with Flame Bolt I.")]);
    run.advance(2.0);
    let sample = files.read(TANK, &path).expect("scout snapshot");
    let report: serde_json::Value = serde_json::from_slice(&sample).expect("JSON");
    assert_eq!(report["damage_6s"], 24, "{report}");
    assert_eq!(report["last_hit"], 24);
    assert_eq!(report["last_hit_kind"], "spell");
    assert_eq!(report["last_attacker"], "Scout");
    assert_eq!(report["nearby"], 2, "{report}");
    assert_eq!(
        report["monsters"],
        serde_json::json!([[70, 20, 0]]),
        "{report}"
    );
    assert_eq!(report["timed_buffs"], 1, "{report}");
    assert!(
        report["buff_seconds"]
            .as_f64()
            .is_some_and(|s| (1788.0..=1800.0).contains(&s)),
        "{report}"
    );
    run.server_says(&[magic(
        "Private text singes you for 17 points with Flame Bolt I.",
    )]);
    run.advance(2.0);
    let sample = files.read(TANK, &path).expect("unknown attacker");
    let report: serde_json::Value = serde_json::from_slice(&sample).expect("JSON");
    assert_eq!(report["last_hit"], 17);
    assert!(report.get("last_attacker").is_none());
    assert!(!String::from_utf8_lossy(&sample).contains("Private text"));
    run.type_line("/tank pause");
    run.advance(2.0);
    let bytes = files.read(TANK, &path).expect("paused snapshot");
    let frame: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    assert_eq!(frame["pause_reason"], "by you");
    run.set(TANK, "activity.watch", false.into());
    run.type_line("/tank stop");
    run.advance(2.0);
    assert_eq!(files.read(TANK, &path), Some(bytes));
    run.type_line("/tank monitor on");
    run.type_line("/tank start");
    run.advance(2.0);
    run.scripted_logout();
    assert_eq!(files.list(TANK), std::slice::from_ref(&path));
    let bytes = files.read(TANK, &path).expect("logout snapshot");
    let frame: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    assert_eq!(frame["character"], "Tester");
    assert_eq!(frame["state"], "Offline");
    assert_eq!(frame["hits"], 0);
    for key in [
        "last_attacker",
        "last_hit",
        "damage_6s",
        "monsters",
        "nearby",
        "timed_buffs",
        "buff_seconds",
    ] {
        assert!(frame.get(key).is_none(), "{key} {frame}");
    }
    assert!(frame.get("target_health").is_none());
    assert!(frame.get("target_distance").is_none());
    assert!(frame.get("dx").is_none());
    assert!(frame.get("dy").is_none());
    assert_eq!(frame["running"], false);
    assert_eq!(frame["health"], 90);
    note_asserted("plugins.samples.the-tank-exports-character-status-only-when-enabled");
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_busy_character_retries_the_same_target_without_blacklisting_it() {
    let mut run = tank_in(
        PluginRun::new().with_attack_refusals([0x001D; 4]),
        &SharedFiles::default(),
        vec![monster_at(0x8000_0310, "Golem", 0.0, 1.0)],
    );
    hunt(&mut run, &[], 14.0);
    assert!(
        sent_count(&run, "melee_attack 0x80000310") >= 6,
        "{:?}",
        run.console(TANK)
    );
    assert!(
        !logged(&run, "leaving Golem alone"),
        "{:?}",
        run.console(TANK)
    );
}

fn the_tank_favors_melee_threats_and_wounded_monsters() {
    let mut fallen = monster_at(0x8000_2002, "Fallen", 0.0, 1.0);
    fallen.health = Some((0, 100));
    let (mut run, _) = tank(vec![fallen, monster_at(0x8000_2003, "Alive", 0.0, 6.0)]);
    run.type_line("/tank monster priority 1 maxhp>=100");
    run.select(0x8000_2002);
    run.type_line("/tank vt testmonster");
    run.advance(0.5);
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set TargetLock true");
    run.type_line("/tank start");
    run.advance(3.0);
    let lines = run.console(TANK);
    assert!(
        lines
            .iter()
            .find(|line| line.contains("target "))
            .is_some_and(|l| l.contains("target Alive")),
        "a known zero health target cannot keep a lock: {lines:#?}"
    );
    for melee in [false, true] {
        let mut objects: Vec<_> = (0..300)
            .map(|i| monster(0x8000_1000 + i, "Drudge", 42.2 + 4.0 / 240.0, 33.8))
            .collect();
        let mut injured = monster(0x8000_2000, "Wounded", 42.2 + 6.0 / 240.0, 33.8);
        injured.health = Some((12, 100));
        objects.push(injured);
        if melee {
            objects.push(monster(0x8000_2001, "Close", 42.2, 33.8 + 1.0 / 240.0));
        }
        let mut run = tank_in(
            PluginRun::on_a_work_clock(3.0),
            &SharedFiles::default(),
            objects,
        );
        run.set(
            TANK,
            "setup.quick:TargetSelectMethod",
            "melee threats, then wounded".into(),
        );
        run.type_line("/tank monster priority 1 maxhp>=100");
        run.select(0x8000_2000);
        run.type_line("/tank vt testmonster");
        run.advance(0.5);
        run.type_line("/tank set EnableBuffing false");
        run.type_line("/tank start");
        run.advance(3.0);
        let lines = run.console(TANK);
        let target = lines.iter().find(|line| line.contains("target "));
        let want = if melee {
            "target Close"
        } else {
            "target Wounded"
        };
        assert!(target.is_some_and(|l| l.contains(want)), "{lines:#?}");
        assert!(
            !lines.iter().any(|l| l.contains("time budget")),
            "{lines:#?}"
        );
        assert_eq!(run.status(TANK), "running");
    }
    let (mut run, _) = tank(vec![
        monster_at(0x8000_3000, "Behind wall", 0.0, 5.0),
        monster_at(0x8000_3001, "Clear approach", 11.0, 0.0),
    ]);
    run.wall(off(-3.0, 3.0), off(3.0, 3.0));
    hunt(
        &mut run,
        &["/tank set TargetSelectMethod 4", "/tank set EnableNav true"],
        3.0,
    );
    let lines = run.console(TANK);
    assert!(
        lines
            .iter()
            .find(|l| l.contains(" target "))
            .is_some_and(|l| l.contains("Clear approach")),
        "{lines:?}"
    );
    note_asserted("plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters");
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_distant_corpse_with_the_same_name_does_not_end_the_fight_or_count_as_a_kill() {
    const ID: u32 = 0x8000_2170;
    let (mut run, _) = tank(vec![monster_at(ID, "Mite Digger", 1.0, 0.0)]);
    hunt(&mut run, &[], 0.1);
    first_swing_from(&mut run, ID, 10.0).expect("attacking the nearby mite");
    let (ns, ew) = off(12.0, 0.0);
    run.spawn(vec![corpse(0x8000_2171, "Mite Digger", ns, ew)]);
    run.advance(3.0);
    assert_eq!(
        logged_count(&run, "killed Mite Digger"),
        0,
        "{:?}",
        run.console(TANK)
    );
    assert!(sent_count(&run, "melee_attack 0x80002170") > 1);
    // A corpse can arrive before its monster is removed.
    let (ns, ew) = off(1.0, 0.0);
    run.spawn(vec![corpse(0x8000_2172, "Mite Digger", ns, ew)]);
    run.advance(1.0);
    run.remove(ID);
    run.advance(1.0);
    assert_eq!(
        logged_count(&run, "killed Mite Digger"),
        1,
        "{:?}",
        run.console(TANK)
    );
    assert!(!logged(&run, "error:"), "{:?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_late_corpse_in_a_group_does_not_hide_the_surviving_attacker() {
    use dereth_protocol::combat::EvasionDefenderNotification;
    const FIRST: u32 = 0x8000_2180;
    const SECOND: u32 = 0x8000_2181;
    for removed_first in [true, false] {
        let (mut run, _) = tank(vec![monster_at(FIRST, "Mite Scion", 1.4, 0.0)]);
        hunt(&mut run, &[], 0.1);
        first_swing_from(&mut run, FIRST, 8.0).expect("attacked first mite");
        let survivor = if removed_first {
            run.remove(FIRST);
            run.spawn(vec![monster_at(SECOND, "Mite Scion", 1.8, 0.0)]);
            first_swing_from(&mut run, SECOND, 8.0).expect("attacked second mite");
            SECOND
        } else {
            FIRST
        };
        // The corpse has no victim id and lands beside a living mite.
        let (ns, ew) = off(1.8, 0.0);
        run.spawn(vec![corpse(0x8000_2182, "Mite Scion", ns, ew)]);
        run.set_vitals((100, 100), (44, 100), (100, 100));
        run.advance(0.6);
        if !removed_first {
            run.server_says(&[ui_event(&EvasionDefenderNotification {
                attacker_name: "Mite Scion".into(),
            })]);
        }
        let attack = format!("melee_attack {survivor:#x}");
        let before = sent_count(&run, &attack);
        run.advance(2.0);
        assert!(
            sent_count(&run, &attack) > before,
            "{removed_first} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(logged_count(&run, "killed Mite Scion"), 1);
        if removed_first {
            assert!(!logged(&run, "resting at"), "{:?}", run.console(TANK));
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn an_injured_hunter_recovers_before_pulling_but_defends_itself_while_resting() {
    const FAR: u32 = 0x8000_2191;
    const CLOSE: u32 = 0x8000_2192;
    for defend in [false, true] {
        let (mut run, _) = tank(vec![monster_at(FAR, "Sentry", 16.0, 0.0)]);
        run.set_vitals((35, 100), (100, 100), (100, 100));
        hunt(&mut run, &[], 3.0);
        assert!(logged(&run, "resting at"), "{:?}", run.console(TANK));
        assert!(run.moves().is_empty(), "{:?}", run.moves());
        if defend {
            run.spawn(vec![monster_at(CLOSE, "Digger", 1.5, 0.0)]);
            first_swing_from(&mut run, CLOSE, 5.0).expect("defend against a nearby monster");
        } else {
            run.set_vitals((60, 100), (100, 100), (100, 100));
            run.advance(2.0);
            assert!(run.moves().is_empty(), "rest until the idle health mark");
            run.set_vitals((80, 100), (100, 100), (100, 100));
            first_swing_from(&mut run, FAR, 10.0).expect("resume the hunt");
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_resting_patrol_sits_only_in_safety_and_stands_before_resuming_or_yielding_control() {
    for case in [
        "recovered",
        "monster",
        "pause",
        "stop",
        "player",
        "combat",
        "unload",
        "coming closer",
        "switch off",
        "own pet",
        "nearby",
        "disabled",
        "unsupported",
    ] {
        let run = PluginRun::with_config(|config| {
            if case == "unsupported" {
                config.capabilities.retain(|cap| cap.name() != "nav.sit");
            }
        });
        let objects = if matches!(case, "nearby" | "own pet") {
            vec![monster_at(0x8000_5302, "Golem", 24.0, 0.0)]
        } else {
            vec![]
        };
        let mut files = SharedFiles::default();
        let mut run = tank_in(run, &files, objects);
        if case == "own pet" {
            run.world_mut()
                .weenie_mut(ObjectId(0x8000_5302))
                .unwrap()
                .pwd
                .pet_owner = Some(ObjectId(SCRIPTED_PLAYER));
        }
        run.type_line("/tank monitor on");
        run.set_vitals((100, 100), (35, 100), (100, 100));
        if case == "disabled" {
            run.type_line("/tank set SitWhenSafe false");
        }
        hunt(
            &mut run,
            &["/tank route new once", "/tank route add 42.2N 33.96E"],
            3.0,
        );
        let sits = !matches!(case, "nearby" | "disabled" | "unsupported");
        let path = files.list(TANK).pop().expect("status");
        let row: serde_json::Value =
            serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap();
        if sits {
            assert_eq!(row["decision"], "Sitting to recover", "{case} {row}");
        } else if case == "nearby" {
            assert_eq!(row["decision"], "Standing near a monster", "{row}");
        }
        assert!(logged(&run, "resting at"), "{case} {:?}", run.console(TANK));
        assert_eq!(
            run.moves().iter().any(|m| m == "sit"),
            sits,
            "{case} {:?} {:?}",
            run.moves(),
            run.console(TANK)
        );
        match case {
            "recovered" => run.set_vitals((100, 100), (65, 100), (100, 100)),
            "monster" => run.spawn(vec![monster_at(0x8000_5302, "Golem", 1.5, 0.0)]),
            "pause" => run.type_line("/tank pause"),
            "stop" => run.type_line("/tank stop"),
            "player" => run.player_moves(),
            "combat" => {
                run.world_mut().combat.combat_mode = dereth_client_model::combat::CombatMode::Melee
            }
            "unload" => run.unload(TANK),
            "coming closer" => run.spawn(vec![monster_at(0x8000_5302, "Golem", 24.0, 0.0)]),
            "switch off" => run.type_line("/tank set SitWhenSafe false"),
            _ => continue,
        }
        run.advance(2.5);
        assert_eq!(
            run.moves().iter().filter(|m| m.as_str() == "sit").count(),
            1,
            "{case} {:?}",
            run.moves()
        );
        assert_eq!(
            run.moves().iter().filter(|m| m.as_str() == "stand").count(),
            1,
            "{case} {:?}",
            run.moves()
        );
        if case == "monster" {
            assert!(
                sent_count(&run, "melee_attack 0x80005302") > 0,
                "{:?}",
                run.sent()
            );
        }
        if case == "recovered" {
            assert!(
                run.player_place().unwrap().1 > off(2.0, 0.0).1,
                "{:?}",
                run.moves()
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_smart_patrol_keeps_its_potions_for_fights_unless_told_to_use_them_at_rest() {
    for (setting, conserve) in [
        ("/tank set RestWhenIdle true", true),
        ("/tank set RestWhenIdle false", false),
        ("/tank set Consumables Stamina Potion, Health Potion", false),
    ] {
        let (mut run, _) = tank(recovery_potions());
        run.set_vitals((65, 100), (35, 100), (100, 100));
        hunt(
            &mut run,
            &[
                "/tank route new once",
                "/tank route add 42.2N 33.96E",
                setting,
            ],
            3.0,
        );
        if !conserve {
            assert!(
                sent_count(&run, "use 0x80005300") > 0,
                "{setting} {:?}",
                run.sent()
            );
            continue;
        }
        assert!(logged(&run, "resting at"), "{:?}", run.console(TANK));
        assert_eq!(run.moves(), ["sit"]);
        run.set_vitals((70, 100), (60, 100), (100, 100));
        run.advance(3.0);
        assert_eq!(run.moves().get(1).map(String::as_str), Some("stand"));
        assert!(run.moves().len() > 2, "{:?}", run.console(TANK));
        assert!(
            !run.sent().iter().any(|s| s.starts_with("use ")),
            "{:?}",
            run.sent()
        );
        run.set_vitals((35, 100), (60, 100), (100, 100));
        run.advance(3.0);
        assert!(sent_count(&run, "use 0x80005301") > 0, "{:?}", run.sent());
    }
}

fn recovery_potions() -> Vec<ScriptedObject> {
    [
        (0x8000_5300, "Stamina Potion", 4),
        (0x8000_5301, "Health Potion", 2),
    ]
    .into_iter()
    .map(|(id, name, boost)| ScriptedObject {
        ints: vec![(89, boost), (90, 25)],
        ..held(id, name, item_type::MISC)
    })
    .collect()
}

/// The world can hold an item cooldown even after the client's clock runs out.
fn cooldown(run: &mut PluginRun, items: &[u32], duration: f64) {
    for id in items {
        run.world_mut()
            .weenie_mut(ObjectId(*id))
            .unwrap()
            .pwd
            .cooldown_id = Some(7);
    }
    run.set_cooldown(7, Some(duration));
}

/// Behaviour: plugins.samples.the-tank-drinks-a-stamina-potion-before-resting
#[test]
fn a_hunter_skips_a_potion_on_cooldown_and_uses_an_available_one() {
    let mut pack = recovery_potions();
    pack.push(ScriptedObject {
        ints: vec![(89, 4), (90, 25)],
        ..held(0x8000_5311, "Stamina Draught", item_type::MISC)
    });
    let (mut run, _) = tank(pack);
    run.set_vitals((100, 100), (12, 100), (100, 100));
    cooldown(&mut run, &[0x8000_5300], 60.0);
    hunt(&mut run, &[], 3.0);
    assert_eq!(sent_count(&run, "use 0x80005300"), 0, "{:?}", run.sent());
    assert!(sent_count(&run, "use 0x80005311") > 0, "{:?}", run.sent());
}

/// Behaviour: plugins.samples.the-tank-summons-a-pet-of-its-mastery-and-the-monsters-element-once-enough-gather
#[test]
fn a_pet_out_of_sight_can_outlast_its_cooldown_without_marking_the_essence_bad() {
    use dereth_protocol::comms::CommunicationTransientString;
    for server in [true, false] {
        let (mut run, mut files) = tank(vec![
            ScriptedObject {
                effects: Some(0x20),
                structure: Some(50),
                ..held(0x8000_0D01, "Fire Skeleton Essence", item_type::MISC)
            },
            monster_at(0x8000_0D10, "Drudge", 1.5, 0.0),
        ]);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        hunt(
            &mut run,
            &["/tank set SummonPets true", "/tank monitor on"],
            1.0,
        );
        assert_eq!(sent_count(&run, "use 0x80000d01"), 1, "{:?}", run.sent());
        let text = "Tester's Skeleton is already active";
        if server {
            run.server_says(&[ui_event(&CommunicationTransientString {
                text: text.into(),
            })]);
        } else {
            run.receive_tell(0x5000_0001, "Player", text);
        }
        run.advance(2.0);
        let path = files.list(TANK).pop().expect("status");
        let status: serde_json::Value =
            serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap();
        assert_eq!(
            status["pet_status"] == "Pet already active",
            server,
            "{status}"
        );
        assert_eq!(status["summons"], 0);
        assert_eq!(sent_count(&run, "use 0x80000d01"), 1);
        run.advance(6.0);
        assert_eq!(
            sent_count(&run, "use 0x80000d01"),
            if server { 2 } else { 1 },
            "{:?}",
            run.console(TANK)
        );
        assert!(
            sent_count(&run, "melee_attack 0x80000d10") > 0,
            "{:?}",
            run.sent()
        );
    }
}

/// Behaviour: plugins.samples.the-tank-summons-a-pet-of-its-mastery-and-the-monsters-element-once-enough-gather
#[test]
fn a_summoner_waits_for_the_world_to_release_a_shared_cooldown() {
    let essence = |id, name| ScriptedObject {
        effects: Some(0x20),
        structure: Some(50),
        ..held(id, name, item_type::MISC)
    };
    let (mut run, mut files) = tank(vec![
        essence(0x8000_0D01, "Fire Skeleton Essence"),
        essence(0x8000_0D02, "Fire Golem Essence"),
        monster_at(0x8000_0D10, "Drudge", 1.5, 0.0),
    ]);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    cooldown(&mut run, &[0x8000_0D01, 0x8000_0D02], 4.0);
    hunt(
        &mut run,
        &["/tank set SummonPets true", "/tank monitor on"],
        2.0,
    );
    let path = files.list(TANK).pop().expect("status");
    let status = |files: &mut SharedFiles| -> String {
        let row: serde_json::Value =
            serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap();
        row["pet_status"].as_str().unwrap_or_default().to_owned()
    };
    assert!(
        status(&mut files).contains("ready in"),
        "{:?}",
        run.console(TANK)
    );
    run.advance(5.0);
    assert!(
        status(&mut files).contains("cooldown"),
        "{:?}",
        run.console(TANK)
    );
    let uses = |r: &PluginRun| sent_count(r, "use 0x80000d01") + sent_count(r, "use 0x80000d02");
    assert_eq!(uses(&run), 0, "{:?}", run.sent());
    assert!(
        sent_count(&run, "melee_attack 0x80000d10") > 0,
        "{:?}",
        run.sent()
    );
    run.set_cooldown(7, None);
    run.advance(3.0);
    assert_eq!(uses(&run), 1, "{:?}", run.sent());
}

/// Behaviour: plugins.samples.the-tank-drinks-a-stamina-potion-before-resting
#[test]
fn a_patrol_spends_only_surplus_potions_that_fit_below_its_idle_mark() {
    for (stamina, count, boost, drink) in [
        (35, 5, 25, true),
        (35, 4, 25, false),
        (36, 10, 25, false),
        (12, 10, 0, false),
        (20, 6, 20, true),
    ] {
        let (mut run, _) = tank(vec![ScriptedObject {
            ints: vec![(89, 4), (90, boost)],
            stack: Some(count),
            max_stack: Some(100),
            ..held(0x8000_5320, "Stamina Potion", item_type::MISC)
        }]);
        run.set_vitals((100, 100), (stamina, 100), (100, 100));
        hunt(
            &mut run,
            &["/tank route new once", "/tank route add 42.2N 33.96E"],
            2.0,
        );
        assert_eq!(
            sent_count(&run, "use 0x80005320") > 0,
            drink,
            "{stamina} {count} {boost} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        if !drink {
            assert!(logged(&run, "resting at"));
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_hunter_below_its_idle_health_mark_can_spend_a_spare_dose_that_fits_the_whole_bar() {
    for (health, count, drink) in [
        (72, 5, true),
        (72, 4, false),
        (76, 5, false),
        (80, 9, false),
    ] {
        let mut potion = recovery_potions().pop().unwrap();
        potion.stack = Some(count);
        potion.max_stack = Some(100);
        let (mut run, _) = tank(vec![potion]);
        run.set_vitals((health, 100), (100, 100), (100, 100));
        hunt(
            &mut run,
            &["/tank route new once", "/tank route add 42.2N 33.96E"],
            2.0,
        );
        assert_eq!(
            sent_count(&run, "use 0x80005301") > 0,
            drink,
            "{health} {count} {:?}",
            run.sent()
        );
    }
}

/// A monster given up on twice is left alone even in reach, but not while it is hitting the
/// character: resting beside it would only let it finish the fight.
/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_monster_given_up_on_is_fought_again_while_it_hits_the_character() {
    use dereth_protocol::combat::DefenderNotification;
    let (mut run, _) = tank(vec![monster_at(0x8000_5302, "Golem", 1.5, 0.0)]);
    hunt(
        &mut run,
        &[
            "/tank set GiveUpSeconds 5",
            "/tank set BlacklistMonsterTimeoutSeconds 10",
        ],
        0.0,
    );
    for _ in 0..40 {
        if logged_count(&run, "leaving Golem alone") >= 2 {
            break;
        }
        run.advance(1.0);
    }
    assert_eq!(
        logged_count(&run, "leaving Golem alone"),
        2,
        "{:?}",
        run.console(TANK)
    );
    let swings = attacks(&mut run);
    for _ in 0..4 {
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Golem".into(),
            damage_type: 4,
            damage: 5,
            damage_location: 1,
            percent: 0.05,
            ..DefenderNotification::default()
        })]);
        run.advance(1.0);
    }
    assert!(
        attacks(&mut run) > swings,
        "{swings} {:?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn automatic_targeting_heals_before_a_second_heavy_blow_but_preserves_the_threshold_for_small_hits()
{
    use dereth_protocol::combat::DefenderNotification;
    for (method, hit, seconds, heal) in [(4, 34, 1.5, true), (4, 8, 3.0, false), (1, 34, 3.0, true)]
    {
        let mut pack = recovery_potions();
        pack.push(monster_at(0x8000_5302, "Golem", 1.5, 0.0));
        let (mut run, _) = tank(pack);
        run.set_vitals((66 + hit, 100), (100, 100), (100, 100));
        run.type_line(&format!("/tank set TargetSelectMethod {method}"));
        hunt(&mut run, &[], 1.0);
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Golem".into(),
            damage_type: 4,
            damage: hit,
            damage_location: 1,
            percent: f64::from(hit) / 100.0,
            ..DefenderNotification::default()
        })]);
        run.set_vitals((66, 100), (100, 100), (100, 100));
        run.advance(seconds);
        assert_eq!(
            sent_count(&run, "use 0x80005301") > 0,
            heal,
            "{method} {hit} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_rapid_burst_can_trigger_an_early_heal_but_spread_out_hits_cannot() {
    use dereth_protocol::combat::DefenderNotification;
    for (method, gap, idle, heal) in [
        (4, 0.2, 80, true),
        (4, 1.2, 80, false),
        (4, 0.2, 60, false),
        (1, 0.2, 80, true),
    ] {
        let mut pack = recovery_potions();
        pack.push(monster_at(0x8000_5302, "Golem", 1.5, 0.0));
        let (mut run, _) = tank(pack);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.type_line(&format!("/tank set TargetSelectMethod {method}"));
        run.type_line(&format!("/tank set Recharge-NoTarg-HitP {idle}"));
        hunt(&mut run, &[], 1.0);
        for hp in [89, 78, 67] {
            run.server_says(&[ui_event(&DefenderNotification {
                attacker_name: "Golem".into(),
                damage_type: 4,
                damage: 11,
                damage_location: 1,
                percent: 0.11,
                ..Default::default()
            })]);
            run.set_vitals((hp, 100), (100, 100), (100, 100));
            run.advance(gap);
        }
        run.advance(1.5);
        assert_eq!(
            sent_count(&run, "use 0x80005301") > 0,
            heal,
            "{method} {gap} {idle} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn the_live_health_meter_keeps_the_appraised_maximum_without_reporting_stale_hit_points() {
    let mut package = read_package(&samples().join("tank"));
    package.files.insert(
        "main.lua".into(),
        br#"
local monsters = require("monsters")
commands.add("checkhp", "Read target health", function()
    task.spawn(function()
        local target = game.selection()
        await(act.appraise(target.id))
        local h = target:health()
        print("health", h.fraction, h.max, h.current, monsters.maxhp(target))
    end)
end)
"#
        .to_vec(),
    );
    let mut run = PluginRun::new();
    let mut golem = monster_at(0x8000_5302, "Granite Golem", 6.0, 0.0);
    golem.health = Some((95, 120));
    run.load(package);
    run.scripted_world("Tester", vec![golem]);
    run.advance(0.5);
    run.select(0x8000_5302);
    run.world_mut().selected_meters.health = Some(0.25);
    run.type_line("/checkhp");
    run.advance(1.0);
    assert!(
        logged(&run, "health\t0.25\t120\tnil\t120"),
        "{:?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_caster_can_finish_a_wounded_target_in_one_more_hit_before_answering_a_new_melee_threat() {
    use dereth_protocol::comms::CommunicationTextboxString;
    for (name, hit, left, lock, distance, finish) in [
        ("Granite Golem", 26, 21, false, 6., true),
        ("Granite Golem", 14, 21, false, 6., false),
        ("Granite Golem", 50, 41, false, 6., false),
        ("Granite Golem", 57, 43, false, 3.2, true),
        ("Granite Golem", 39, 43, false, 3.2, false),
        ("Granite Golem", 57, 43, true, 3.2, false),
        ("Other", 26, 21, false, 6., false),
        ("Granite Golem", 26, 21, true, 6., false),
    ] {
        let mut wounded = monster_at(0x8000_5302, "Granite Golem", distance, 0.0);
        wounded.health = Some((left, 100));
        let (mut run, _) = tank(vec![
            wand(),
            wounded,
            monster_at(0x8000_5303, "Drudge", 25.0, 0.0),
        ]);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        hunt(&mut run, &["/tank set Weapon Wand"], 2.0);
        // Count an in-flight cast here too. Its completion is logged on the next frame.
        let before = sent_count(&run, "cast 27");
        assert!(before > 0, "{:?}", run.sent());
        let (ns, ew) = off(1.5, 0.0);
        run.move_object(0x8000_5303, ns, ew);
        if lock {
            run.type_line("/tank set TargetLock true");
            run.select(0x8000_5303);
        }
        run.server_says(&[ui_event(&CommunicationTextboxString {
            text: format!("You scorch {name} for {hit} points with Flame Bolt I."),
            text_type: 7,
        })]);
        run.advance(2.0);
        assert_eq!(
            logged_count(&run, "Flame Bolt I at Granite Golem") - before,
            usize::from(finish),
            "{name} {hit} {left} {lock}: {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert!(
            logged_count(&run, "Flame Bolt I at Drudge") > 0,
            "{:?}",
            run.sent()
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_caster_tries_magic_yield_after_two_resisted_attacks_on_the_same_monster() {
    use dereth_protocol::comms::CommunicationTextboxString;
    for case in [
        "resists",
        "hit",
        "drain",
        "another monster",
        "disabled",
        "classic",
        "one attack",
        "chat",
    ] {
        let mut run = tank_in(
            PluginRun::new().with_spells(
                &[(27, "Flame Bolt I", 1), (3001, "Magic Yield Other I", 4)],
                true,
            ),
            &SharedFiles::default(),
            vec![wand(), monster_at(0x8000_5302, "Golem", 3.0, 0.0)],
        );
        run.set_vitals((100, 100), (100, 100), (100, 100));
        match case {
            "classic" => run.type_line("/tank set TargetSelectMethod 1"),
            "disabled" => run.type_line("/tank monster yield off <DEFAULT>"),
            _ => {}
        }
        hunt(&mut run, &["/tank set CombatStyle war"], 0.2);
        let mut attacks = 0;
        for _ in 0..80 {
            run.advance(0.1);
            let shots = sent_count(&run, "cast 27");
            if shots > attacks && (shots <= 2 || shots == 3 && matches!(case, "hit" | "drain")) {
                let text = match (case, shots) {
                    ("another monster", 2) => "Drudge resists your spell.",
                    ("hit", 2) => "You singe Golem for 12 points with Flame Bolt I.",
                    ("drain", 2) => "With Drain Health I you drain 14 points of Health from Golem.",
                    _ => "Golem resists your spell.",
                };
                let repeats = match (case, shots) {
                    ("one attack", 1) => 2,
                    ("one attack", 2) => 0,
                    _ => 1,
                };
                for _ in 0..repeats {
                    run.server_says(&[ui_event(&CommunicationTextboxString {
                        text: text.into(),
                        text_type: if case == "chat" { 3 } else { 7 },
                    })]);
                }
            }
            attacks = shots;
        }
        assert!(
            attacks >= 3,
            "{case} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(
            sent_count(&run, "cast 3001"),
            usize::from(case == "resists"),
            "{case} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_caster_trading_health_for_resists_recovers_before_trying_again() {
    use dereth_protocol::combat::DefenderNotification;
    use dereth_protocol::comms::CommunicationTextboxString;
    for (resists, attacked, expect_heal) in [(2, true, true), (1, true, false), (2, false, false)] {
        let mut run = tank_in(
            PluginRun::new().with_spells(&[(27, "Flame Bolt I", 1)], true),
            &SharedFiles::default(),
            vec![wand(), monster_at(0x8000_5302, "Golem", 1.5, 0.0)],
        );
        run.set_vitals((76, 100), (100, 100), (100, 100));
        hunt(&mut run, &["/tank set CombatStyle war"], 0.2);
        let mut attacks = 0;
        for _ in 0..50 {
            run.advance(0.08);
            if sent_count(&run, "cast 15 0x50000001") > 0 {
                run.set_vitals((92, 100), (100, 100), (100, 100));
            }
            let shots = sent_count(&run, "cast 27");
            if shots > attacks && shots <= resists {
                run.server_says(&[ui_event(&CommunicationTextboxString {
                    text: "Golem resists your spell.".into(),
                    text_type: 7,
                })]);
                if shots == 1 && attacked {
                    run.server_says(&[ui_event(&DefenderNotification {
                        attacker_name: "Golem".into(),
                        damage_type: 4,
                        damage: 9,
                        damage_location: 1,
                        percent: 0.09,
                        ..Default::default()
                    })]);
                }
                run.set_vitals((67, 100), (100, 100), (100, 100));
            }
            attacks = shots;
        }
        assert!(attacks >= 2, "{:?}", run.console(TANK));
        assert_eq!(
            sent_count(&run, "cast 15 0x50000001"),
            usize::from(expect_heal),
            "{resists} {attacked} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_mage_changes_position_after_ineffective_bolts_and_leaves_a_blocked_shot() {
    use dereth_protocol::comms::CommunicationTextboxString;
    for situation in [
        "miss",
        "damage",
        "bar",
        "resist",
        "no health",
        "manual",
        "blocked",
    ] {
        let id = 0x8000_5302;
        let mut golem = monster_at(id, "Golem", 14.0, 0.0);
        if situation != "no health" {
            golem.health = Some((100, 100));
        }
        let mut run = tank_in(
            PluginRun::new().with_spells(&[(27, "Flame Bolt I", 1)], true),
            &SharedFiles::default(),
            vec![wand(), golem],
        );
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.set_spell_range(27, 21.0);
        hunt(
            &mut run,
            &["/tank set EnableCombat false", "/tank set CombatStyle war"],
            0.6,
        );
        for step in 1..=6 {
            let (ns, ew) = off(f64::from(step) * 2.0, 0.0);
            run.place_player(ns, ew);
            run.advance(0.4);
        }
        if situation == "manual" {
            run.type_line("/tank set TargetSelectMethod 1");
        } else if situation == "bar" {
            run.select(id);
            run.world_mut().selected_meters.health = Some(1.0);
        } else if situation == "blocked" {
            run.wall(off(10.0, -4.0), off(10.0, 4.0));
        }
        run.type_line("/tank set EnableCombat true");
        let mut hits = 0;
        let mut bar = 1.0;
        for _ in 0..120 {
            run.advance(0.1);
            let shots = sent_count(&run, "cast 27");
            if shots > hits && situation == "bar" {
                bar -= 0.01;
                run.world_mut().selected_meters.health = Some(bar);
            }
            if shots > hits && matches!(situation, "damage" | "resist") {
                let text = if situation == "damage" {
                    "You singe Golem for 7 points with Flame Bolt I."
                } else {
                    "Golem resists your spell."
                };
                run.server_says(&[ui_event(&CommunicationTextboxString {
                    text: text.into(),
                    text_type: 7,
                })]);
            }
            hits = shots;
        }
        let (_, ew, _) = run.player_place().expect("placed");
        assert_eq!(
            ew < off(8.0, 0.0).1,
            situation == "miss",
            "{situation} {hits} casts {ew} {:?} {:?}",
            run.moves(),
            run.console(TANK)
        );
        if matches!(situation, "miss" | "blocked") {
            assert!(
                logged(&run, "bolts have not landed"),
                "{situation} {:?}",
                run.console(TANK)
            );
            assert!(hits <= 8, "{situation} {hits} casts");
        } else {
            assert!(
                !logged(&run, "bolts have not landed"),
                "{situation} {:?}",
                run.console(TANK)
            );
            assert!(hits > 8, "{situation} {hits} casts");
        }
        assert!(hits >= 3, "{situation} {hits} casts");
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_caster_keeps_falling_back_if_another_attacker_remains_after_a_kill() {
    use dereth_protocol::combat::DefenderNotification;
    for case in ["pursuit", "pause", "alone", "out of range"] {
        let id = 0x8000_5302;
        let mut pack = vec![wand(), monster_at(id, "Lurker", 13.5, 0.0)];
        if case != "alone" {
            let east = if case == "out of range" { 40.0 } else { 14.0 };
            pack.push(monster_at(0x8000_5303, "Lurker", east, 0.5));
        }
        let (mut run, _) = tank(pack);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        hunt(
            &mut run,
            &["/tank set EnableCombat false", "/tank set Weapon Wand"],
            0.6,
        );
        for step in 1..=6 {
            let (ns, ew) = off(f64::from(step) * 2.0, 0.0);
            run.place_player(ns, ew);
            run.advance(0.4);
        }
        run.type_line("/tank set EnableCombat true");
        run.advance(1.6);
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Lurker".into(),
            damage: 32,
            damage_type: 4,
            damage_location: 1,
            percent: 0.32,
            ..Default::default()
        })]);
        run.set_vitals((68, 100), (100, 100), (100, 100));
        for _ in 0..50 {
            if logged(&run, "falling back") {
                break;
            }
            run.advance(0.04);
        }
        assert!(
            logged(&run, "falling back"),
            "{case} {:?}",
            run.console(TANK)
        );
        run.remove(id);
        if case == "pause" {
            run.type_line("/tank pause");
        }
        run.advance(1.5);
        let (_, ew, _) = run.player_place().expect("placed");
        assert_eq!(
            ew < off(8.0, 0.0).1,
            case == "pursuit",
            "{case} {ew} {:?} {:?}",
            run.moves(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_hurt_caster_can_break_away_only_on_a_recent_clear_walk_away_from_attackers() {
    use dereth_protocol::combat::DefenderNotification;
    use dereth_protocol::comms::CommunicationTextboxString;
    for obstacle in [
        "clear",
        "cover",
        "open field",
        "other caster",
        "wall",
        "drop",
        "crowd",
        "toward",
        "portal",
        "no nav",
        "disabled",
        "expired",
        "small hit",
        "critical",
        "manual",
    ] {
        let mut pack = recovery_potions();
        pack.push(wand());
        let ranged = matches!(obstacle, "cover" | "open field" | "other caster");
        let (east, north) = if ranged {
            (12.0, 7.0)
        } else if obstacle == "toward" {
            (10.5, 0.0)
        } else {
            (13.5, 0.0)
        };
        pack.push(monster_at(0x8000_5302, "Golem", east, north));
        if obstacle == "crowd" {
            pack.push(monster_at(0x8000_5303, "Drudge", 6.0, 0.0));
        }
        if obstacle == "portal" {
            let (ns, ew) = off(6.0, 0.0);
            pack.push(ScriptedObject {
                id: 0x8000_5304,
                name: "Exit".into(),
                obj_type: item_type::PORTAL,
                place: Some((ns, ew)),
                ..ScriptedObject::default()
            });
        }
        let (mut run, _) = tank(pack);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        hunt(
            &mut run,
            &["/tank set EnableCombat false", "/tank set Weapon Wand"],
            0.6,
        );
        for step in 1..=6 {
            let (ns, ew) = off(f64::from(step) * 2.0, 0.0);
            run.place_player(ns, ew);
            run.advance(0.4);
        }
        match obstacle {
            "cover" | "other caster" => run.wall(off(-2.0, 3.5), off(10.0, 3.5)),
            "wall" => run.wall(off(10.0, -3.0), off(10.0, 3.0)),
            "drop" => run.ledge(off(10.0, -3.0), off(10.0, 3.0), 8.0),
            "no nav" => run.type_line("/tank set EnableNav false"),
            "disabled" => run.type_line("/tank set RetreatWhenHurt false"),
            "manual" => run.type_line("/tank set TargetSelectMethod 1"),
            "expired" => run.advance(61.0),
            _ => {}
        }
        run.type_line("/tank set EnableCombat true");
        run.advance(1.6);
        let hp = match obstacle {
            "critical" => 19,
            "small hit" => 96,
            _ => 68,
        };
        if ranged {
            let who = if obstacle == "other caster" {
                "Lich"
            } else {
                "Golem"
            };
            run.server_says(&[ui_event(&CommunicationTextboxString {
                text: format!("{who} singes you for 32 points with Flame Bolt I."),
                text_type: 7,
            })]);
        } else {
            run.server_says(&[ui_event(&DefenderNotification {
                attacker_name: "Golem".into(),
                damage_type: 4,
                damage: 100 - hp,
                damage_location: 1,
                percent: f64::from(100 - hp) / 100.0,
                ..DefenderNotification::default()
            })]);
        }
        run.set_vitals((hp, 100), (100, 100), (100, 100));
        run.advance(4.0);
        assert_eq!(
            logged_count(&run, "falling back"),
            usize::from(matches!(obstacle, "clear" | "cover" | "manual")),
            "{obstacle}: {:?} {:?}",
            run.console(TANK),
            run.moves()
        );
        let (_, ew, _) = run.player_place().expect("outdoors");
        assert_eq!(
            ew < off(8.0, 0.0).1,
            matches!(obstacle, "clear" | "cover" | "manual"),
            "{obstacle} {ew}: {:?}",
            run.moves()
        );
        if obstacle == "clear" {
            let before = logged_count(&run, "Flame Bolt I at Golem");
            run.set_vitals((100, 100), (100, 100), (100, 100));
            run.advance(3.0);
            assert!(
                logged_count(&run, "Flame Bolt I at Golem") > before,
                "{:?}",
                run.console(TANK)
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_hunter_resting_on_patrol_heals_from_damage_even_when_no_attacker_is_visible() {
    let (mut run, _) = tank(recovery_potions());
    run.set_vitals((100, 100), (35, 100), (100, 100));
    hunt(
        &mut run,
        &["/tank route new once", "/tank route add 42.2N 33.96E"],
        2.0,
    );
    assert!(logged(&run, "resting at"), "{:?}", run.console(TANK));
    run.set_vitals((28, 100), (32, 100), (100, 100));
    run.advance(3.0);
    assert!(sent_count(&run, "use 0x80005301") > 0, "{:?}", run.sent());
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_large_hit_during_a_stamina_appraisal_changes_the_choice_to_health() {
    use dereth_protocol::combat::EvasionDefenderNotification;
    let mut pack = recovery_potions();
    pack.push(monster_at(0x8000_5302, "Mite", 1.5, 0.0));
    let (mut run, _) = tank(pack);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    hunt(&mut run, &[], 1.0);
    run.server_says(&[ui_event(&EvasionDefenderNotification {
        attacker_name: "Mite".into(),
    })]);
    run.set_vitals((43, 100), (0, 100), (100, 100));
    for _ in 0..60 {
        if sent_count(&run, "appraise 0x80005300") > 0 {
            break;
        }
        run.advance(0.04);
    }
    assert_eq!(
        sent_count(&run, "appraise 0x80005300"),
        1,
        "{:?}",
        run.sent()
    );
    run.set_vitals((18, 100), (0, 100), (100, 100));
    run.advance(3.0);
    let sent = run.sent();
    assert_eq!(
        sent.iter()
            .find(|s| s.starts_with("use "))
            .map(String::as_str),
        Some("use 0x80005301"),
        "{sent:?} {:?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn an_exhausted_defender_restores_stamina_first_unless_health_is_critical() {
    use dereth_protocol::combat::EvasionDefenderNotification;
    for (health, stamina, first) in [
        (43, 0, "use 0x80005300"),
        (12, 0, "use 0x80005301"),
        (43, 18, "use 0x80005301"),
    ] {
        let mut pack = recovery_potions();
        pack.push(monster_at(0x8000_5302, "Mite", 1.5, 0.0));
        let (mut run, _) = tank(pack);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        hunt(&mut run, &[], 1.0);
        run.server_says(&[ui_event(&EvasionDefenderNotification {
            attacker_name: "Mite".into(),
        })]);
        run.set_vitals((health, 100), (stamina, 100), (100, 100));
        run.advance(3.0);
        let sent = run.sent();
        assert_eq!(
            sent.iter()
                .find(|s| s.starts_with("use "))
                .map(String::as_str),
            Some(first),
            "{health} {stamina} {sent:?} {:?}",
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_tired_hunter_recovers_before_another_pull_and_saves_its_potion_for_combat() {
    for stamina in [12, 35] {
        let (mut run, _) = tank(vec![
            monster_at(0x8000_2191, "Sentry", 16.0, 0.0),
            ScriptedObject {
                ints: vec![(89, 4), (90, 25)],
                ..held(0x8000_2192, "Stamina Potion", item_type::MISC)
            },
        ]);
        run.set_vitals((100, 100), (stamina, 100), (100, 100));
        hunt(&mut run, &[], 3.0);
        assert!(logged(&run, "resting at"), "{:?}", run.console(TANK));
        assert!(run.moves().is_empty());
        assert_eq!(sent_count(&run, "use 0x80002192"), 0);
        run.set_vitals((100, 100), (12, 100), (100, 100));
        run.spawn(vec![monster_at(0x8000_2193, "Drudge", 1.5, 0.0)]);
        run.advance(3.0);
        assert!(sent_count(&run, "use 0x80002192") >= 1, "{:?}", run.sent());
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn an_emergency_heal_checks_the_likely_potion_before_examining_unrelated_food() {
    let mut pack = vec![monster_at(0x8000_2194, "Sentry", 1.5, 0.0)];
    for i in 0..300 {
        pack.push(held(0x8000_3000 + i, &format!("Gem {i}"), item_type::MISC));
    }
    for i in 0..25 {
        pack.push(held(0x8000_4000 + i, &format!("Pie {i}"), item_type::FOOD));
    }
    pack.push(ScriptedObject {
        ints: vec![(89, 4), (90, 25)],
        ..held(0x8000_5000, "Strange Healing Tincture", item_type::MISC)
    });
    pack.push(ScriptedObject {
        ints: vec![(89, 2), (90, 25)],
        ..held(0x8000_5001, "Potion of Healing", item_type::MISC)
    });
    let mut run = tank_in(
        PluginRun::on_a_work_clock(3.0),
        &SharedFiles::default(),
        pack,
    );
    run.set_vitals((12, 100), (100, 100), (100, 100));
    hunt(&mut run, &[], 2.0);
    let sent = run.sent();
    let actions: Vec<_> = sent
        .iter()
        .take_while(|s| !s.starts_with("use "))
        .filter(|s| s.starts_with("appraise 0x80004") || s.starts_with("appraise 0x80005"))
        .collect();
    assert!(actions.len() <= 2, "{sent:?}");
    assert!(
        sent_count(&run, "use 0x80005001") > 0,
        "{sent:?} {:?}",
        run.console(TANK)
    );
    assert_eq!(sent_count(&run, "use 0x80005000"), 0);
    assert!(!logged(&run, "time budget"), "{:?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-drinks-a-stamina-potion-before-resting
#[test]
fn a_listed_potion_is_checked_for_the_needed_vital_even_if_another_has_the_same_name() {
    let mut pack = vec![monster_at(0x8000_5200, "Sentry", 1.5, 0.0)];
    for i in 0..6 {
        pack.push(held(0x8000_5210 + i, "Meat Pie", item_type::FOOD));
    }
    for (id, vital) in [(0x8000_5220, 6), (0x8000_5221, 4)] {
        pack.push(ScriptedObject {
            ints: vec![(89, vital), (90, 25)],
            ..held(id, "Stamina Potion", item_type::MISC)
        });
    }
    let (mut run, _) = tank(pack);
    run.set_vitals((100, 100), (10, 100), (100, 100));
    hunt(
        &mut run,
        &["/tank set Consumables Meat Pie, Stamina Potion"],
        2.0,
    );
    assert_eq!(sent_count(&run, "use 0x80005220"), 0);
    assert!(sent_count(&run, "use 0x80005221") > 0, "{:?}", run.sent());
    assert!(!run
        .sent()
        .iter()
        .any(|s| s.starts_with("appraise 0x8000521")));
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn pausing_during_an_appraisal_cancels_the_pending_stamina_potion() {
    let (mut run, _) = tank(vec![ScriptedObject {
        ints: vec![(89, 4), (90, 25)],
        ..held(0x8000_5100, "Stamina Potion", item_type::MISC)
    }]);
    run.set_vitals((100, 100), (10, 100), (100, 100));
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank start");
    for _ in 0..180 {
        if sent_count(&run, "appraise 0x80005100") > 0 {
            break;
        }
        run.frame();
    }
    assert_eq!(
        sent_count(&run, "appraise 0x80005100"),
        1,
        "{:?}",
        run.sent()
    );
    run.type_line("/tank pause");
    run.advance(3.0);
    assert_eq!(sent_count(&run, "use 0x80005100"), 0, "{:?}", run.sent());
    assert!(logged(&run, "paused: by you"), "{:?}", run.console(TANK));
    run.type_line("/tank start");
    run.advance(3.0);
    assert!(sent_count(&run, "use 0x80005100") >= 1);
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn evading_a_missile_while_resting_interrupts_recovery_even_without_health_loss() {
    use dereth_protocol::combat::EvasionDefenderNotification;
    let (mut run, _) = tank(vec![monster_at(0x8000_5190, "Archer", 14.0, 0.0)]);
    run.set_vitals((30, 100), (100, 100), (100, 100));
    hunt(&mut run, &[], 2.0);
    assert!(logged(&run, "resting at"));
    assert!(run.moves().is_empty());
    run.server_says(&[ui_event(&EvasionDefenderNotification {
        attacker_name: "Archer".into(),
    })]);
    assert!(
        first_swing_from(&mut run, 0x8000_5190, 5.0).is_some(),
        "{:?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_missing_heal_component_does_not_keep_the_hunter_from_defending_itself() {
    let mut run = tank_in(
        PluginRun::new().with_cast_failures([0x0400]),
        &SharedFiles::default(),
        vec![wand(), monster_at(0x8000_2198, "Sentry", 1.5, 0.0)],
    );
    run.casts_land(true);
    run.set_vitals((35, 100), (100, 100), (100, 100));
    hunt(&mut run, &["/tank set HealSpells 15"], 10.0);
    assert_eq!(
        sent_count(&run, "cast 15 0x50000001"),
        1,
        "{:?}",
        run.sent()
    );
    assert!(sent_count(&run, "cast 27") > 0, "{:?}", run.sent());
}

/// Badly hurt with nothing to heal with, the Tank walks away from a monster that wanders up to it
/// without coming at it, back the way it came, rather than fight it at a fraction of its health;
/// with health enough it fights.
/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn badly_hurt_with_nothing_to_heal_with_the_tank_walks_away_from_a_monster_that_comes_near() {
    const DRUDGE: u32 = 0x8000_21b0;
    for health in [40, 100] {
        let (mut run, _) = tank(Vec::new());
        run.set_vitals((100, 100), (100, 100), (100, 100));
        hunt(&mut run, &[], 0.6);
        for step in 1..=6 {
            let (ns, ew) = off(f64::from(step) * 2.0, 0.0);
            run.place_player(ns, ew);
            run.advance(0.4);
        }
        run.set_vitals((health, 100), (100, 100), (100, 100));
        run.advance(1.0);
        run.spawn(vec![monster_at(DRUDGE, "Drudge", 17.0, 0.0)]);
        run.advance(4.0);
        let (_, ew, _) = run.player_place().expect("placed");
        if health == 40 {
            assert!(
                logged(&run, "keeping clear of Drudge at 40% health"),
                "{:#?}",
                run.console(TANK)
            );
            assert!(
                ew < off(9.0, 0.0).1,
                "walked back: {ew} {:#?}",
                run.console(TANK)
            );
        } else {
            assert!(!logged(&run, "keeping clear"), "{:#?}", run.console(TANK));
        }
    }
}

/// Getting away on a patrol that doubles back out of a dead end: the Tank goes by how far the
/// ground is from where it stands, not how far back along the patrol, so it does not "get away"
/// to the waypoint beside it.
/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn keeping_clear_on_a_patrol_that_doubles_back_goes_to_ground_that_is_actually_away() {
    const DRUDGE: u32 = 0x8000_21b1;
    let (mut run, _) = tank(Vec::new());
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.type_line("/tank route new once");
    for (east, north) in [(0.0, 0.0), (14.0, 0.0), (2.0, 0.0), (2.0, 40.0)] {
        let (ns, ew) = off(east, north);
        run.place_player(ns, ew);
        run.advance(0.2);
        run.type_line("/tank route add");
    }
    let (ns, ew) = off(0.0, 0.0);
    run.place_player(ns, ew);
    hunt(&mut run, &[], 0.0);
    let mut t = 0.0;
    while t < 60.0 && run.player_place().expect("placed").0 < off(0.0, 6.0).0 {
        run.advance(0.2);
        t += 0.2;
    }
    let (ns, _, _) = run.player_place().expect("placed");
    assert!(ns >= off(0.0, 6.0).0, "{:#?}", run.console(TANK));
    run.set_vitals((40, 100), (100, 100), (100, 100));
    run.advance(1.0);
    // It wanders up ahead of the character, from where the patrol goes on.
    let north = (run.player_place().expect("placed").0 - off(0.0, 0.0).0) * 240.0;
    run.spawn(vec![monster_at(DRUDGE, "Drudge", 2.0, north + 5.0)]);
    let mut east = f64::MIN;
    for _ in 0..40 {
        run.advance(0.2);
        east = east.max(run.player_place().expect("placed").1);
    }
    let line = run
        .console(TANK)
        .into_iter()
        .find(|l| l.contains("keeping clear of Drudge at 40% health"))
        .unwrap_or_else(|| panic!("{:#?}", run.console(TANK)));
    let metres: f64 = line
        .split(": ")
        .nth(1)
        .and_then(|s| s.split(" m").next())
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or_else(|| panic!("{line}"));
    assert!(metres >= 10.0, "{line}");
    assert!(
        east > off(10.0, 0.0).1,
        "walked east, out of the dead end: {east} {:#?}",
        run.console(TANK)
    );
    // Nor, with nothing to heal with, does it then go back to fight it.
    assert!(!logged(&run, "target Drudge"), "{:#?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_kind_of_monster_that_killed_the_character_twice_is_no_longer_pulled() {
    use dereth_protocol::combat::DefenderNotification;
    const SENTRY: u32 = 0x8000_21a0;
    let (mut run, _) = tank(vec![monster_at(SENTRY, "Sentry", 1.5, 0.0)]);
    hunt(&mut run, &[], 0.0);
    let swings = |run: &PluginRun| sent_count(run, &format!("melee_attack {SENTRY:#x}"));
    first_swing_from(&mut run, SENTRY, 5.0).expect("a Sentry is fought at first");
    for _ in 0..2 {
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Sentry".into(),
            damage_type: 4,
            damage: 30,
            ..Default::default()
        })]);
        run.advance(0.5);
        run.die();
        run.advance(15.0);
    }
    assert!(
        logged(
            &run,
            "leaving Sentry alone unless attacked: it killed the character twice"
        ),
        "{:?}",
        run.console(TANK)
    );
    let before = swings(&run);
    run.advance(10.0);
    assert_eq!(swings(&run), before, "{:?}", run.sent());
}

/// A kind left alone is still fought when one of it strikes, even with two of that name at hand,
/// where the blow cannot say which one it was.
/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_kind_left_alone_is_fought_when_one_of_two_of_that_name_strikes() {
    use dereth_protocol::combat::DefenderNotification;
    const SENTRIES: [u32; 2] = [0x8000_21a2, 0x8000_21a3];
    let (mut run, _) = tank(vec![
        monster_at(SENTRIES[0], "Sentry", 1.5, 0.0),
        monster_at(SENTRIES[1], "Sentry", 0.0, 1.5),
    ]);
    hunt(&mut run, &[], 0.0);
    let swings = |run: &PluginRun| {
        SENTRIES
            .iter()
            .map(|id| sent_count(run, &format!("melee_attack {id:#x}")))
            .sum::<usize>()
    };
    assert!(
        first_swing_from(&mut run, SENTRIES[0], 5.0).is_some()
            || first_swing_from(&mut run, SENTRIES[1], 5.0).is_some(),
        "a Sentry is fought at first"
    );
    for _ in 0..2 {
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Sentry".into(),
            damage_type: 4,
            damage: 30,
            ..Default::default()
        })]);
        run.advance(0.5);
        run.die();
        run.advance(15.0);
    }
    assert!(
        logged(
            &run,
            "leaving Sentry alone unless attacked: it killed the character twice"
        ),
        "{:?}",
        run.console(TANK)
    );
    let before = swings(&run);
    run.advance(10.0);
    assert_eq!(swings(&run), before, "{:?}", run.sent());
    run.server_says(&[ui_event(&DefenderNotification {
        attacker_name: "Sentry".into(),
        damage_type: 4,
        damage: 5,
        ..Default::default()
    })]);
    run.advance(3.0);
    assert!(swings(&run) > before, "{:#?}", run.console(TANK));
}

/// Past `StopAfterDeaths` the run stops for good: Tank says why and logs the character out (with
/// `LogOutOnGiveUp`), rather than leave it standing where it keeps dying.
/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn past_its_deaths_the_run_stops_for_good_and_logs_out_saying_why() {
    for (log_out, deaths, why) in [
        (true, 2, "died 2 times"),
        (false, 2, "died 2 times"),
        (true, 1, "died once"),
    ] {
        let (mut run, _) = tank(vec![monster_at(0x8000_219a, "Sentry", 1.5, 0.0)]);
        run.host().set_world_policy(
            dereth_plugin_host::policy_doc::parse(
                "policy_version = 1\n[automation]\ndefault = \"allow\"\nsession = \"allow\"\n",
            )
            .expect("a policy"),
        );
        hunt(
            &mut run,
            &[
                &format!("/tank set StopAfterDeaths {deaths}"),
                &format!("/tank set LogOutOnGiveUp {log_out}"),
            ],
            0.0,
        );
        for _ in 0..deaths {
            run.die();
            run.advance(15.0);
        }
        assert!(
            logged(&run, &format!("stopped for good: {why}")),
            "{:?}",
            run.console(TANK)
        );
        assert_eq!(
            run.moves().iter().any(|m| m == "log_off"),
            log_out,
            "{:?} {:#?}",
            run.moves(),
            run.console(TANK)
        );
        // The character screen says why, too.
        assert_eq!(
            run.moves()
                .iter()
                .any(|m| m == "notice Tank: Logged out after stopping: too many deaths"),
            log_out,
            "{:?}",
            run.moves()
        );
        assert!(
            run.printed()
                .iter()
                .any(|l| l.starts_with(&format!("[Tank] Stopped: {why}."))),
            "{:?}",
            run.printed()
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn the_tank_goes_back_to_work_after_a_death_and_stops_after_three_in_twenty_minutes() {
    let (mut run, _) = tank(vec![monster_at(0x8000_2199, "Sentry", 1.5, 0.0)]);
    hunt(&mut run, &[], 0.0);
    let stopped = |run: &PluginRun| logged(run, "died 3 times in 20 minutes");
    for death in 1..=3 {
        run.die();
        run.advance(15.0);
        assert_eq!(stopped(&run), death == 3, "{:?}", run.console(TANK));
        if death < 3 {
            assert!(
                !logged(&run, "stopped: died"),
                "the first deaths do not stop it: {:?}",
                run.console(TANK)
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn an_ineffective_heal_cannot_starve_attacks_or_repeat_through_death() {
    for dies in [true, false] {
        let (mut run, _) = tank(vec![wand(), monster_at(0x8000_2198, "Sentry", 1.5, 0.0)]);
        run.casts_land(true);
        run.set_vitals((35, 100), (100, 100), (100, 100));
        // Stopped by the death, so a heal after it would be the interrupted one repeated.
        hunt(
            &mut run,
            &["/tank set HealSpells 15", "/tank set StopMacroOnDeath true"],
            0.0,
        );
        for _ in 0..50 {
            if sent_count(&run, "cast 15 0x50000001") > 0 {
                break;
            }
            run.advance(0.1);
        }
        if dies {
            run.die();
        }
        run.advance(10.0);
        assert_eq!(
            sent_count(&run, "cast 15 0x50000001"),
            if dies { 1 } else { 2 },
            "{:?}",
            run.sent()
        );
        assert!(!logged(&run, "healed 35%"), "{:?}", run.console(TANK));
        if !dies {
            assert!(sent_count(&run, "cast 27") > 0, "{:?}", run.sent());
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_recent_hit_breaks_a_tie_only_for_an_identifiable_attacker() {
    use dereth_protocol::combat::DefenderNotification;
    for (twins, priority, wound, want) in [
        (false, 1, false, "Sentry"),
        (true, 1, false, "Drudge"),
        (false, 2, false, "Drudge"),
        (false, 1, true, "Drudge"),
    ] {
        let mut drudge = monster_at(0x8000_2100, "Drudge", 4.0, 0.0);
        if wound {
            drudge.health = Some((15, 100));
        }
        let mut objects = vec![drudge, monster_at(0x8000_2101, "Sentry", 6.0, 0.0)];
        if twins {
            objects.push(monster_at(0x8000_2102, "Sentry", 7.0, 0.0));
        }
        let (mut run, _) = tank(objects);
        run.type_line("/tank set EnableBuffing false");
        if wound {
            // A creature's health is public once the server has answered its appraisal.
            run.type_line("/tank monster priority 1 maxhp>=100");
            run.select(0x8000_2100);
            run.type_line("/tank vt testmonster");
            run.advance(0.5);
        }
        run.type_line(&format!("/tank monster priority {priority} Drudge"));
        run.type_line("/tank start");
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Sentry".into(),
            damage_type: 4,
            damage: 8,
            damage_location: 1,
            percent: 0.1,
            ..DefenderNotification::default()
        })]);
        run.advance(3.0);
        let lines = run.console(TANK);
        let first = lines.iter().find(|l| l.contains(" target "));
        assert!(
            first.is_some_and(|l| l.contains(want)),
            "twins {twins}, priority {priority}, wounded {wound}: {lines:?}"
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_dangerous_identifiable_attacker_breaks_a_melee_tie_but_never_overrides_player_priority() {
    use dereth_protocol::combat::DefenderNotification;
    use dereth_protocol::comms::CommunicationTextboxString;
    const FIRST: u32 = 0x8000_219a;
    const SECOND: u32 = 0x8000_219b;
    for case in [
        "heavy", "spell", "burst", "even", "twins", "priority", "manual",
    ] {
        let (mut run, _) = tank(vec![
            monster_at(FIRST, "Silver Rat", 1.0, 0.0),
            monster_at(SECOND, "Sewer Rat", 1.5, 0.0),
        ]);
        run.set_vitals((150, 150), (100, 100), (100, 100));
        match case {
            "twins" => run.spawn(vec![monster_at(SECOND + 1, "Sewer Rat", 1.6, 0.0)]),
            "priority" => run.type_line("/tank monster priority 2 Silver Rat"),
            "manual" => run.type_line("/tank set TargetSelectMethod 1"),
            _ => {}
        }
        hunt(&mut run, &[], 0.1);
        first_swing_from(&mut run, FIRST, 5.0).expect("began on the closer rat");
        let blow = |name: &str, damage| {
            ui_event(&DefenderNotification {
                attacker_name: name.to_owned(),
                damage_type: 4,
                damage,
                ..Default::default()
            })
        };
        run.server_says(&[blow("Silver Rat", if case == "even" { 38 } else { 1 })]);
        match case {
            "spell" => run.server_says(&[ui_event(&CommunicationTextboxString {
                text: "Sewer Rat hits you for 40 points with Fire Bolt III.".into(),
                text_type: 7,
            })]),
            "burst" => run.server_says(&[blow("Sewer Rat", 18), blow("Sewer Rat", 17)]),
            _ => run.server_says(&[blow("Sewer Rat", 40)]),
        }
        run.advance(3.0);
        assert_eq!(
            sent_count(&run, "melee_attack 0x8000219b") > 0,
            matches!(case, "heavy" | "spell" | "burst"),
            "{case}: {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_nearby_attacker_does_not_split_a_melee_fight_between_equal_threats() {
    use dereth_protocol::combat::DefenderNotification;
    const FIRST: u32 = 0x8000_219a;
    const SECOND: u32 = 0x8000_219b;
    let (mut run, _) = tank(vec![
        monster_at(FIRST, "Drudge", 1.0, 0.0),
        monster_at(SECOND, "Sentry", 1.5, 0.0),
    ]);
    hunt(&mut run, &[], 0.1);
    first_swing_from(&mut run, FIRST, 5.0).expect("attacking the closest threat");
    run.server_says(&[ui_event(&DefenderNotification {
        attacker_name: "Sentry".into(),
        damage_type: 4,
        damage: 6,
        ..Default::default()
    })]);
    run.advance(3.0);
    assert_eq!(
        sent_count(&run, "melee_attack 0x8000219b"),
        0,
        "{:?}",
        run.sent()
    );
    assert!(
        sent_count(&run, "melee_attack 0x8000219a") >= 2,
        "{:?}",
        run.sent()
    );
    run.type_line("/tank monster priority 2 Sentry");
    first_swing_from(&mut run, SECOND, 5.0).expect("obey a higher priority");
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_repeating_sequence_needs_no_more_requests_until_it_stops_or_goes_silent() {
    use dereth_protocol::combat::CombatHandleAttackDoneEvent;
    const ID: u32 = 0x8000_219c;
    for canceled in [false, true] {
        let mut run = tank_in(
            PluginRun::new().with_repeating_attacks(),
            &SharedFiles::default(),
            vec![monster_at(ID, "Sentry", 1.0, 0.0)],
        );
        hunt(&mut run, &[], 0.1);
        first_swing_from(&mut run, ID, 5.0).expect("began an attack");
        for _ in 0..6 {
            run.advance(1.0);
            run.server_says(&[ui_event(&CombatHandleAttackDoneEvent { error: 0 })]);
        }
        let requests = |r: &PluginRun| sent_count(r, "melee_attack 0x8000219c");
        assert_eq!(requests(&run), 1, "ongoing sequence: {:?}", run.sent());
        if canceled {
            run.server_says(&[ui_event(&CombatHandleAttackDoneEvent { error: 0x0036 })]);
        }
        run.advance(if canceled { 2.0 } else { 6.0 });
        assert_eq!(requests(&run), 2, "canceled {canceled}: {:?}", run.sent());
        run.type_line("/tank set EnableCombat false");
        run.advance(6.0);
        assert_eq!(requests(&run), 2, "{:?}", run.sent());
        assert!(sent_count(&run, "CancelAttack") > 0, "{:?}", run.sent());
    }
}

/// Drinking potions as fast as a monster's blows take the health back: the Tank fights it rather
/// than spend every turn on another potion, while it has a third of its health.
/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn potions_that_do_not_keep_up_with_the_blows_give_way_to_the_fight() {
    use dereth_protocol::combat::DefenderNotification;
    const WASP: u32 = 0x8000_21c0;
    let mut pack = vec![monster_at(WASP, "Wasp", 1.5, 0.0)];
    for i in 0..12 {
        pack.push(ScriptedObject {
            ints: vec![(89, 2), (90, 25)],
            ..held(0x8000_21c1 + i, "Potion of Healing", item_type::FOOD)
        });
    }
    let mut run = tank_in(
        PluginRun::new().with_swing_seconds(2.5),
        &SharedFiles::default(),
        pack,
    );
    run.set_vitals((100, 100), (100, 100), (100, 100));
    hunt(&mut run, &[], 0.1);
    first_swing_from(&mut run, WASP, 5.0).expect("the wasp is fought");
    // Each potion gives ten points back, and the blows take them away again before the next.
    let drinks = |run: &PluginRun| {
        run.sent()
            .iter()
            .filter(|s| s.starts_with("use 0x800021c"))
            .count()
    };
    let (mut health, mut drunk) = (45_u32, 0);
    for _ in 0..80 {
        if drinks(&run) > drunk {
            drunk = drinks(&run);
            health = 55;
        } else {
            health = health.saturating_sub(3).max(45);
        }
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Wasp".into(),
            damage_type: 4,
            damage: 3,
            ..Default::default()
        })]);
        run.set_vitals((health, 100), (100, 100), (100, 100));
        run.advance(0.5);
    }
    // After the third potion the fight goes on, with a potion only now and then.
    let uses: Vec<usize> = run
        .sent()
        .iter()
        .enumerate()
        .filter(|(_, s)| s.starts_with("use 0x800021c"))
        .map(|(i, _)| i)
        .collect();
    let swing = format!("melee_attack {WASP:#x}");
    assert!(uses.len() >= 3, "{:#?}", run.console(TANK));
    let after = &run.sent()[uses[2]..];
    let swings = after.iter().filter(|s| **s == swing).count();
    let potions = after
        .iter()
        .filter(|s| s.starts_with("use 0x800021c"))
        .count();
    assert!(
        swings >= 10 && swings >= 3 * potions,
        "{swings} swings, {potions} potions after the third: {:#?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_hunter_can_heal_during_a_long_server_charge() {
    const ID: u32 = 0x8000_219d;
    let potion = ScriptedObject {
        ints: vec![(89, 2), (90, 25)],
        ..held(0x8000_219e, "Potion of Healing", item_type::FOOD)
    };
    let mut run = tank_in(
        PluginRun::new().with_swing_seconds(15.0),
        &SharedFiles::default(),
        vec![monster_at(ID, "Sentry", 6.0, 0.0), potion],
    );
    run.set_vitals((100, 100), (100, 100), (100, 100));
    hunt(&mut run, &[], 0.1);
    first_swing_from(&mut run, ID, 5.0).expect("started a charge");
    run.set_vitals((28, 100), (100, 100), (100, 100));
    run.advance(3.0);
    let actions = run.sent();
    let heal = actions
        .iter()
        .position(|a| a == "use 0x8000219e")
        .unwrap_or_else(|| panic!("no heal: {actions:?}"));
    assert!(
        actions[..heal].iter().any(|a| a == "CancelAttack"),
        "{actions:?}"
    );
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn an_empty_launcher_yields_to_a_melee_weapon_but_a_caster_stays_equipped() {
    const SWORD: u32 = 0x8000_0920;
    const FOE: u32 = 0x8000_0921;
    for caster in [false, true] {
        let weapon = if caster {
            ScriptedObject {
                worn: true,
                ..wand()
            }
        } else {
            ScriptedObject {
                worn: true,
                locations: Some(loc::MISSILE_WEAPON),
                ..held(0x8000_0922, "Longbow", item_type::MISSILE_WEAPON)
            }
        };
        let (mut run, _) = tank(vec![
            weapon,
            blade(0x8000_0919, "Knife", 3),
            blade(SWORD, "Sword", 12),
            monster(FOE, "Drudge", 42.2, 33.8001),
        ]);
        run.type_line("/tank set EnableBuffing false");
        run.type_line("/tank set TargetSelectMethod 4");
        run.type_line("/tank start");
        run.advance(5.0);
        assert_eq!(
            run.sent().contains(&format!("wield {SWORD:#x} 0x100000")),
            !caster,
            "{:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        if !caster {
            assert_eq!(sent_count(&run, "wield 0x80000919 0x100000"), 0);
            assert!(
                run.sent().contains(&format!("melee_attack {FOE:#x}")),
                "{:?}",
                run.sent()
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_ledge_stops_a_melee_charge_but_leaves_a_clear_spell_target() {
    const ACROSS: u32 = 0x8000_2200;
    const NEAR: u32 = 0x8000_2201;
    for caster in [false, true] {
        let (mut run, _) = tank(vec![
            monster_at(ACROSS, "Across", 0.0, 4.0),
            monster_at(NEAR, "Reachable", 6.0, 0.0),
            wand(),
        ]);
        run.ledge(off(-4.0, 2.0), off(4.0, 2.0), 8.0);
        if caster {
            run.type_line("/tank set Weapon Wand");
        }
        hunt(&mut run, &["/tank set TargetSelectMethod 4"], 4.0);
        let sent = run.sent();
        assert!(
            !sent.contains(&format!("melee_attack {ACROSS:#x}")),
            "{sent:?}"
        );
        if caster {
            assert!(
                logged(&run, "Flame Bolt I at Across"),
                "{:?}",
                run.console(TANK)
            );
        } else {
            assert!(
                sent.contains(&format!("melee_attack {NEAR:#x}")),
                "{sent:?} {:?}",
                run.console(TANK)
            );
        }
    }
    // Whatever the targeting method; and only while AvoidDrops is on.
    for (method, avoid) in [(1, true), (1, false)] {
        let (mut run, _) = tank(vec![
            monster_at(ACROSS, "Across", 0.0, 4.0),
            monster_at(NEAR, "Reachable", 6.0, 0.0),
        ]);
        run.ledge(off(-4.0, 2.0), off(4.0, 2.0), 8.0);
        hunt(
            &mut run,
            &[
                &format!("/tank set TargetSelectMethod {method}"),
                &format!("/tank set AvoidDrops {avoid}"),
            ],
            4.0,
        );
        assert_eq!(
            run.sent().contains(&format!("melee_attack {ACROSS:#x}")),
            !avoid,
            "{method} {avoid}: {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_patrol_closes_a_loop_without_following_an_exit_or_a_one_way_drop() {
    // Four rooms around a loop, a dead end off the second room, a drop to a sixth room
    // from which there is no way back, and two ways out of this block.
    let mut package = read_package(&samples().join("tank"));
    package.files.insert(
        "main.lua".into(),
        br#"
local patrol = require("patrol")
local base = 0x01A40100
local neighbors = { { 2, 4, 6 }, { 1, 3, 5 }, { 2, 4 }, { 3, 1 }, { 2 }, {} }
local asked = {}
local function read(id)
    local i = id - base
    assert(neighbors[i], "read outside this dungeon")
    if not asked[i] then asked[i] = true return nil, "pending" end
    local portals = { { outside = true }, { to = 0x02A40100 } }
    for _, to in ipairs(neighbors[i]) do table.insert(portals, { to = base + to }) end
    return { id = id, portals = portals, bounds = { min = { z = 2 } },
        floor = { { { x = 1, y = 1 }, { x = 4, y = 1 }, { x = 1, y = 4 } } } }
end
task.spawn(function()
    local route = patrol.build({ cell = base + 1 }, read, function() return true end, function() end)
    local ids = {}
    for _, p in ipairs(route.points) do
        assert(p.position.x == 2 and p.position.y == 2 and p.position.z == 2)
        table.insert(ids, p.position.cell - base)
    end
    print(route.kind, table.concat(ids, ","))
    local here = { cell = base + 1 }
    local active = function() return true end
    local detour = patrol.avoid(route, here, base + 2, active)
    assert(detour.detours == 1)
    assert(patrol.avoid(detour, here, base + 4, active) == nil)
    local path = {}
    for _, p in ipairs(detour.points) do table.insert(path, p.position.cell - base) end
    print("detour", table.concat(path, ","))
    -- A room number is not its cell. Thin connectors without a standing point can
    -- carry a walk, but a one-way drop or an opening only the eye passes cannot.
    local layout = {rooms = {}, ways = {
        {a=1, b=2, door=123}, {a=2, b=3}, {a=1, b=4, one_way=true, drop=4},
        {a=3, b=5, blocked=true}, {a=3, outside=true}, {a=3, b=6},
    }}
    for i = 1, 6 do
        local cell = i == 6 and 0x02A40100 or base+i
        local room = {id=i, cells={cell}}
        if i ~= 2 then room.middle = {cell=cell, x=0, y=0, z=i} end
        table.insert(layout.rooms, room)
    end
    local measured = patrol.from_rooms(here, layout, active)
    assert(#measured.points == 2 and measured.points[2].position.z == 3)
    assert(measured.rooms[base+1].exits[1] == base+2)
    assert(measured.total == 2 and measured.visited == 0)
    -- At a fork, the unvisited arm takes priority after an obstruction.
    -- Keep the older arm in the circuit and count the junction once.
    local star = {rooms={}, ways={}}
    for i=1,4 do
        local id=base+i
        star.rooms[i]={id=i, cells={id}, middle={cell=id, x=i*2, y=4, z=0}}
        if i>1 then table.insert(star.ways, {a=1,b=i}) end
    end
    local walk = patrol.from_rooms(here, star, active)
    assert(walk.total == 4)
    for i=1,4 do patrol.reached(walk,i) end
    assert(walk.visited == 3)
    local fresh = patrol.avoid(walk,here,base+3,active)
    assert(fresh.total == 3 and fresh.visited == 2)
    assert(fresh.points[2].position.cell == base+4 and fresh.points[4].position.cell == base+2)
    patrol.reached(fresh,2)
    assert(fresh.visited == 3 and walk.visited == 3)
    -- Draw just the room links left after the detour and only on this floor.
    local anchor = fresh.points[1].position
    fresh.portals = {anchor, {cell=anchor.cell, x=2, y=4, z=0.4}, {cell=anchor.cell, x=3, y=4, z=6}}
    fresh.traps = {{cell=anchor.cell, x=4.45, y=4, z=0}, {cell=anchor.cell, x=5, y=4, z=3.2}}
    local edges, triggers, marks = patrol.nearby(fresh, anchor)
    assert(#marks == 1 and marks[1][1] == 45 and marks[1][3] == 0)
    assert(#edges == 2 and #edges[1] == 6 and edges[1][1] == 20)
    assert(edges[1][4] == 40 and edges[2][4] == 80)
    assert(#triggers == 1 and triggers[1][1] == 20)
    local high = {cell=anchor.cell, x=2, y=4, z=6}
    local upstairs, above, spots = patrol.nearby(fresh, high)
    assert(#spots == 1 and spots[1][1] == 50)
    assert(#upstairs == 0 and #above == 1 and above[1][1] == 30)
    assert(patrol.nearby(fresh, {cell=0x02120200, x=2, y=4, z=0}) == nil)
    fresh.modified = true
    assert(patrol.nearby(fresh, anchor) == nil)
    -- A long leg can walk straight over a return portal even with both ends
    -- on safe ground. A floor above it, or walking off it, is safe.
    local near = {dungeon=0x01a4, portals={{cell=base+2, x=10, y=0, z=0}}}
    local function at(x,z) return {cell=base+1, x=x, y=0, z=z} end
    assert(patrol.crosses_portal(near, at(0,0), at(20,0)))
    assert(not patrol.crosses_portal(near, at(20,5), at(0,5)))
    assert(not patrol.crosses_portal(near, at(11,0), at(20,0)))
    assert(patrol.hazard(near, at(0,0), at(60,0)) == "portal")
    assert(patrol.hazard(near, at(20,0), at(80,0)) == "unknown")
    near.traps, near.portals = near.portals, {}
    assert(patrol.hazard(near, at(0,0), at(20,0)) == "trap")
    assert(patrol.crosses_trap(near, at(20,0), at(0,0)))
    assert(not patrol.crosses_trap(near, at(0,5), at(20,5)))
    assert(not patrol.crosses_trap(near, at(11,0), at(20,0)))
    near.modified = true
    assert(not patrol.crosses_trap(near, at(0,0), at(20,0)))
    print("walkable", measured.points[2].position.cell - base)
end)
"#.to_vec(),
    );
    let mut run = PluginRun::on_a_work_clock(3.0);
    run.load(package);
    run.scripted_world("Tester", Vec::new());
    run.advance(1.0);
    let lines = run.console(TANK);
    assert!(
        lines.iter().any(|l| l == "circular\t1,2,5,2,3,4"),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l == "detour\t1,4,3,2,5,2,3,4"),
        "{lines:?}"
    );
    assert!(lines.iter().any(|l| l == "walkable\t3"), "{lines:?}");
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_failed_patrol_is_visible_outside_the_client_and_a_new_destination_clears_the_error() {
    use dereth_plugin_host::PluginFiles;
    let (mut run, mut files) = tank(Vec::new());
    let mut inside = dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).unwrap();
    inside.cell.0 = 0x01ef_03dd;
    run.place_player_at(inside);
    run.type_line("/tank monitor on");
    run.type_line("/tank patrol start");
    run.advance(3.0);
    let path = files
        .list(TANK)
        .into_iter()
        .find(|s| s.starts_with("monitor/"))
        .unwrap();
    let mut report = || -> serde_json::Value {
        serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap()
    };
    let row = report();
    let problem = row["destination_error"].as_str().expect("map failure");
    assert!(
        problem.contains("dungeon") || problem.contains("room"),
        "{problem}"
    );
    assert!(run.ui_dump().contains(problem));
    run.set(TANK, "main.hunt_at", "Holtburg".into());
    run.advance(2.0);
    assert!(report()["destination_error"].is_null());
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_safe_landing_beside_a_return_portal_keeps_the_patrol_off_the_room_center() {
    use dereth_testkit::scripted_travel::ScriptedPortal;
    let mut package = read_package(&samples().join("tank"));
    package.files.insert(
        "main.lua".into(),
        br#"
local patrol = require("patrol")
task.spawn(function()
    task.sleep(0)
    assert(#nav.known_portals({landblock=0x01EF}) == 1, "missing surface portal")
    local function at(i, x) return {cell=0x01EF03DD+i, x=x, y=-70, z=0} end
    local start = at(0, 67.5)
    local layout = {rooms={}, ways={{a=1,b=2}, {a=2,b=3}, {a=1,b=4}}}
    for i, x in ipairs({70, 60, 50, 80}) do
        local p = at(i-1, x)
        layout.rooms[i] = {id=i, cells={p.cell}, middle=p}
    end
    local r, why = patrol.from_rooms(start, layout, function() return true end)
    assert(r, why)
    local seen = {}
    for i, p in ipairs(r.points) do
        assert(not patrol.crosses_portal(r, p.position, r.points[i % #r.points+1].position))
        seen[p.position.x] = true
    end
    assert(seen[60] and seen[50] and not seen[80] and not seen[70], "patrol included the exit")
    print("walked away from the exit")
end)
"#
        .to_vec(),
    );
    let mut run = PluginRun::on_a_work_clock(3.0);
    run.load(package);
    run.scripted_portals(
        &[ScriptedPortal {
            name: "Surface".into(),
            class: 1089,
            at: dereth_plugin_host::places::from_value(
                &dereth_plugin_api::Value::map()
                    .with("cell", 0x01EF_03DD_u32)
                    .with("x", 71.8)
                    .with("y", -70.0)
                    .with("z", 0.3),
            )
            .unwrap(),
            to: dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).unwrap(),
            source: dereth_navigation::EdgeSource::Published,
            refuses: false,
        }],
        Vec::new(),
    );
    run.scripted_world("Tester", Vec::new());
    run.advance(1.0);
    assert!(
        logged(&run, "walked away from the exit"),
        "{:?}",
        run.console(TANK)
    );
}

fn two_deaths_to_guard(run: &mut PluginRun, p: dereth_primitives::Position, id: u32) {
    use dereth_protocol::combat::DefenderNotification;
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set StopMacroOnDeath false");
    run.type_line("/tank set RecoverCorpse false");
    run.type_line("/tank start");
    run.advance(0.8);
    run.spawn(vec![monster_at(id, "Guard", 1., 0.)]);
    let mut east = p;
    east.frame.origin.x += 1.;
    run.place_object_at(id, east);
    for _ in 0..2 {
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Guard".into(),
            damage_type: 4,
            damage: 99,
            damage_location: 1,
            percent: 0.99,
            ..Default::default()
        })]);
        run.advance(0.1);
        run.die();
        run.teleport_to(p);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.advance(8.);
    }
    assert!(
        logged(run, "leaving Guard alone"),
        "{:?}",
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again
#[test]
fn a_patrol_waits_in_the_clear_when_a_monster_that_killed_the_character_twice_is_ahead() {
    use dereth_testkit::plugins::{START_EW, START_NS};
    let north = |metres: f64| START_NS + metres / 240.;
    let id = 0x8000_5924;
    for case in ["ahead", "behind", "upstairs", "disabled", "gone"] {
        let (mut run, _) = tank(Vec::new());
        let p = dereth_plugin_host::places::from_coords(START_NS, START_EW, 0.).unwrap();
        two_deaths_to_guard(&mut run, p, id);
        run.type_line("/tank route new once");
        run.place_player(north(35.), START_EW);
        run.type_line("/tank route add");
        run.place_player(START_NS, START_EW);
        let dist = match case {
            "behind" => -14.,
            "gone" => -70.,
            _ => 22.,
        };
        run.move_object(id, north(dist), START_EW);
        if case == "disabled" {
            run.type_line("/tank set RetreatWhenHurt false");
        }
        if case == "upstairs" {
            let p = dereth_plugin_host::places::from_coords(north(dist), START_EW, 7.).unwrap();
            run.place_object_at(id, p);
        }
        run.type_line("/tank set EnableNav true");
        run.advance(15.);
        let meters = (run.player_place().unwrap().0 - START_NS) * 240.;
        if case == "ahead" {
            assert!(
                (1.0..14.0).contains(&meters),
                "{meters} {:#?}",
                run.console(TANK)
            );
            assert!(logged(&run, "keeping clear of Guard"));
            run.move_object(id, north(-50.), START_EW);
            run.advance(15.);
        }
        assert!(
            run.player_place().unwrap().0 >= north(32.),
            "{case} {meters} {:#?}",
            run.console(TANK)
        );
    }
}

// Two side rooms off the entrance. The eastern one is behind a wall or guarded.
fn forked_patrol(guard: bool) -> PluginRun {
    let mut package = read_package(&samples().join("tank"));
    package
        .files
        .get_mut("main.lua")
        .expect("entry")
        .extend_from_slice(
            br#"
commands.add("testrooms", "", function()
    local p = game.player.position
    local function read(id)
        local x = p.x + (id == p.cell + 1 and 12 or 0)
        local y = p.y + (id == p.cell + 2 and 12 or 0)
        return { id = id, bounds = { min = { z = p.z } },
            portals = id == p.cell and { { to = id + 1 }, { to = id + 2 } } or { { to = p.cell } },
            floor = { { { x = x-1, y = y-1 }, { x = x+2, y = y-1 }, { x = x-1, y = y+2 } } } }
    end
    task.spawn(function()
        E.use_route(patrol.build(p, read, function() return true end, function() end), "Patrol", true)
        start()
    end)
end)
"#,
        );
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(package);
    run.scripted_world("Tester", Vec::new());
    let mut p = dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).expect("start");
    p.cell.0 = (p.cell.0 & 0xFFFF_0000) | 0x0100;
    run.place_player_at(p);
    run.advance(0.5);
    if guard {
        let id = 0x8000_5925;
        two_deaths_to_guard(&mut run, p, id);
        let mut east = p;
        east.frame.origin.x += 12.;
        east.cell.0 += 1;
        run.place_object_at(id, east);
    } else {
        run.wall(off(5.0, -4.0), off(5.0, 4.0));
    }
    run.type_line("/tank set StuckTries 0");
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set NavStraightLegs true");
    run.type_line("/testrooms");
    run.advance(30.0);
    run
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_patrol_covers_the_other_branch_when_two_deaths_make_a_room_too_dangerous() {
    let run = forked_patrol(true);
    assert_eq!(
        logged_count(&run, "avoiding Guard near waypoint"),
        1,
        "{:#?}",
        run.console(TANK)
    );
    assert!(
        logged(&run, "circular, 2 waypoints"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(!logged(&run, "staying here"));
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_blocked_patrol_replans_around_the_wall_and_keeps_walking() {
    let mut run = forked_patrol(false);
    assert_eq!(
        logged_count(&run, "avoiding blocked passage"),
        1,
        "{:#?}",
        run.console(TANK)
    );
    assert!(
        logged(&run, "circular, 2 waypoints"),
        "{:#?}",
        run.console(TANK)
    );
    assert!(!logged(&run, "staying here"));
    run.type_line("/tank status");
    assert!(
        run.printed()
            .last()
            .is_some_and(|s| s.contains("Navigating") && s.contains("1 waypoints skipped")),
        "{:?}",
        run.printed()
    );
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_patrol_with_no_way_round_skips_the_waypoint_before_it_stays_put() {
    // Two side rooms off the entrance, both behind walls: no way round to either.
    let mut package = read_package(&samples().join("tank"));
    package
        .files
        .get_mut("main.lua")
        .expect("entry")
        .extend_from_slice(
            br#"
commands.add("testrooms", "", function()
    local p = game.player.position
    local function read(id)
        local x = p.x + (id == p.cell + 1 and 12 or 0)
        local y = p.y + (id == p.cell + 2 and 12 or 0)
        return { id = id, bounds = { min = { z = p.z } },
            portals = id == p.cell and { { to = id + 1 }, { to = id + 2 } } or { { to = p.cell } },
            floor = { { { x = x-1, y = y-1 }, { x = x+2, y = y-1 }, { x = x-1, y = y+2 } } } }
    end
    task.spawn(function()
        E.use_route(patrol.build(p, read, function() return true end, function() end), "Patrol", true)
        start()
    end)
end)
"#,
        );
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(package);
    run.scripted_world("Tester", Vec::new());
    let mut p = dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).expect("start");
    p.cell.0 = (p.cell.0 & 0xFFFF_0000) | 0x0100;
    run.place_player_at(p);
    run.wall(off(5.0, -4.0), off(5.0, 4.0));
    run.wall(off(-4.0, 5.0), off(4.0, 5.0));
    run.advance(0.5);
    run.type_line("/tank set StuckTries 0");
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set NavStraightLegs true");
    run.type_line("/testrooms");
    run.advance(60.0);
    let console = run.console(TANK);
    let skipped = console
        .iter()
        .position(|l| l.contains("patrol: no way round to waypoint"));
    let stayed = console.iter().position(|l| l.contains("staying here"));
    assert!(
        skipped.is_some() && (stayed.is_none() || skipped < stayed),
        "{console:#?}"
    );
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_patrol_walks_around_a_return_portal_when_rejoining_after_a_chase() {
    // A chase has left the character across a portal from the next point.
    // A wall makes the walking planner go around it. With no wall, the
    // room map has a safe path even though the planner cuts across the portal.
    for (wall, rooms) in [(false, false), (true, false), (false, true)] {
        let mut package = read_package(&samples().join("tank"));
        package
            .files
            .get_mut("main.lua")
            .unwrap()
            .extend_from_slice(
                br#"
commands.add("rejoin", "", function(args)
    local p = game.player.position
    local function at(x)
        return { cell = p.cell, x = p.x + x, y = p.y, z = p.z }
    end
    E.set_route_edited(true)
    local r = {kind = "circular", dungeon = patrol.block(p),
        points = {{kind = "point", position = at(14)}, {kind = "point", position = at(24)}}}
    if args == "rooms" then
        local side, target = at(7), r.points[1].position
        side.cell, side.y, target.cell = p.cell+1, p.y+12, p.cell+2
        r.rooms = {
            [p.cell] = {point = p, exits = {side.cell}},
            [side.cell] = {point = side, exits = {p.cell, target.cell}},
            [target.cell] = {point = target, exits = {side.cell}},
        }
    end
    E.set_route(r, "Test")
    start()
    r.portals = {at(7)}
end)
"#,
            );
        let mut run = PluginRun::new();
        run.host().set_world_policy(
            dereth_plugin_host::policy_doc::parse(
                "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
            )
            .unwrap(),
        );
        run.load(package);
        run.scripted_world("Tester", Vec::new());
        let mut p = dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).unwrap();
        p.cell.0 = (p.cell.0 & 0xFFFF_0000) | 0x0100;
        run.place_player_at(p);
        if wall {
            run.wall(off(7.0, -8.0), off(7.0, 8.0));
        }
        run.advance(0.5);
        run.type_line("/tank set EnableBuffing false");
        run.type_line(if rooms { "/rejoin rooms" } else { "/rejoin" });
        run.advance(20.0);
        let lines = run.console(TANK);
        let detour = wall || rooms;
        assert!(!logged(&run, "avoiding blocked passage"), "{lines:?}");
        assert_eq!(logged(&run, "staying here"), !detour, "{lines:?}");
        assert_eq!(!run.moves().is_empty(), detour, "{lines:?}");
        if detour {
            run.type_line("/tank status");
            assert!(
                run.printed()
                    .last()
                    .is_some_and(|s| !s.contains(" 0 waypoints,")),
                "{lines:?}"
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_patrol_whose_walk_a_creature_blocks_goes_on_to_the_next_waypoint() {
    // The way to the far waypoint is through a door in a wall, off the straight line, and the walk
    // there answers that a creature stands in it.
    let mut package = read_package(&samples().join("tank"));
    package
        .files
        .get_mut("main.lua")
        .expect("entry")
        .extend_from_slice(
            br#"
commands.add("patrol", "", function()
    local p = game.player.position
    local function at(x, y)
        return { cell = p.cell, x = p.x + x, y = p.y + y, z = p.z }
    end
    require("walk").along = function() return false, "blocked: Guard" end
    E.set_route_edited(true)
    E.set_route({kind = "circular", dungeon = patrol.block(p),
        points = {{kind = "point", position = at(60, 0)}, {kind = "point", position = at(4, 0)}}}, "Test")
    start()
end)
"#,
        );
    let door = ScriptedObject {
        id: 0x8000_0402,
        name: "Door".into(),
        obj_type: item_type::MISC,
        place: Some(off(20.0, 9.0)),
        door: Some(dereth_testkit::plugins::ScriptedDoor { locked: false }),
        ..ScriptedObject::default()
    };
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(package);
    run.scripted_world("Tester", vec![door]);
    let mut p = dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).expect("start");
    p.cell.0 = (p.cell.0 & 0xFFFF_0000) | 0x0100;
    run.place_player_at(p);
    run.wall(off(20.0, -60.0), off(20.0, 8.0));
    run.wall(off(20.0, 10.0), off(20.0, 60.0));
    run.advance(0.5);
    run.type_line("/tank set StuckTries 0");
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/patrol");
    run.advance(30.0);
    let lines = run.console(TANK);
    assert!(!logged(&run, "waypoint 1: blocked"), "{lines:#?}");
    assert!(
        logged(&run, "patrol: no way round to waypoint 1; skipping it"),
        "{lines:#?}"
    );
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_route_through_a_crowd_ignored_by_a_monster_rule_keeps_moving_within_budget() {
    let objects = (0..350)
        .map(|i| monster(0x8000_1000 + i, "Drudge", 42.2, 33.8 + 5.0 / 240.0))
        .collect();
    let mut run = tank_in(
        PluginRun::on_a_work_clock(3.0),
        &SharedFiles::default(),
        objects,
    );
    for command in [
        "/tank set EnableBuffing false",
        "/tank monster priority 3 name==Olthoi&&range<10",
        "/tank monster priority 2 name==Shreth&&range<10",
        "/tank monster priority -1 name==Drudge&&range<20",
        "/tank route new once",
        "/tank route add 42.20N 33.86E",
        "/tank start",
    ] {
        run.type_line(command);
    }
    run.advance(10.0);
    let lines = run.console(TANK);
    assert!(logged(&run, "route: finished"), "{lines:?}");
    assert!(
        !logged(&run, "time budget") && !logged(&run, "target Drudge"),
        "{lines:?}"
    );
    assert_eq!(run.status(TANK), "running");
}

fn blades() -> Vec<ScriptedObject> {
    let blade = |id, name, slot| ScriptedObject {
        locations: Some(slot),
        ..held(id, name, item_type::MELEE_WEAPON)
    };
    vec![
        blade(0x8000_0301, "Greatsword", loc::TWO_HANDED),
        blade(0x8000_0302, "Sword", loc::MELEE_WEAPON),
        blade(0x8000_0303, "Sword", loc::MELEE_WEAPON),
        monster_at(0x8000_0310, "Drudge", 0.0, 1.0),
    ]
}

fn blade(id: u32, name: &str, damage: i32) -> ScriptedObject {
    ScriptedObject {
        locations: Some(loc::MELEE_WEAPON),
        ints: vec![(44, damage), (48, 2), (49, 25)],
        ..held(id, name, item_type::MELEE_WEAPON)
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn automatic_style_follows_the_build_and_takes_its_weapon_back_up_between_fights() {
    const SWORD: u32 = 0x8000_0760;
    for (skill, sword) in [("Heavy Weapons", true), ("War Magic", false)] {
        let wand_in_hand = ScriptedObject {
            worn: true,
            ..wand()
        };
        let (mut run, _) = tank(vec![wand_in_hand, blade(SWORD, "Heavy Sword", 12)]);
        // A trained attack skill, and one trained for support only.
        run.set_skill(skill, 200);
        run.set_skill("Life Magic", 250);
        hunt(&mut run, &["/tank set CombatStyle auto"], 8.0);
        assert_eq!(
            run.sent().contains(&format!("wield {SWORD:#x} 0x100000")),
            sword,
            "{skill}: {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_named_offhand_is_reserved_when_selecting_a_primary_weapon() {
    let (mut run, _) = tank(vec![
        blade(0x8000_0750, "Parrying Sword", 15),
        blade(0x8000_0751, "Dagger", 10),
        monster_at(0x8000_0752, "Mite", 1.0, 0.0),
    ]);
    run.world_mut().era_features.dual_wield = true;
    hunt(
        &mut run,
        &[
            "/tank set CombatStyle dual",
            "/tank set Offhand Parrying Sword",
        ],
        4.0,
    );
    assert_eq!(
        sent_count(&run, "wield 0x80000751 0x100000"),
        1,
        "{:?}",
        run.sent()
    );
    assert_eq!(
        sent_count(&run, "wield 0x80000750 0x200000"),
        1,
        "{:?}",
        run.sent()
    );
    assert!(
        sent_count(&run, "melee_attack 0x80000752") > 0,
        "{:?}",
        run.sent()
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn pausing_while_putting_a_weapon_away_cancels_the_rest_of_the_swap() {
    let (mut run, _) = tank(vec![
        ScriptedObject {
            worn: true,
            ..blade(0x8000_0760, "Knife", 3)
        },
        blade(0x8000_0761, "Sword", 10),
    ]);
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank set CombatStyle 1h");
    run.type_line("/tank start");
    let put_away = "put_item_in_container 0x80000760 0x50000001 0";
    for _ in 0..180 {
        if sent_count(&run, put_away) > 0 {
            break;
        }
        run.advance(0.04);
    }
    assert_eq!(sent_count(&run, put_away), 1, "{:?}", run.sent());
    run.type_line("/tank pause");
    run.advance(2.0);
    assert_eq!(
        sent_count(&run, "wield 0x80000761 0x100000"),
        0,
        "{:?}",
        run.sent()
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_calm_hunter_checks_the_remaining_weapons_after_the_first_batch_of_appraisals() {
    let pack = (0..12)
        .map(|i| blade(0x8000_0770 + i, "Sword", if i == 11 { 30 } else { 3 }))
        .collect();
    let (mut run, _) = tank(pack);
    hunt(&mut run, &["/tank set CombatStyle 1h"], 6.0);
    assert_eq!(
        sent_count(&run, "wield 0x8000077b 0x100000"),
        1,
        "{:?}",
        run.sent()
    );
    assert_eq!(
        run.sent()
            .iter()
            .filter(|s| s.starts_with("appraise 0x8000077"))
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        12
    );
    assert!(!logged(&run, "budget"), "{:?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_weapon_style_prefers_a_better_blade_but_keeps_the_weapon_in_hand_on_a_tie_or_in_auto() {
    for (style, damage, named, upgrade) in [
        ("1h", 8, false, true),
        ("dual", 8, false, true),
        ("1h", 3, false, false),
        ("auto", 8, false, false),
        ("1h", 8, true, false),
    ] {
        let (mut run, _) = tank(vec![
            blade(0x8000_0730, "Short Sword", damage),
            ScriptedObject {
                worn: true,
                ..blade(0x8000_0731, "Knife", 3)
            },
            monster_at(0x8000_0732, "Mite", 1.0, 0.0),
        ]);
        run.world_mut().era_features.dual_wield = true;
        if named {
            run.type_line("/tank set Weapon Knife");
        }
        hunt(&mut run, &[&format!("/tank set CombatStyle {style}")], 5.0);
        let sent = run.sent();
        assert_eq!(
            sent_count(&run, "wield 0x80000730 0x100000"),
            usize::from(upgrade),
            "{style} {damage} {named} {sent:?} {:?}",
            run.console(TANK)
        );
        if style == "dual" {
            assert_eq!(sent_count(&run, "wield 0x80000731 0x200000"), 1, "{sent:?}");
        }
        assert!(sent_count(&run, "melee_attack 0x80000732") > 0, "{sent:?}");
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn one_handed_combat_takes_the_strongest_usable_shield_unless_the_player_chooses_otherwise() {
    for (style, choice, expected) in [
        ("1h", "", Some(0x8000_0720_u32)),
        ("1h", "/tank set AutoShield false", None),
        ("1h", "/tank set Offhand Buckler", Some(0x8000_00D2)),
        (
            "1h",
            "/tank monster offhand Buckler <DEFAULT>",
            Some(0x8000_00D2),
        ),
        ("auto", "", None),
    ] {
        let mut objects = armed();
        objects.extend([
            ScriptedObject {
                locations: Some(loc::SHIELD),
                ints: vec![(28, 200), (158, 7), (160, 275)],
                ..held(0x8000_071F, "Tower Shield", item_type::ARMOR)
            },
            ScriptedObject {
                locations: Some(loc::SHIELD),
                ints: vec![(28, 50)],
                ..held(0x8000_0720, "Kite Shield", item_type::ARMOR)
            },
            monster_at(0x8000_0721, "Drudge", 0.0, 1.0),
        ]);
        let (mut run, _) = tank(objects);
        if !choice.is_empty() {
            run.type_line(choice);
        }
        hunt(&mut run, &[&format!("/tank set CombatStyle {style}")], 6.0);
        let sent = run.sent();
        let shields: Vec<_> = sent
            .iter()
            .filter(|s| s.starts_with("wield ") && s.ends_with(" 0x200000"))
            .cloned()
            .collect();
        let wanted: Vec<_> = expected
            .into_iter()
            .map(|id| format!("wield {id:#x} 0x200000"))
            .collect();
        assert_eq!(
            shields,
            wanted,
            "{style} {choice} {sent:?} {:?}",
            run.console(TANK)
        );
        assert!(sent_count(&run, "melee_attack 0x80000721") > 0, "{sent:?}");
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_weapon_that_cannot_be_equipped_does_not_hide_another_choice_for_either_hand() {
    for (style, damage, named) in [("1h", 20, false), ("dual", 10, false), ("1h", 20, true)] {
        let (mut run, _) = tank(vec![
            ScriptedObject {
                locations: None,
                ..blade(0x8000_0740, "Cracked Sword", damage)
            },
            blade(0x8000_0741, "Short Sword", 15),
            blade(0x8000_0742, "Knife", 3),
            monster_at(0x8000_0743, "Mite", 1.0, 0.0),
        ]);
        run.world_mut().era_features.dual_wield = true;
        if named {
            run.type_line("/tank set Weapon Cracked Sword");
        }
        hunt(&mut run, &[&format!("/tank set CombatStyle {style}")], 5.0);
        let sent = run.sent();
        assert_eq!(
            sent_count(&run, "wield 0x80000741 0x100000"),
            usize::from(!named),
            "{style} {named} {sent:?} {:?}",
            run.console(TANK)
        );
        if style == "dual" {
            assert_eq!(sent_count(&run, "wield 0x80000742 0x200000"), 1, "{sent:?}");
        }
        assert_eq!(
            sent_count(&run, "melee_attack 0x80000743") > 0,
            !named,
            "{sent:?}"
        );
        if named {
            assert!(logged(&run, "paused: could not wield Cracked Sword"));
        }
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_hunter_compares_usable_weapons_by_skill_and_damage_and_honors_a_named_choice() {
    let sword = |id, name, damage, skill, need| ScriptedObject {
        locations: Some(loc::MELEE_WEAPON),
        ints: vec![
            (44, damage),
            (48, skill),
            (49, 25),
            (158, 2),
            (159, skill),
            (160, need),
        ],
        ..held(id, name, item_type::MELEE_WEAPON)
    };
    for (style, named, expected) in [
        ("auto", "", "0x80000704"),
        ("1h", "", "0x80000704"),
        ("dual", "", "0x80000704"),
        ("1h", "Knife", "0x80000703"),
    ] {
        let (mut run, _) = tank(vec![
            sword(0x8000_0700, "Sword", 90, 2, 400),
            sword(0x8000_0701, "Axe", 50, 1, 0),
            sword(0x8000_0702, "Sword", 6, 2, 50),
            sword(0x8000_0703, "Knife", 9, 2, 50),
            sword(0x8000_0704, "Sword", 16, 2, 50),
            monster_at(0x8000_0710, "Mite", 2.0, 0.0),
        ]);
        run.untrain_skill("Heavy Weapons");
        run.set_skill("Finesse Weapons", 130);
        run.world_mut().era_features.dual_wield = true;
        if !named.is_empty() {
            run.type_line(&format!("/tank set Weapon {named}"));
        }
        hunt(&mut run, &[&format!("/tank set CombatStyle {style}")], 5.0);
        let sent = run.sent();
        let hands: Vec<_> = sent.iter().filter(|x| x.starts_with("wield ")).collect();
        assert_eq!(
            hands.first().copied(),
            Some(&format!("wield {expected} 0x100000")),
            "{style} {sent:?}"
        );
        if style == "dual" {
            assert_eq!(sent_count(&run, "wield 0x80000703 0x200000"), 1, "{sent:?}");
        }
        assert!(
            sent_count(&run, "melee_attack 0x80000710") >= 1,
            "{style} {sent:?}"
        );
    }
}

fn the_tank_equips_and_fights_in_the_selected_combat_style() {
    for (style, slot, dual) in [
        ("1h", "0x100000", false),
        ("dual", "0x100000", true),
        ("2h", "0x2000000", false),
    ] {
        let (mut run, _) = tank(blades());
        run.world_mut().era_features.dual_wield = true;
        hunt(&mut run, &[&format!("/tank set CombatStyle {style}")], 4.0);
        let sent = run.sent();
        let wielded = |slot: &str| {
            sent.iter()
                .filter(|x| x.starts_with("wield ") && x.ends_with(slot))
                .count()
        };
        assert_eq!(
            wielded(slot),
            1,
            "{style}: {sent:?} {:?}",
            run.console(TANK)
        );
        assert_eq!(
            wielded("0x200000"),
            usize::from(dual),
            "{style}: {sent:?} {:?}",
            run.console(TANK)
        );
        assert!(
            sent.iter().any(|s| s == "melee_attack 0x80000310"),
            "{style}: {sent:?} {:?}",
            run.console(TANK)
        );
    }

    let names = ["bow", "crossbow", "atlatl"];
    for (pick, style) in names.into_iter().enumerate() {
        let mut pack = vec![monster_at(0x8000_0310, "Drudge", 0.0, 6.0)];
        for i in 0..3 {
            for (slot, name, base) in [
                (loc::MISSILE_WEAPON, "Bolt Thrower", 0x8000_0320),
                (loc::MISSILE_AMMO, "Quiver", 0x8000_0330),
            ] {
                pack.push(ScriptedObject {
                    locations: Some(slot),
                    ..held(base + i, name, item_type::MISSILE_WEAPON)
                });
            }
        }
        let (mut run, _) = tank(pack);
        // The motion layer normally publishes the launcher stance before a shot.
        run.world_mut().combat.current_style = [0x8000_003F, 0x8000_0041, 0x8000_013B][pick];
        for i in 0..3 {
            for base in [0x8000_0320, 0x8000_0330] {
                let item = &mut run.world_mut().weenie_mut(ObjectId(base + i)).unwrap().pwd;
                item.ammo_type = Some(1 << i);
                item.combat_use = Some(if base == 0x8000_0320 { 2 } else { 3 });
            }
        }
        hunt(&mut run, &[&format!("/tank set CombatStyle {style}")], 5.0);
        let sent = run.sent();
        let equips: Vec<_> = sent
            .iter()
            .filter(|s| s.starts_with("wield "))
            .cloned()
            .collect();
        assert_eq!(
            equips,
            [
                format!("wield 0x8000032{pick} 0x400000"),
                format!("wield 0x8000033{pick} 0x800000")
            ],
            "{style}: {sent:?} {:?}",
            run.console(TANK)
        );
        assert!(
            sent.iter().any(|s| s == "missile_attack 0x80000310"),
            "{style}: {sent:?} {:?}",
            run.console(TANK)
        );
    }

    let book = [
        (27, "Flame Bolt I", 1),
        (1237, "Drain Health Other I", 2),
        (7, "Harm Other I", 2),
        (5349, "Nether Bolt I", 5),
    ];
    for ((spell, _, _), style) in book.into_iter().zip(["war", "drain", "harm", "void"]) {
        let mut pack = blades();
        pack.push(wand());
        let mut run = tank_in(
            PluginRun::new().with_spells(&book, true),
            &SharedFiles::default(),
            pack,
        );
        hunt(&mut run, &[&format!("/tank set CombatStyle {style}")], 4.0);
        let sent = run.sent();
        let first = sent.iter().find(|s| s.starts_with("cast "));
        assert_eq!(
            first,
            Some(&format!("cast {spell}")),
            "{style}: {sent:?} {:?}",
            run.console(TANK)
        );
    }
    note_asserted("plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style");
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn changing_style_mid_fight_replaces_conflicting_slots_and_resumes_attacks() {
    let mut pack = blades();
    pack.extend([
        wand(),
        ScriptedObject {
            locations: Some(loc::MISSILE_WEAPON),
            ..held(0x8000_0320, "Bow", item_type::MISSILE_WEAPON)
        },
        ScriptedObject {
            locations: Some(loc::MISSILE_AMMO),
            ..held(0x8000_0330, "Arrow", item_type::MISSILE_WEAPON)
        },
    ]);
    let mut run = tank_in(
        PluginRun::new().with_spells(&[(27, "Flame Bolt I", 1)], true),
        &SharedFiles::default(),
        pack,
    );
    run.world_mut().era_features.dual_wield = true;
    run.world_mut()
        .weenie_mut(ObjectId(0x8000_0301))
        .unwrap()
        .pwd
        .combat_use = Some(5);
    for (id, usage) in [(0x8000_0320, 2), (0x8000_0330, 3)] {
        let item = &mut run.world_mut().weenie_mut(ObjectId(id)).unwrap().pwd;
        item.combat_use = Some(usage);
        item.ammo_type = Some(1);
    }
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank start");
    for (style, attack, slot) in [
        ("Dual wield", "melee_attack", loc::MELEE_WEAPON),
        ("One-handed", "melee_attack", loc::MELEE_WEAPON),
        ("Dual wield", "melee_attack", loc::MELEE_WEAPON),
        ("Two-handed", "melee_attack", loc::TWO_HANDED),
        ("Bow", "missile_attack", loc::MISSILE_WEAPON),
        ("War magic", "cast 27", loc::HELD),
        ("Dual wield", "melee_attack", loc::MELEE_WEAPON),
    ] {
        let from = run.sent().len();
        // The motion layer keeps the bow ready through the request to leave missile stance.
        if style == "Bow" {
            run.world_mut().combat.current_style = 0x8000_003F;
        }
        run.set(TANK, "main.quick:CombatStyle", style.into());
        run.advance(5.0);
        let sent = &run.sent()[from..];
        assert!(
            sent.iter().any(|s| s.starts_with(attack)),
            "{style}: {sent:?} {:?}",
            run.console(TANK)
        );
        let worn = &run
            .world_mut()
            .inventory(ObjectId(SCRIPTED_PLAYER))
            .unwrap()
            .placements;
        assert!(
            worn.iter().any(|p| p.loc == slot),
            "{style}: {sent:?} {worn:?}"
        );
        assert_eq!(
            worn.iter().any(|p| p.loc == loc::SHIELD),
            style == "Dual wield",
            "{style}: {sent:?}"
        );
        assert!(!logged(&run, "paused:"), "{style}: {:?}", run.console(TANK));
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn dual_wield_pauses_without_replacing_the_primary_weapon_on_an_early_world() {
    let (mut run, _) = tank(blades());
    run.world_mut().era_features.dual_wield = false;
    hunt(&mut run, &["/tank set CombatStyle dual"], 4.0);
    assert_eq!(
        run.sent()
            .iter()
            .filter(|x| x.starts_with("wield "))
            .count(),
        1,
        "{:?}",
        run.sent()
    );
    assert!(
        logged(
            &run,
            "paused: could not dual wield Sword (dual wield is unavailable in this era)"
        ),
        "{:?}",
        run.console(TANK)
    );
    let window = run.ui_dump();
    assert!(
        window.contains("Paused • could not dual wield Sword (dual wield is unavailable"),
        "{window}"
    );
    assert!(!window.contains("stack traceback"), "{window}");
    // The whole error is kept in the log, out of the chat window.
    let chat = run.printed();
    assert!(
        !chat
            .iter()
            .any(|s| s.contains("runtime error") || s.contains("stack traceback")),
        "{chat:#?}"
    );
    run.type_line("/tank log 300");
    run.advance(1.0);
    let log = run.printed();
    assert!(log.iter().any(|s| s.contains("runtime error")), "{log:#?}");
    assert!(
        log.iter().any(|s| s.contains("stack traceback")),
        "{log:#?}"
    );
    // The activity window has a row for it, of one line.
    run.click(TANK, "main.activity");
    run.advance(1.0);
    let window = run.ui_dump();
    assert!(window.contains("error: runtime error"), "{window}");
    assert!(!window.contains("stack traceback"), "{window}");
    assert!(!run.sent().iter().any(|x| x.starts_with("melee_attack")));
}

/// Behaviour: plugins.samples.the-tank-answers-vtanks-meta-and-profile-commands
#[test]
fn a_command_that_fails_tells_the_player_a_plain_reason() {
    for (command, answer) in [
        ("/tank route save ../x", "could not save ../x.nav: "),
        ("/tank vt mexec nosuchthing[1]", "mexec: error: "),
        ("/tank vt settings save ../x", "could not save ../x.usd: "),
    ] {
        let (mut run, _) = tank(Vec::new());
        run.type_line("/tank route new once");
        run.type_line("/tank route add");
        run.type_line(command);
        run.advance(3.0);
        let printed = run.printed();
        assert!(
            printed.iter().any(|s| s
                .to_lowercase()
                .split_once(answer)
                .is_some_and(|(_, why)| !why.is_empty())),
            "{command}: {printed:#?}"
        );
        assert!(
            !printed
                .iter()
                .any(|s| s.contains("runtime error") || s.contains("stack traceback")),
            "{command}: {printed:#?}"
        );
    }
}

/// Behaviour: plugins.samples.the-tanks-window-sets-every-setting-edits-the-monster-list-and-hunts
#[test]
fn a_target_with_no_name_leaves_the_window_and_the_status_line_working() {
    let mut package = read_package(&samples().join("tank"));
    package
        .files
        .get_mut("main.lua")
        .unwrap()
        .extend_from_slice(
            br#"
commands.add("nameless", "", function()
    E.set_target({ id = 0x80000999 })
    window.refresh(E)
    print("window refreshed")
end)
"#,
        );
    let mut run = PluginRun::new();
    run.load(package);
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    run.type_line("/nameless");
    run.type_line("/tank status");
    run.advance(1.0);
    let log = run.console(TANK);
    assert!(log.iter().any(|s| s == "window refreshed"), "{log:?}");
    assert!(!logged(&run, "concatenate"), "{log:?}");
    let printed = run.printed();
    assert!(
        printed.iter().any(|s| s.contains("[Tank] Stopped")),
        "{printed:#?}"
    );
}

/// Behaviour: plugins.samples.the-tank-travels-to-its-hunting-place-and-hunts-there
#[test]
fn a_saved_login_hunt_starts_at_its_destination_and_invalid_coordinates_leave_it_stopped() {
    for (destination, valid) in [("42.3N 33.8E", true), ("42..3N 33.8E", false)] {
        let (mut run, _) = tank(Vec::new());
        run.type_line("/tank set EnableBuffing false");
        run.set(TANK, "setup.s:HuntOnLogin", destination.into());
        run.set(TANK, "setup.quick:StartOnLogin", true.into());
        run.unload(TANK);
        run.load(read_package(&samples().join("tank")));
        run.advance(25.0);
        let console = run.console(TANK);
        assert_eq!(logged(&run, "hunting at 42.3N 33.8E"), valid, "{console:?}");
        if valid {
            let (ns, ew, _) = run.player_place().expect("outdoors");
            assert!(
                dereth_primitives::num::math::hypot(ns - 42.3, ew - 33.8) * 240.0 < 5.0,
                "at {ns}N {ew}E"
            );
        } else {
            assert!(logged(&run, "login hunt skipped"), "{console:?}");
            assert!(!logged(&run, " started:"), "{console:?}");
            assert!(run.moves().is_empty());
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_patrol_leaves_a_long_detour_to_a_hidden_monster_until_it_comes_into_view() {
    let id = 0x8000_0310;
    let (mut run, _) = tank(vec![monster_at(id, "Lich", 0.0, 18.0)]);
    run.wall(off(-17.0, 6.0), off(17.0, 6.0));
    hunt(
        &mut run,
        &["/tank route new once", "/tank route add 42.2N 33.96E"],
        3.0,
    );
    let (ns, ew, _) = run.player_place().unwrap();
    assert!(
        logged_count(&run, "target Lich") == 1
            && ew > off(3.0, 0.0).1
            && (ns - 42.2).abs() * 240.0 < 0.5,
        "{ns} {ew} {:?} {:?}",
        run.console(TANK),
        run.moves()
    );
    run.move_object(id, ns, ew + 6.0 / 240.0);
    run.advance(3.0);
    assert!(
        sent_count(&run, "melee_attack 0x80000310") > 0,
        "{:?} {:?}",
        run.sent(),
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_mage_casts_through_a_door_as_soon_as_opening_it_clears_the_shot() {
    let mut run = tank_in(
        PluginRun::new().with_spells(&[(27, "Flame Bolt I", 1)], true),
        &SharedFiles::default(),
        vec![
            wand(),
            monster_at(0x8000_0310, "Drudge", 0.0, 13.0),
            ScriptedObject {
                id: 0x8000_0320,
                name: "Door".into(),
                obj_type: item_type::MISC,
                place: Some(off(0.0, 1.5)),
                door: Some(dereth_testkit::plugins::ScriptedDoor { locked: false }),
                ..ScriptedObject::default()
            },
        ],
    );
    run.wall(off(-10.0, 1.5), off(-1.2, 1.5));
    run.wall(off(1.2, 1.5), off(10.0, 1.5));
    run.set_spell_range(27, 21.0);
    let start = run.player_place().unwrap();
    hunt(&mut run, &["/tank set CombatStyle war"], 8.0);
    let sent = run.sent();
    assert!(
        sent_count(&run, "use 0x80000320") == 1 && sent_count(&run, "cast 27") > 0,
        "{sent:?} {:?}",
        run.console(TANK)
    );
    let end = run.player_place().unwrap();
    assert!(
        (end.0 - start.0).abs() * 240.0 < 0.1,
        "{start:?} {end:?} {:?} {:?}",
        run.moves(),
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_caster_opening_a_crowded_room_gets_space_before_the_first_shot() {
    for case in [
        "pack",
        "alone",
        "blocked",
        "disabled",
        "short range",
        "hidden",
    ] {
        let mut objects = vec![
            wand(),
            monster_at(0x8000_0310, "Drudge", 0.0, 3.0),
            ScriptedObject {
                id: 0x8000_0320,
                name: "Door".into(),
                obj_type: item_type::MISC,
                place: Some(off(0.0, 1.5)),
                door: Some(dereth_testkit::plugins::ScriptedDoor { locked: false }),
                ..ScriptedObject::default()
            },
        ];
        if case != "alone" {
            objects.push(monster_at(0x8000_0311, "Drudge", 0.5, 5.0));
        }
        let mut run = tank_in(
            PluginRun::new().with_spells(&[(27, "Flame Bolt I", 1)], true),
            &SharedFiles::default(),
            objects,
        );
        run.wall(off(-10.0, 1.5), off(-1.2, 1.5));
        run.wall(off(1.2, 1.5), off(10.0, 1.5));
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.set_spell_range(27, if case == "short range" { 6.0 } else { 21.0 });
        hunt(
            &mut run,
            &["/tank set EnableCombat false", "/tank set CombatStyle war"],
            0.6,
        );
        for step in -5..=0 {
            let (ns, ew) = off(0.0, f64::from(step) * 2.0);
            run.place_player(ns, ew);
            run.advance(0.4);
        }
        match case {
            "disabled" => run.type_line("/tank set RetreatWhenHurt false"),
            "blocked" => run.wall(off(-5.0, -2.0), off(5.0, -2.0)),
            "hidden" => run.wall(off(-5.0, 4.0), off(5.0, 4.0)),
            _ => {}
        }
        run.type_line("/tank set EnableCombat true");
        for _ in 0..160 {
            run.advance(0.05);
            if sent_count(&run, "cast 27") > 0 {
                break;
            }
        }
        let (ns, _, _) = run.player_place().unwrap();
        let retreat = (off(0.0, 0.0).0 - ns) * 240.0;
        assert!(
            sent_count(&run, "use 0x80000320") == 1 && sent_count(&run, "cast 27") > 0,
            "{case} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(
            retreat > 4.0,
            case == "pack",
            "{case} {retreat} {:?} {:?}",
            run.moves(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_fighter_aims_at_the_less_armored_region_unless_given_an_attack_height() {
    use dereth_client_model::Request;
    let exposed_head = [2, 10, 80, 3, 110, 90, 110, 60, 70];
    let weak_feet = [22, 25, 16, 20, 19, 17, 22, -10, -5];
    for (bow, levels, setting, want) in [
        (false, Some(exposed_head), None, 1),
        (true, Some(weak_feet), None, 3),
        (false, Some([35; 9]), None, 2),
        (false, None, None, 2),
        (false, Some([60, 80, 90, 70, 0, 0, 0, 0, 0]), None, 1),
        (false, Some(weak_feet), Some(1), 1),
        (true, Some(exposed_head), Some(2), 2),
        (false, Some(weak_feet), Some(0), 3),
    ] {
        let mut target = monster_at(0x8000_0310, "Drudge", 0.0, if bow { 6.0 } else { 1.0 });
        target.armor_levels = levels;
        let mut items = vec![target];
        if bow {
            items.push(ScriptedObject {
                locations: Some(loc::MISSILE_WEAPON),
                ..held(0x8000_0320, "Bow", item_type::MISSILE_WEAPON)
            });
            items.push(ScriptedObject {
                locations: Some(loc::MISSILE_AMMO),
                ..held(0x8000_0330, "Arrow", item_type::MISSILE_WEAPON)
            });
        }
        let (mut run, _) = tank(items);
        if bow {
            run.world_mut().combat.current_style = 0x8000_003F;
            for (id, use_code) in [(0x8000_0320, 2), (0x8000_0330, 3)] {
                let item = &mut run.world_mut().weenie_mut(ObjectId(id)).unwrap().pwd;
                item.ammo_type = Some(1);
                item.combat_use = Some(use_code);
            }
            run.type_line("/tank set CombatStyle bow");
        }
        if let Some(height) = setting {
            run.type_line(&format!("/tank set DefaultMeleeAttackHeight {height}"));
        }
        hunt(&mut run, &[], 7.0);
        let height = run.requests().iter().rev().find_map(|r| match r {
            Request::TargetedMeleeAttack(m) if !bow => Some(m.attack_height),
            Request::TargetedMissileAttack(m) if bow => Some(m.attack_height),
            _ => None,
        });
        assert_eq!(
            height,
            Some(want),
            "{bow} {levels:?} {setting:?} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert!(
            sent_count(&run, "appraise 0x80000310") <= 1,
            "{:?}",
            run.sent()
        );
    }
}

fn archer(mut objects: Vec<ScriptedObject>, speed: f64) -> PluginRun {
    objects.extend([
        ScriptedObject {
            locations: Some(loc::MISSILE_WEAPON),
            floats: vec![(26, speed)],
            ..held(0x8000_0320, "Bow", item_type::MISSILE_WEAPON)
        },
        ScriptedObject {
            locations: Some(loc::MISSILE_AMMO),
            ..held(0x8000_0330, "Arrow", item_type::MISSILE_WEAPON)
        },
    ]);
    let (mut run, _) = tank(objects);
    run.world_mut().combat.current_style = 0x8000_003F;
    for (id, use_code) in [(0x8000_0320, 2), (0x8000_0330, 3)] {
        let item = &mut run.world_mut().weenie_mut(ObjectId(id)).unwrap().pwd;
        item.ammo_type = Some(1);
        item.combat_use = Some(use_code);
    }
    run.type_line("/tank set CombatStyle bow");
    run
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_missile_user_takes_more_care_after_the_target_evades_an_automatic_shot() {
    use dereth_client_model::Request;
    use dereth_protocol::combat::EvasionAttackerNotification;
    let accuracy = |r: &PluginRun| {
        r.requests()
            .iter()
            .rev()
            .find_map(|req| match req {
                Request::TargetedMissileAttack(m) => Some(m.power_level),
                _ => None,
            })
            .unwrap()
    };
    for (line, who, adapt) in [
        ("/tank set AutoAttackPower true", "Drudge", true),
        ("/tank set AutoAttackPower false", "Drudge", false),
        ("/tank set TargetSelectMethod 1", "Drudge", false),
        ("/tank set AutoAttackPower true", "Wasp", false),
    ] {
        let mut run = archer(vec![monster_at(0x8000_0310, "Drudge", 0.0, 7.0)], 24.0);
        hunt(&mut run, &[line], 3.0);
        let start = accuracy(&run);
        run.server_says(&[ui_event(&EvasionAttackerNotification {
            defender_name: who.into(),
        })]);
        run.advance(5.0);
        assert_eq!(
            accuracy(&run) > start,
            adapt,
            "{line} {who} {:?}",
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn an_archer_gets_another_shot_and_keeps_moving_if_the_group_catches_up() {
    for case in ["pursuit", "alone", "disabled", "behind wall"] {
        let mut objects = vec![monster_at(0x8000_0310, "Drudge", 25.5, 0.0)];
        if case != "alone" {
            objects.push(monster_at(0x8000_0311, "Lurker", 26.0, 1.0));
        }
        let mut run = archer(objects, 24.0);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        hunt(&mut run, &["/tank set EnableCombat false"], 0.6);
        for step in 1..=12 {
            let (ns, ew) = off(f64::from(step) * 2.0, 0.0);
            run.place_player(ns, ew);
            run.advance(0.4);
        }
        match case {
            "disabled" => run.type_line("/tank set RetreatWhenHurt false"),
            "behind wall" => run.wall(off(25.0, 0.6), off(29.0, 0.6)),
            _ => {}
        }
        run.type_line("/tank set EnableCombat true");
        run.advance(6.0);
        let attacks = sent_count(&run, "missile_attack 0x80000310");
        assert!(
            attacks > 0,
            "{case} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(
            logged_count(&run, "falling back"),
            usize::from(case == "pursuit"),
            "{case} {:?} {:?}",
            run.moves(),
            run.console(TANK)
        );
        if case != "pursuit" {
            continue;
        }
        let (ns, ew, _) = run.player_place().unwrap();
        assert!(ew < off(20.0, 0.0).1);
        run.move_object(0x8000_0310, ns, ew + 1.5 / 240.0);
        run.move_object(0x8000_0311, ns, ew + 2.0 / 240.0);
        run.advance(6.0);
        assert_eq!(
            logged_count(&run, "falling back"),
            2,
            "{:?}",
            run.console(TANK)
        );
        assert!(sent_count(&run, "missile_attack 0x80000310") > attacks);
        assert!(run.player_place().unwrap().1 < ew - 4.0 / 240.0);
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_bow_fires_from_the_patrol_unless_a_wall_or_its_launch_speed_requires_an_approach() {
    for (speed, wall, use_reach, must_move) in [
        (24.0, false, true, false),
        (11.0, false, true, true),
        (24.0, true, true, true),
        (24.0, false, false, true),
    ] {
        let mut run = archer(vec![monster_at(0x8000_0310, "Drudge", 0.0, 16.0)], speed);
        if wall {
            run.wall(off(-4.0, 6.0), off(4.0, 6.0));
        }
        let start = run.player_place().expect("outdoors");
        if !use_reach {
            run.type_line("/tank set UseRangedReach false");
        }
        hunt(&mut run, &[], 14.0);
        let end = run.player_place().expect("outdoors");
        assert!(
            sent_count(&run, "missile_attack 0x80000310") > 0,
            "{speed} {wall} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(
            (end.0 - start.0).abs() * 240.0 > 0.1,
            must_move,
            "{speed} {wall} {end:?} {:?}",
            run.moves()
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_mage_uses_a_cheaper_spell_before_spending_a_potion_and_upgrades_after_recovery() {
    for (style, low, high, family, school) in [
        ("war", 27, 83, "Flame Bolt", 1),
        ("void", 5349, 5352, "Nether Bolt", 5),
        ("harm", 7, 1174, "Harm Other", 2),
        ("drain", 1237, 1240, "Drain Health Other", 2),
    ] {
        let mut run = tank_in(
            PluginRun::new().with_spells(
                &[
                    (low, &format!("{family} I"), school),
                    (high, &format!("{family} IV"), school),
                ],
                true,
            ),
            &SharedFiles::default(),
            vec![
                wand(),
                monster_at(0x8000_0352, "Mite", 1.0, 0.0),
                mana_potion(),
            ],
        );
        run.set_spell_mana(high, 30);
        run.set_vitals((100, 100), (100, 100), (28, 100));
        run.casts_land(true);
        hunt(&mut run, &[&format!("/tank set CombatStyle {style}")], 3.0);
        assert!(
            sent_count(&run, &format!("cast {low}")) > 0,
            "{style} {:?}",
            run.sent()
        );
        assert_eq!(
            sent_count(&run, &format!("cast {high}")),
            0,
            "{style} {:?}",
            run.sent()
        );
        assert_eq!(
            sent_count(&run, "use 0x80000351"),
            0,
            "{style} {:?}",
            run.sent()
        );
        run.set_vitals((100, 100), (100, 100), (50, 100));
        run.advance(3.0);
        assert!(
            sent_count(&run, &format!("cast {high}")) > 0,
            "{style} {:?}",
            run.sent()
        );
    }
}

fn mana_potion() -> ScriptedObject {
    ScriptedObject {
        ints: vec![(89, 6), (90, 25)],
        ..held(0x8000_0351, "Mana Potion", item_type::MISC)
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn an_expensive_spell_can_trigger_recovery_above_the_configured_mana_threshold() {
    let mut run = tank_in(
        PluginRun::new().with_spells(&[(5352, "Nether Bolt IV", 5)], true),
        &SharedFiles::default(),
        vec![
            wand(),
            monster_at(0x8000_0352, "Mite", 1.0, 0.0),
            mana_potion(),
        ],
    );
    run.set_spell_mana(5352, 30);
    run.set_vitals((100, 100), (100, 100), (28, 100));
    run.casts_land(true);
    hunt(&mut run, &["/tank set CombatStyle void"], 0.5);
    for _ in 0..100 {
        if sent_count(&run, "use 0x80000351") > 0 {
            break;
        }
        run.advance(0.04);
    }
    assert_eq!(sent_count(&run, "use 0x80000351"), 1, "{:?}", run.sent());
    assert_eq!(sent_count(&run, "cast 5352"), 0);
    run.set_vitals((100, 100), (100, 100), (53, 100));
    run.advance(3.0);
    assert!(sent_count(&run, "cast 5352") > 0, "{:?}", run.sent());
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_life_mage_under_fire_uses_health_drains_or_harm_before_routine_transfers() {
    use dereth_protocol::combat::DefenderNotification;
    let spells = [
        (1237, "Drain Health Other I", 2),
        (1260, "Drain Mana Other I", 2),
        (1249, "Drain Stamina Other I", 2),
        (7, "Harm Other I", 2),
    ];
    for (stamina, mana, hp, expected) in [
        (100, 42, 100, 1237),
        (44, 100, 100, 1237),
        (100, 15, 100, 1260),
        (44, 100, 20, 7),
    ] {
        let mut run = tank_in(
            PluginRun::new().with_spells(&spells, true),
            &SharedFiles::default(),
            vec![
                wand(),
                ScriptedObject {
                    health: Some((hp, 100)),
                    ..monster_at(0x8000_0350, "Drudge", 0.0, 2.0)
                },
            ],
        );
        run.casts_land(true);
        run.set_vitals((87, 100), (stamina, 100), (mana, 100));
        run.type_line("/tank set EnableBuffing false");
        run.type_line("/tank set CombatStyle drain");
        run.type_line("/tank start");
        run.server_says(&[ui_event(&DefenderNotification {
            attacker_name: "Drudge".into(),
            damage_type: 4,
            damage: 12,
            damage_location: 1,
            percent: 0.12,
            ..Default::default()
        })]);
        run.advance(5.0);
        let sent = run.sent();
        let first = sent
            .iter()
            .find(|s| spells.iter().any(|(id, _, _)| **s == format!("cast {id}")));
        assert_eq!(
            first,
            Some(&format!("cast {expected}")),
            "{stamina} {mana} {hp} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn life_magic_leaves_a_dry_mana_or_stamina_drain_for_damage_and_finishes_wounded_targets() {
    let spells = [
        (1237, "Drain Health Other I", 2),
        (1260, "Drain Mana Other I", 2),
        (1249, "Drain Stamina Other I", 2),
        (7, "Harm Other I", 2),
    ];
    for (health, stamina, mana, target, first) in [
        (100, 100, 40, 100, 1260),
        (100, 40, 100, 100, 1249),
        (100, 100, 40, 15, 7),
        (35, 100, 40, 100, 1237),
    ] {
        let mut run = tank_in(
            PluginRun::new().with_spells(&spells, true),
            &SharedFiles::default(),
            vec![
                wand(),
                ScriptedObject {
                    health: Some((target, 100)),
                    ..monster_at(0x8000_0350, "Drudge", 0.0, 2.0)
                },
            ],
        );
        run.casts_land(true);
        run.set_vitals((health, 100), (stamina, 100), (mana, 100));
        hunt(&mut run, &["/tank set CombatStyle drain"], 15.0);
        let sent = run.sent();
        let first_attack = sent
            .iter()
            .find(|s| spells.iter().any(|(id, _, _)| **s == format!("cast {id}")));
        assert_eq!(
            first_attack,
            Some(&format!("cast {first}")),
            "{health} {stamina} {mana} {target} {sent:?} {:?}",
            run.console(TANK)
        );
        assert!(
            sent_count(&run, "cast 1260") + sent_count(&run, "cast 1249") <= 2,
            "{sent:?}"
        );
        assert!(sent_count(&run, "cast 7") > 0, "{sent:?}");
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn life_drains_finish_with_harm_when_the_caster_is_full_or_the_target_is_wounded() {
    for (own, target, first) in [(100, 100, 1237), (70, 15, 7), (70, 100, 1237)] {
        let mut run = tank_in(
            PluginRun::new().with_spells(
                &[(1237, "Drain Health Other I", 2), (7, "Harm Other I", 2)],
                true,
            ),
            &SharedFiles::default(),
            vec![
                wand(),
                ScriptedObject {
                    health: Some((target, 100)),
                    ..monster_at(0x8000_0310, "Drudge", 0.0, 3.0)
                },
            ],
        );
        run.casts_land(true);
        run.set_vitals((own, 100), (100, 100), (100, 100));
        hunt(&mut run, &["/tank set CombatStyle drain"], 12.0);
        let sent = run.sent();
        let casts: Vec<_> = sent.iter().filter(|s| s.starts_with("cast ")).collect();
        assert_eq!(
            casts.first().copied(),
            Some(&format!("cast {first}")),
            "{own}/{target} {sent:?}"
        );
        assert!(sent_count(&run, "cast 7") >= 1, "{own}/{target} {sent:?}");
        assert!(
            sent_count(&run, "cast 1237") <= 3,
            "{own}/{target} {sent:?}"
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn missing_spell_components_change_the_spell_and_never_blacklist_a_monster() {
    let mut run = tank_in(
        PluginRun::new()
            .with_spells(&[(29, "Frost Bolt IV", 1)], true)
            .with_cast_failures([0x0400, 0x0400]),
        &SharedFiles::default(),
        vec![wand(), monster_at(0x8000_0310, "Drudge", 0.0, 3.0)],
    );
    run.casts_land(true);
    hunt(&mut run, &["/tank set CombatStyle war"], 12.0);
    let lines = run.console(TANK);
    assert_eq!(sent_count(&run, "cast 29"), 1, "{lines:?}");
    assert_eq!(sent_count(&run, "cast 27"), 1, "{lines:?}");
    assert!(logged(&run, "using Flame Bolt I"), "{lines:?}");
    assert!(
        logged(&run, "paused: missing components for Flame Bolt I"),
        "{lines:?}"
    );
    assert!(!logged(&run, "spells keep failing"));
    run.type_line("/tank start");
    run.advance(3.0);
    assert!(sent_count(&run, "cast 29") > 1, "{:?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
/// A Drudge hits the caster from a step away, and the row asks for frost, which it knows no spell of.
#[test]
fn a_monster_with_no_attack_spell_for_it_is_left_alone_and_said_once_until_something_changes() {
    let mut run = tank_in(
        PluginRun::new(),
        &SharedFiles::default(),
        vec![
            wand(),
            monster_at(0x8000_0310, "Drudge", 0.0, 1.0),
            monster_at(0x8000_0311, "Rat", 0.0, 4.0),
        ],
    );
    run.casts_land(true);
    hunt(
        &mut run,
        &[
            "/tank set CombatStyle war",
            "/tank monster damage cold Drudge",
            "/tank monster damage fire Rat",
        ],
        20.0,
    );
    let unknown = "no attack spell known for cold";
    let lines = run.console(TANK);
    assert_eq!(logged_count(&run, unknown), 1, "{lines:?} {:?}", run.sent());
    assert_eq!(logged_count(&run, "target Drudge"), 1, "{lines:?}");
    let sent = run.sent();
    assert!(sent_count(&run, "cast 27") >= 1, "the Rat: {sent:?}");
    run.remove(0x8000_0311);
    run.advance(5.0);
    let before = sent_count(&run, "cast 27");
    assert_eq!(logged_count(&run, "target Drudge"), 1);
    // What the row asks for is one the caster knows: the Drudge is fought.
    run.type_line("/tank monster damage fire Drudge");
    run.advance(5.0);
    assert_eq!(logged_count(&run, "target Drudge"), 2);
    assert!(sent_count(&run, "cast 27") > before, "{:?}", run.sent());
    // One it does not know, of another kind: said for that one.
    run.type_line("/tank monster damage acid Drudge");
    run.advance(5.0);
    assert_eq!(logged_count(&run, "no attack spell known for acid"), 1);
    assert_eq!(logged_count(&run, unknown), 1);
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
/// What goes wrong again and again in a fight: a weapon the row names and the pack lacks, combat
/// mode refused, and a debuff's components missing.
#[test]
fn what_every_step_of_a_fight_can_say_again_is_said_once() {
    let drudge = || monster_at(0x8000_0310, "Drudge", 0.0, 1.0);
    let said =
        |run: PluginRun, objects: Vec<ScriptedObject>, lines: &[&str], secs: f64, line: &str| {
            let mut run = tank_in(run, &SharedFiles::default(), objects);
            run.casts_land(true);
            hunt(&mut run, lines, secs);
            assert_eq!(
                logged_count(&run, line),
                1,
                "{line}: {:?}",
                run.console(TANK)
            );
            run
        };
    let run = said(
        PluginRun::new(),
        vec![blade(0x8000_0152, "Sword", 12), drudge()],
        &["/tank monster weapon Mace Drudge"],
        20.0,
        "no Mace to fight Drudge with",
    );
    assert!(sent_count(&run, "melee_attack 0x80000310") > 1);
    let bomb = ScriptedObject {
        locations: Some(loc::MISSILE_WEAPON),
        stack: Some(10),
        ..held(0x8000_00F0, "Fire Bomb", item_type::MISSILE_WEAPON)
    };
    said(
        PluginRun::new(),
        vec![bomb, drudge()],
        &[
            "/tank set EnableNav false",
            "/tank set Consumables Fire Bomb",
            "/tank set MinimumRingTargets 1",
            "/tank monster ring on Drudge",
            "/tank monster damage fire Drudge",
        ],
        20.0,
        "could not enter combat mode",
    );
    // A spell without components is tried again after a minute.
    let run = said(
        PluginRun::new()
            .with_spells(&[(25, "Imperil Other I", 4)], true)
            .with_cast_failures([0x0400; 8]),
        vec![wand(), drudge()],
        &[
            "/tank set CombatStyle war",
            "/tank monster imperil on Drudge",
            "/tank monster attack off Drudge",
        ],
        150.0,
        "missing components for Imperil Other I",
    );
    assert!(sent_count(&run, "cast 25") > 1, "{:?}", run.sent());
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_busy_caster_and_a_fizzle_do_not_cost_the_target_its_remaining_attempts() {
    let mut run = tank_in(
        PluginRun::new().with_cast_failures([0x001D, 0x0402, 0x001D, 0x0402]),
        &SharedFiles::default(),
        vec![wand(), monster_at(0x8000_0310, "Drudge", 0.0, 3.0)],
    );
    run.casts_land(true);
    hunt(&mut run, &["/tank set CombatStyle war"], 12.0);
    assert!(sent_count(&run, "cast 27") > 4, "{:?}", run.console(TANK));
    assert!(!logged(&run, "spells keep failing"));
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_war_mage_chooses_an_affordable_element_before_recharging() {
    let mut run = tank_in(
        PluginRun::new().with_spells(&[(27, "Flame Bolt I", 1), (29, "Frost Bolt IV", 1)], true),
        &SharedFiles::default(),
        vec![
            wand(),
            mana_potion(),
            monster_at(0x8000_0352, "Mite", 1.0, 0.0),
        ],
    );
    run.set_spell_mana(29, 30);
    run.casts_land(true);
    run.set_vitals((100, 100), (100, 100), (28, 100));
    hunt(&mut run, &["/tank set CombatStyle war"], 4.0);
    assert!(sent_count(&run, "cast 27") > 0, "{:?}", run.sent());
    assert_eq!(sent_count(&run, "cast 29"), 0);
    assert_eq!(sent_count(&run, "use 0x80000351"), 0);
    run.set_vitals((100, 100), (100, 100), (60, 100));
    run.advance(3.0);
    assert!(sent_count(&run, "cast 29") > 0, "{:?}", run.sent());
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_war_mage_chooses_the_stronger_reliable_element_and_respects_its_casting_range() {
    for (range, must_move) in [(23.0, false), (11.0, true)] {
        let mut run = tank_in(
            PluginRun::new()
                .with_spells(&[(27, "Flame Bolt I", 1), (29, "Frost Bolt IV", 1)], true),
            &SharedFiles::default(),
            vec![wand(), monster_at(0x8000_0310, "Drudge", 0.0, 16.0)],
        );
        run.set_spell_range(29, range);
        run.casts_land(true);
        let start = run.player_place().expect("outdoors");
        hunt(&mut run, &["/tank set CombatStyle war"], 12.0);
        let end = run.player_place().expect("outdoors");
        assert!(
            sent_count(&run, "cast 29") > 0,
            "{:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(sent_count(&run, "cast 27"), 0);
        assert_eq!(
            (end.0 - start.0).abs() * 240.0 > 0.1,
            must_move,
            "{range} {end:?} {:?}",
            run.moves()
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_single_attacker_one_bolt_from_death_gets_a_counterattack_after_an_emergency_potion() {
    use dereth_protocol::{combat::DefenderNotification, comms::CommunicationTextboxString};
    for (case, left, hit, damage, after, counter) in [
        ("finish", 183, 217, 122, 188, true),
        ("low", 183, 217, 122, 135, false),
        ("lethal", 183, 217, 177, 188, false),
        ("healthy", 254, 146, 122, 188, false),
        ("weak hit", 183, 107, 122, 188, false),
        ("critical", 183, 217, 122, 188, false),
        ("manual", 183, 217, 122, 188, false),
        ("other", 183, 217, 122, 188, false),
    ] {
        let mut guard = monster_at(0x8000_5331, "Tusker Guard", 2.4, 0.0);
        guard.health = Some((left, 400));
        let mut pack = recovery_potions();
        pack.extend([guard, wand()]);
        let (mut run, _) = tank(pack);
        run.server_says(&[ui_event(&dereth_protocol::qualities::MagicRemoveSpell {
            layered_spell_id: 15,
        })]);
        run.set_vitals((357, 357), (318, 318), (301, 301));
        hunt(&mut run, &["/tank set Weapon Wand"], 1.8);
        assert!(sent_count(&run, "cast 27") > 0, "{:?}", run.sent());
        if case == "manual" {
            run.type_line("/tank set TargetSelectMethod 1");
            run.type_line("/tank set Recharge-Norm-HitP 60");
        }
        let prefix = if case == "critical" {
            "Critical hit! "
        } else {
            ""
        };
        let attacker = if case == "other" {
            "Golem"
        } else {
            "Tusker Guard"
        };
        run.server_says(&[
            ui_event(&CommunicationTextboxString {
                text: format!(
                    "{prefix}You scorch Tusker Guard for {hit} points with Flame Bolt I."
                ),
                text_type: 7,
            }),
            ui_event(&DefenderNotification {
                attacker_name: attacker.into(),
                damage_type: 4,
                damage,
                damage_location: 1,
                percent: f64::from(damage) / 357.0,
                ..DefenderNotification::default()
            }),
        ]);
        run.set_vitals((after - 25, 357), (318, 318), (301, 301));
        for _ in 0..40 {
            if sent_count(&run, "use 0x80005301") > 0 {
                break;
            }
            run.advance(0.05);
        }
        assert_eq!(
            sent_count(&run, "use 0x80005301"),
            1,
            "{case}: {:?}",
            run.sent()
        );
        let start = run.sent().len();
        run.set_vitals((after, 357), (318, 318), (301, 301));
        run.advance(2.0);
        let action = run.sent()[start..]
            .iter()
            .find(|s| s.starts_with("use ") || s.starts_with("cast "))
            .cloned();
        assert_eq!(
            action.as_deref(),
            Some(if counter { "cast 27" } else { "use 0x80005301" }),
            "{case}: {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_trained_archer_on_auto_fights_with_a_spare_until_the_right_ammunition_arrives() {
    const FOE: u32 = 0x8000_0A25;
    const BOW: u32 = 0x8000_0A26;
    const SWORD: u32 = 0x8000_0A27;
    let projectile = |id, name: &str| ScriptedObject {
        locations: Some(loc::MISSILE_AMMO),
        ..held(id, name, item_type::MISSILE_WEAPON)
    };
    for (setting, fallback) in [
        ("/tank set CombatStyle auto", true),
        ("/tank set CombatStyle bow", false),
        ("/tank set Weapon Longbow", false),
    ] {
        let (mut run, _) = tank(vec![
            ScriptedObject {
                worn: true,
                locations: Some(loc::MISSILE_WEAPON),
                ..held(BOW, "Longbow", item_type::MISSILE_WEAPON)
            },
            blade(SWORD, "Sword", 12),
            monster_at(FOE, "Mite", 0., 1.),
        ]);
        run.set_skill("Missile Weapons", 200);
        hunt(&mut run, &[setting], 7.);
        let melee = format!("melee_attack {FOE:#x}");
        assert_eq!(
            run.sent().contains(&melee),
            fallback,
            "{setting} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        if !fallback {
            assert!(
                logged(&run, "paused: out of ammunition"),
                "{:?}",
                run.console(TANK)
            );
            continue;
        }
        run.spawn(vec![projectile(0x8000_0A28, "Quarrel")]);
        run.advance(12.);
        let wield = format!("wield {BOW:#x} 0x400000");
        assert_eq!(
            sent_count(&run, &wield),
            0,
            "{:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        run.world_mut().combat.current_style = 0x8000_003F;
        run.spawn(vec![projectile(0x8000_0A29, "Arrow")]);
        for (id, usage) in [(BOW, 2), (0x8000_0A29, 3)] {
            let item = &mut run.world_mut().weenie_mut(ObjectId(id)).unwrap().pwd;
            item.combat_use = Some(usage);
            item.ammo_type = Some(1);
        }
        run.advance(9.);
        assert_eq!(
            sent_count(&run, &wield),
            1,
            "{:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(sent_count(&run, "wield 0x80000a29 0x800000"), 1);
        assert!(
            run.sent().contains(&format!("missile_attack {FOE:#x}")),
            "{:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn an_automatic_mage_can_defend_itself_when_the_last_attack_component_runs_out() {
    let mut run = tank_in(
        PluginRun::new().with_cast_failures([0x0400]),
        &SharedFiles::default(),
        vec![
            wand(),
            blade(0x8000_0152, "Sword", 12),
            monster_at(0x8000_0310, "Drudge", 0., 1.),
        ],
    );
    run.set_skill("War Magic", 200);
    run.casts_land(true);
    hunt(&mut run, &["/tank set CombatStyle auto"], 15.);
    assert_eq!(sent_count(&run, "cast 27"), 1, "{:?}", run.console(TANK));
    assert!(
        logged(&run, "missing components for Flame Bolt I, using Sword"),
        "{:?}",
        run.console(TANK)
    );
    assert!(
        sent_count(&run, "melee_attack 0x80000310") > 0,
        "{:?}",
        run.sent()
    );
    run.type_line("/tank pause");
    run.type_line("/tank start");
    run.advance(6.);
    assert!(
        sent_count(&run, "cast 27") >= 2,
        "{:?} {:?}",
        run.sent(),
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn an_automatic_caster_walks_while_recovering_the_last_mana_but_rests_with_low_reserves() {
    for (mana, method, should_walk) in [(59, 4, true), (48, 4, true), (36, 4, false), (59, 1, true)]
    {
        let (mut run, _) = tank(vec![wand()]);
        run.set_vitals((100, 100), (100, 100), (mana, 100));
        hunt(
            &mut run,
            &[
                "/tank set CombatStyle war",
                &format!("/tank set TargetSelectMethod {method}"),
                "/tank route new once",
                "/tank route add 42.20N 33.96E",
            ],
            4.,
        );
        assert_eq!(
            !run.moves().is_empty(),
            should_walk,
            "{mana} {method} {:?} {:?}",
            run.moves(),
            run.console(TANK)
        );
        assert_eq!(
            logged(&run, "resting at"),
            !should_walk,
            "{mana} {method} {:?}",
            run.console(TANK)
        );
        if !should_walk {
            run.set_vitals((100, 100), (100, 100), (55, 100));
            run.advance(3.);
            assert!(run.moves().is_empty(), "{:?}", run.moves());
            run.set_vitals((100, 100), (100, 100), (60, 100));
            run.advance(3.);
            assert!(!run.moves().is_empty(), "{:?}", run.console(TANK));
        }
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_caster_rounding_a_corner_with_a_group_in_sight_steps_back_before_the_opening_bolt() {
    for case in [
        "group",
        "alone",
        "hidden",
        "short range",
        "single trail point",
        "blocked",
        "disabled",
    ] {
        let mut pack = vec![wand(), monster_at(0x8000_0c10, "Tusker", 0., 3.6)];
        if case != "alone" {
            pack.push(monster_at(0x8000_0c11, "Tusker", 0., 6.2));
            pack.push(monster_at(0x8000_0c12, "Tusker", 1., 7.));
        }
        let (mut run, _) = tank(pack);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.set_spell_range(27, if case == "short range" { 6. } else { 23. });
        hunt(
            &mut run,
            &["/tank set CombatStyle war", "/tank set EnableCombat false"],
            0.6,
        );
        if case != "single trail point" {
            for step in -5..=0 {
                let (ns, ew) = off(0., f64::from(step) * 2.);
                run.place_player(ns, ew);
                run.advance(0.4);
            }
        }
        match case {
            "hidden" => run.wall(off(-8., 4.8), off(8., 4.8)),
            "blocked" => run.wall(off(-8., -3.), off(8., -3.)),
            "disabled" => run.type_line("/tank set RetreatWhenHurt false"),
            _ => {}
        }
        run.type_line("/tank set EnableCombat true");
        for _ in 0..180 {
            run.advance(0.05);
            if sent_count(&run, "cast 27") > 0 {
                break;
            }
        }
        assert!(
            sent_count(&run, "cast 27") > 0,
            "{case} {:?}",
            run.console(TANK)
        );
        let back = (off(0., 0.).0 - run.player_place().unwrap().0) * 240.;
        assert_eq!(
            back > 4.,
            case == "group",
            "{case} {back} {:?}",
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_quiet_patrol_recovers_before_the_next_pull_when_only_reserve_doses_remain() {
    for (method, health, idle, rests) in [
        (4, 53, 80, true),
        (4, 64, 80, true),
        (4, 65, 80, false),
        (4, 60, 70, false),
        // Any targeting method recovers so.
        (1, 53, 80, true),
    ] {
        let (mut run, _) = tank(recovery_potions());
        run.set_vitals((health, 100), (100, 100), (100, 100));
        hunt(
            &mut run,
            &[
                "/tank route new once",
                "/tank route add 42.2N 33.96E",
                &format!("/tank set TargetSelectMethod {method}"),
                &format!("/tank set Recharge-NoTarg-HitP {idle}"),
            ],
            3.,
        );
        assert_eq!(
            logged(&run, "resting at"),
            rests,
            "{method} {health} {idle} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(sent_count(&run, "use 0x80005301"), 0);
        if rests {
            assert_eq!(run.moves(), ["sit"]);
            run.set_vitals((65, 100), (100, 100), (100, 100));
            run.advance(3.);
            assert_eq!(run.moves().get(1).map(String::as_str), Some("stand"));
            assert!(run.moves().len() > 2, "{:?}", run.console(TANK));
        }
    }
}

/// Behaviour: plugins.samples.the-tank-drinks-a-stamina-potion-before-resting
#[test]
fn a_patrol_adds_verified_doses_across_stacks_without_spending_its_reserve() {
    for (last_booster, cooldown_last, count, expected) in [
        (4, false, 3, true),
        (4, false, 2, false),
        (6, false, 3, false),
        (4, true, 3, false),
    ] {
        let pack = [(0x8000_5321, 4, 2), (0x8000_5322, last_booster, count)]
            .into_iter()
            .map(|(id, boost, n)| ScriptedObject {
                ints: vec![(89, boost), (90, 25)],
                stack: Some(n),
                max_stack: Some(100),
                ..held(id, "Stamina Tincture", item_type::MISC)
            })
            .collect();
        let (mut run, _) = tank(pack);
        run.set_vitals((100, 100), (35, 100), (100, 100));
        if cooldown_last {
            cooldown(&mut run, &[0x8000_5322], 60.);
        }
        hunt(
            &mut run,
            &["/tank route new once", "/tank route add 42.2N 33.96E"],
            3.,
        );
        assert_eq!(
            sent_count(&run, "use 0x80005321") + sent_count(&run, "use 0x80005322") > 0,
            expected,
            "{last_booster} {cooldown_last} {count} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn an_idle_hunter_can_use_a_spare_single_dose_before_resting() {
    for (booster, expected) in [(2, true), (6, false)] {
        let pack = [(0x8000_5323, 2, 20), (0x8000_5324, booster, 100)]
            .into_iter()
            .map(|(id, boost, n)| ScriptedObject {
                ints: vec![(89, boost), (90, n)],
                ..held(id, "Health Potion", item_type::MISC)
            })
            .collect();
        let (mut run, _) = tank(pack);
        run.set_vitals((55, 100), (100, 100), (100, 100));
        hunt(
            &mut run,
            &["/tank route new once", "/tank route add 42.2N 33.96E"],
            3.,
        );
        assert_eq!(
            sent_count(&run, "use 0x80005323") > 0,
            expected,
            "{booster} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(sent_count(&run, "use 0x80005324"), 0);
        if !expected {
            assert!(logged(&run, "resting at"));
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_caster_gets_clear_of_a_group_rushing_the_corner_before_committing_to_a_long_cast() {
    for case in [
        "rushing",
        "rounding the wall",
        "during the cast",
        "during the cast behind a wall",
        "side passage",
        "toward the charge",
        "stationary",
        "one moving",
        "behind a wall",
        "another floor",
        "blocked",
        "disabled",
        "paused",
    ] {
        let mut pack = vec![wand()];
        for i in 0..3u32 {
            let (east, north) = match (case, i) {
                ("side passage", 0) => (-7., 12.),
                ("toward the charge", 1) => (-9., 14.),
                _ => (f64::from(i), 13. + f64::from(i)),
            };
            pack.push(monster_at(0x8000_5730 + i, "Guard", east, north));
        }
        let (mut run, _) = tank(pack);
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.set_spell_range(27, 26.);
        hunt(
            &mut run,
            &["/tank set CombatStyle war", "/tank set EnableCombat false"],
            0.6,
        );
        for step in -5..=0 {
            let (ns, ew) = off(f64::from(step) * 2., 0.);
            run.place_player(ns, ew);
            run.advance(0.4);
        }
        match case {
            "behind a wall" | "rounding the wall" | "during the cast behind a wall" => {
                run.wall(off(0.5, 1.), off(0.5, 16.))
            }
            "another floor" => {
                let (ns, ew) = off(2., 15.);
                run.place_object_at(
                    0x8000_5732,
                    dereth_plugin_host::places::from_coords(ns, ew, 7.).unwrap(),
                );
            }
            "blocked" => run.wall(off(-3., -5.), off(-3., 5.)),
            "disabled" => run.type_line("/tank set RetreatWhenHurt false"),
            _ => {}
        }
        run.type_line("/tank set EnableCombat true");
        for _ in 0..60 {
            run.advance(0.05);
            if logged(&run, "target Guard") {
                break;
            }
        }
        assert!(
            logged(&run, "target Guard"),
            "{case}: {:?}",
            run.console(TANK)
        );
        if case == "paused" {
            run.type_line("/tank pause");
        }
        let second = case.starts_with("during the cast");
        if second {
            for _ in 0..160 {
                run.advance(0.05);
                if sent_count(&run, "cast 27") > 0 {
                    break;
                }
            }
            assert_eq!(sent_count(&run, "cast 27"), 1, "{:?}", run.console(TANK));
        }
        for i in 0..3u32 {
            if case == "stationary"
                || (matches!(case, "rounding the wall" | "side passage") && i == 0)
                || (case == "one moving" && i > 0)
                || (case == "another floor" && i == 2)
            {
                continue;
            }
            let east = match (case, i) {
                ("rounding the wall", _) => 0.,
                ("toward the charge", 1) => -9.,
                _ => f64::from(i),
            };
            let (ns, ew) = off(east, 9. + f64::from(i));
            run.move_object(0x8000_5730 + i, ns, ew);
        }
        for _ in 0..160 {
            run.advance(0.05);
            if sent_count(&run, "cast 27") > usize::from(second) {
                break;
            }
        }
        let west = (off(0., 0.).1 - run.player_place().unwrap().1) * 240.;
        assert_eq!(
            west > 4.,
            matches!(
                case,
                "rushing" | "rounding the wall" | "side passage" | "during the cast"
            ),
            "{case}: {west} {:?} {:?}",
            run.moves(),
            run.console(TANK)
        );
        assert_eq!(
            sent_count(&run, "cast 27") > usize::from(second),
            case != "paused",
            "{case}: {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-sells-its-loot-and-buys-its-buy-list-on-its-vendor-trip
#[test]
fn a_quiet_patrol_refills_supplies_before_spending_minutes_recovering_in_a_room() {
    use super::tank_items::{vendor, VENDOR};
    for case in ["ready", "out during rest", "disabled", "below combat mark"] {
        let mut objects = vendor();
        if case != "below combat mark" {
            objects.extend(recovery_potions());
        }
        let (mut run, _) = tank(objects);
        run.set_coins(1000);
        run.set_vitals(
            (if case == "below combat mark" { 32 } else { 53 }, 100),
            (100, 100),
            (100, 100),
        );
        run.select(VENDOR);
        run.type_line("/tank vendor set");
        if case == "disabled" {
            run.type_line("/tank set AutoRestock false");
        }
        if case != "out during rest" {
            run.type_line("/tank buy 3 Bread");
        }
        hunt(
            &mut run,
            &["/tank route new once", "/tank route add 42.2N 33.96E"],
            3.,
        );
        if case == "out during rest" {
            assert_eq!(run.moves(), ["sit"]);
            run.type_line("/tank buy 3 Bread");
        }
        run.advance(4.);
        let due = matches!(case, "ready" | "out during rest");
        assert_eq!(
            logged(&run, "out of Bread: going to Tester"),
            due,
            "{case}: {:?}",
            run.console(TANK)
        );
        assert_eq!(
            logged(&run, "sitting to recover"),
            case != "ready",
            "{case}: {:?}",
            run.console(TANK)
        );
        if case == "out during rest" {
            assert_eq!(run.moves().get(1).map(String::as_str), Some("stand"));
        }
    }
}

/// Behaviour: plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters
#[test]
fn a_caster_recovers_before_a_new_pull_but_defends_the_patrol_and_respects_a_target_lock() {
    use dereth_protocol::combat::DefenderNotification;
    const GUARD: u32 = 0x8000_2156;
    for case in [
        "waiting", "respawn", "nearby", "attacker", "lock", "disabled", "manual",
    ] {
        let mut run = tank_in(
            PluginRun::new().with_spells(&[(5352, "Nether Bolt IV", 5)], true),
            &SharedFiles::default(),
            vec![wand()],
        );
        run.set_spell_range(5352, 25.);
        run.set_vitals((100, 100), (100, 100), (35, 100));
        run.casts_land(true);
        let guard = || monster_at(GUARD, "Guard", if case == "nearby" { 5. } else { 16. }, 0.);
        if case != "respawn" {
            run.spawn(vec![guard()]);
        }
        match case {
            "lock" => {
                run.type_line("/tank set TargetLock true");
                run.select(GUARD);
            }
            "disabled" => run.type_line("/tank set RestWhenIdle false"),
            "manual" => run.type_line("/tank set TargetSelectMethod 1"),
            _ => {}
        }
        hunt(
            &mut run,
            &[
                "/tank set CombatStyle void",
                "/tank route new once",
                "/tank route add 42.20N 33.96E",
            ],
            1.,
        );
        if case == "respawn" {
            run.spawn(vec![guard()]);
        }
        if case == "attacker" {
            run.server_says(&[ui_event(&DefenderNotification {
                attacker_name: "Guard".into(),
                damage_type: 4,
                damage: 12,
                damage_location: 1,
                percent: 0.12,
                ..Default::default()
            })]);
        }
        run.advance(5.);
        if matches!(case, "waiting" | "respawn") {
            assert!(logged(&run, "resting at"), "{case} {:?}", run.console(TANK));
            run.set_vitals((100, 100), (100, 100), (55, 100));
            run.advance(3.);
            assert_eq!(sent_count(&run, "cast 5352"), 0, "{case} {:?}", run.sent());
            assert!(run.moves().is_empty(), "{case} {:?}", run.moves());
            run.set_vitals((100, 100), (100, 100), (60, 100));
            run.advance(5.);
        }
        assert!(
            sent_count(&run, "cast 5352") > 0,
            "{case} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_locally_missing_component_stops_repeating_heals_and_does_not_blacklist_a_monster() {
    let (mut run, _) = tank(vec![wand(), monster_at(0x8000_0310, "Drudge", 0., 3.)]);
    run.set_player_bool(dereth_client_model::magic::SPELL_COMPONENTS_REQUIRED, true);
    run.set_vitals((42, 100), (100, 100), (100, 100));
    hunt(
        &mut run,
        &["/tank set CombatStyle war", "/tank set HealSpells 15"],
        10.,
    );
    let log = run.console(TANK);
    assert_eq!(
        logged_count(&run, "Heal Self I: missing components"),
        1,
        "{log:?}"
    );
    assert!(
        logged(&run, "paused: missing components for Flame Bolt I"),
        "{log:?}"
    );
    assert!(!logged(&run, "spells keep failing"), "{log:?}");
    assert!(
        !run.sent().iter().any(|s| s.starts_with("cast ")),
        "{:?}",
        run.sent()
    );
    run.set_player_bool(dereth_client_model::magic::SPELL_COMPONENTS_REQUIRED, false);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.type_line("/tank start");
    run.advance(4.);
    assert!(sent_count(&run, "cast 27") > 0, "{:?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn two_missing_components_leave_other_healing_ranks_available_in_combat() {
    let mut run = tank_in(
        PluginRun::new()
            .with_spells(
                &[(1161, "Heal Self VI", 2), (1158, "Heal Self III", 2)],
                true,
            )
            .with_cast_failures([0x0400, 0x0400]),
        &SharedFiles::default(),
        vec![wand(), monster_at(0x8000_0310, "Drudge", 0., 3.)],
    );
    run.casts_land(true);
    run.set_vitals((42, 100), (100, 100), (100, 100));
    hunt(&mut run, &["/tank set HealSpells 1161,1158,15"], 6.);
    let casts: Vec<_> = run
        .sent()
        .iter()
        .filter_map(|line| line.strip_prefix("cast ")?.split_whitespace().next())
        .take(3)
        .map(str::to_owned)
        .collect();
    assert_eq!(casts, ["1161", "1158", "15"], "{:?}", run.console(TANK));
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_chase_off_the_dungeon_patrol_does_not_lead_to_another_until_we_rejoin() {
    let mut package = read_package(&samples().join("tank"));
    package
        .files
        .get_mut("main.lua")
        .unwrap()
        .extend_from_slice(
            br#"
commands.add("patrolcheck", "", function(args)
    local p = game.player.position
    local at = { cell = p.cell, x = p.x + (args == "back" and 3 or 13), y = p.y, z = p.z }
    E.use_route({ kind = "circular", at = 1, dungeon = patrol.block(p), rooms = {},
        points = { {kind = "point", position = at, tight = args == "bend" or args == "charged"} }, modified = args == "edited" })
    E.set_target(args == "fighting" and {id = 0x80002526, ranged = true, engaged = true} or nil)
    -- Partway to one guard, outside the patrol radius but still out of reach.
    if args == "approaching" then E.set_target({id = 0x80002526, pursuing = E.route()}) end
    if args == "another" then E.set_target({id = 0x80002527, pursuing = E.route()}) end
    if args == "changed" then E.set_target({id = 0x80002526, pursuing = {}}) end
    local found = E.choose_target()
    print(args, found and found.name or "none", E.choose_target(nil, true) ~= nil)
end)
"#,
        );
    let mut run = PluginRun::new();
    run.load(package);
    const GUARD: u32 = 0x8000_2526;
    run.scripted_world("Tester", vec![monster_at(GUARD, "Guard", -7., 0.)]);
    let mut p = dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).unwrap();
    p.cell.0 = (p.cell.0 & 0xFFFF_0000) | 0x0100;
    run.place_player_at(p);
    run.advance(0.5);
    run.type_line("/tank set EnableNav true");
    for (case, distance, expected) in [
        ("off", -7., false),
        ("far", -17., false),
        ("ahead", 11., true),
        ("bend", 11., false),
        ("charged", 2., true),
        ("melee", -2., true),
        ("back", -7., true),
        ("fighting", -10., true),
        ("approaching", -5., true),
        ("another", -5., false),
        ("changed", -5., false),
        ("edited", -9., true),
        ("manual", -9., true),
        ("lock", -9., true),
    ] {
        let mut guard = p;
        guard.frame.origin.x += distance;
        run.place_object_at(GUARD, guard);
        if case == "manual" {
            run.type_line("/tank set TargetSelectMethod 1");
        }
        if case == "lock" {
            run.type_line("/tank set TargetSelectMethod 4");
            run.type_line("/tank set TargetLock true");
            run.select(GUARD);
        }
        run.type_line(&format!("/patrolcheck {case}"));
        run.advance(0.1);
        let result = if expected {
            "Guard\ttrue"
        } else {
            "none\tfalse"
        };
        assert!(
            run.console(TANK)
                .iter()
                .any(|s| s == &format!("{case}\t{result}")),
            "{case} {:?}",
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_patrol_finishes_approaching_one_guard_across_its_attack_radius() {
    const GUARD: u32 = 0x8000_2535;
    let mut package = read_package(&samples().join("tank"));
    package
        .files
        .get_mut("main.lua")
        .unwrap()
        .extend_from_slice(
            br#"
commands.add("patroltest", "", function()
    local p = game.player.position
    local point = { cell = p.cell, x = p.x - 7, y = p.y, z = p.z }
    start()
    E.use_route({ kind = "circular", dungeon = patrol.block(p), rooms = {}, at = 1,
        points = {{kind = "point", position = point}, {kind = "point", position = p}} })
end)
"#,
        );
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .unwrap(),
    );
    run.load(package);
    run.scripted_world("Tester", vec![monster_at(GUARD, "Guard", 11., 0.)]);
    let mut p = dereth_plugin_host::places::from_coords(42.2, 33.8, 0.).unwrap();
    p.cell.0 = (p.cell.0 & 0xFFFF_0000) | 0x100;
    run.place_player_at(p);
    let mut guard = p;
    guard.frame.origin.x += 11.;
    run.place_object_at(GUARD, guard);
    run.advance(0.5);
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/patroltest");
    run.advance(12.);
    let log = run.console(TANK);
    assert!(
        sent_count(&run, &format!("melee_attack {GUARD:#x}")) > 0,
        "{log:?} {:?}",
        run.sent()
    );
    assert_eq!(
        log.iter().filter(|s| s.contains("target Guard (")).count(),
        1,
        "{log:?}"
    );
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_returning_hunter_rejoins_the_mapped_route_at_the_first_guard_instead_of_running_past() {
    const GUARD: u32 = 0x8000_2518;
    for (trip, kind, stop) in [
        ("bot", "mapped", true),
        ("shop", "mapped", true),
        ("bot", "edited", false),
        ("shop", "edited", false),
        ("bot", "clear", false),
        ("shop", "clear", false),
    ] {
        let mut package = read_package(&samples().join("tank"));
        package.files.get_mut("main.lua").unwrap().extend_from_slice(br#"
commands.add("returntest", "", function(args, words)
    local p = game.player.position
    local back = { cell = p.cell, x = p.x + 40, y = p.y, z = p.z }
    local route = { kind = "circular", dungeon = patrol.block(p), rooms = {}, modified = words[2] == "edited",
        points = { {kind = "point", position = p}, {kind = "point", position = back} } }
    start()
    E.use_route(route)
    route.at = 2
    local t = { route = route, stage = "returning", back = back, tries = 0 }
    if words[1] == "shop" then
        t.vendor, t.at, t.stops = {name="Healer"}, 1, {{}}
        require("refill").set_trip(t)
    else
        t.bot = {name="Buddy"}
        require("buffbot").set_trip(t)
    end
    task.every(100, function()
        if not t.reported and not (E.btrip() or E.trip()) then
            print("arrived", route.at, math.floor(game.player.position.x - p.x))
            t.reported = true
        end
    end)
end)
"#);
        let mut run = PluginRun::new();
        run.host().set_world_policy(
            dereth_plugin_host::policy_doc::parse(
                "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
            )
            .unwrap(),
        );
        run.load(package);
        run.scripted_world("Tester", vec![monster_at(GUARD, "Guard", 20., 0.)]);
        let mut p = dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).unwrap();
        p.cell.0 = (p.cell.0 & 0xFFFF_0000) | 0x100;
        run.place_player_at(p);
        let mut guard = p;
        guard.frame.origin.x += if kind == "clear" { 70. } else { 20. };
        run.place_object_at(GUARD, guard);
        run.advance(0.5);
        run.type_line("/tank set EnableNav true");
        run.type_line("/tank set EnableBuffing false");
        run.type_line(&format!("/returntest {trip} {kind}"));
        run.advance(12.);
        let lines = run.console(TANK);
        let at = lines.iter().find_map(|line| {
            line.strip_prefix("arrived\t2\t")
                .and_then(|s| s.parse::<i32>().ok())
        });
        assert!(
            at.is_some_and(|n| if stop { (1..=21).contains(&n) } else { n >= 30 }),
            "{trip} {kind} {lines:?} {:?}",
            run.sent()
        );
        if stop {
            assert!(
                run.sent().contains(&format!("melee_attack {GUARD:#x}")),
                "{trip} {kind} {lines:?} {:?}",
                run.sent()
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_hunter_hurt_on_a_long_trip_can_heal_and_still_reach_the_destination() {
    for case in ["hurt", "light", "none", "forbidden"] {
        let (mut run, _) = tank(if case == "none" {
            Vec::new()
        } else {
            recovery_potions()
        });
        run.set_vitals((100, 100), (100, 100), (100, 100));
        run.type_line("/tank set EnableBuffing false");
        if case == "forbidden" {
            run.type_line("/tank set Recharge-Norm-HitP 0");
        }
        run.type_line("/tank hunt 42.2N 34.4E");
        run.advance(3.0);
        assert!(logged(&run, "travelling to"), "{:?}", run.console(TANK));
        run.set_vitals(
            (if case == "light" { 95 } else { 25 }, 100),
            (100, 100),
            (100, 100),
        );
        run.advance(2.);
        assert_eq!(
            sent_count(&run, "use 0x80005301") > 0,
            case == "hurt",
            "{case}: {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        if case == "hurt" {
            run.set_vitals((100, 100), (100, 100), (100, 100));
        }
        run.advance(46.);
        let (ns, ew, _) = run.player_place().unwrap();
        assert!(
            (ns - 42.2).abs() < 0.01 && (ew - 34.4).abs() < 0.01,
            "{case} {ns} {ew} {:?}",
            run.console(TANK)
        );
        assert!(
            logged(&run, "hunting at 42.2N 34.4E"),
            "{case} {:?}",
            run.console(TANK)
        );
        assert!(
            !logged(&run, "could not travel"),
            "{case} {:?}",
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn repeated_early_buff_losses_close_only_the_affected_floor_and_can_be_forgotten() {
    use dereth_protocol::qualities::MagicRemoveEnchantment;
    let mut package = read_package(&samples().join("tank"));
    package.files.get_mut("main.lua").unwrap().extend_from_slice(br#"
commands.add("testcircuit", "", function(args)
    task.spawn(function()
        local z = args == "below" and -6 or 0
        local rooms, ways = {}, {}
        for i, xy in ipairs({ {293,-68.5}, {283,-68.5}, {273,-68.5}, {293,-58.5}, {273,-58.5} }) do
            local cell = 0x5B480366 + i
            rooms[i] = { id = i, cells = {cell}, middle = { cell = cell, x = xy[1], y = xy[2], z = z } }
        end
        for _, edge in ipairs({ {1,2}, {2,3}, {3,5}, {5,4}, {4,1} }) do
            table.insert(ways, {a = edge[1], b = edge[2]})
        end
        local r = patrol.from_rooms(rooms[1].middle, {rooms = rooms, ways = ways}, function() return true end)
        local center, far = false, false
        for _, point in ipairs(r.points) do
            if point.position.cell == rooms[2].middle.cell then center = true end
            if point.position.cell == rooms[3].middle.cell then far = true end
        end
        print("circuit", args, center, far)
    end)
end)
"#);
    let mut run = PluginRun::new().with_files(Box::new(SharedFiles::default()));
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .unwrap(),
    );
    run.load(package);
    run.scripted_world("Tester", Vec::new());
    let mut p = dereth_plugin_host::places::from_value(
        &dereth_plugin_api::Value::map()
            .with("cell", 0x5B48_0368_u32)
            .with("x", 283.2)
            .with("y", -68.5)
            .with("z", 0.005),
    )
    .unwrap();
    run.place_player_at(p);
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.advance(0.5);
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableBuffing false",
        "/tank start",
    ] {
        run.type_line(line);
    }
    let lose = |run: &mut PluginRun, secs: f64, single: bool, renew: bool| {
        for id in [1133, 2215] {
            run.receive_buff(0x5000_1234, id, secs);
        }
        run.advance(1.6);
        let removed: Vec<_> = [1133, 2215]
            .into_iter()
            .take(if single { 1 } else { 2 })
            .map(|id| {
                ui_event(&MagicRemoveEnchantment {
                    layered_spell_id: id,
                })
            })
            .collect();
        run.server_says(&removed);
        if renew {
            run.advance(0.1);
            run.receive_buff(0x5000_1234, 1133, 2700.);
        }
        run.advance(1.);
    };
    let circuit = |run: &mut PluginRun, name: &str, center: bool| {
        run.type_line(&format!("/testcircuit {name}"));
        run.advance(0.6);
        assert!(
            logged(run, &format!("circuit\t{name}\t{center}\ttrue")),
            "{:?}",
            run.console(TANK)
        );
    };
    lose(&mut run, 5., false, false);
    lose(&mut run, 1800., true, false);
    lose(&mut run, 1800., false, true);
    assert!(!logged(&run, "buffs lost early"));
    lose(&mut run, 1800., false, false);
    assert!(
        logged(&run, "2 buffs lost early"),
        "{:?}",
        run.console(TANK)
    );
    circuit(&mut run, "first", true);
    run.advance(15.);
    p.frame.origin.x = 282.1;
    run.place_player_at(p);
    lose(&mut run, 1800., false, false);
    circuit(&mut run, "again", false);
    circuit(&mut run, "below", true);
    run.type_line("/tank trips");
    assert!(
        run.printed()
            .iter()
            .any(|s| s.contains("2 buffs lost early")),
        "{:?}",
        run.printed()
    );
    run.scripted_logout();
    run.scripted_world("Tester", Vec::new());
    run.place_player_at(p);
    run.advance(0.5);
    circuit(&mut run, "saved", false);
    run.type_line("/tank traps");
    assert!(
        run.printed().iter().any(|s| s.contains("1 avoided")),
        "{:?}",
        run.printed()
    );
    run.type_line("/tank traps clear");
    circuit(&mut run, "cleared", true);
}

/// Behaviour: plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms
#[test]
fn a_buff_loss_in_the_only_passage_gets_a_checked_bend_on_both_legs_or_a_blocked_patrol() {
    for case in ["both", "one", "neither", "offset", "mirrored"] {
        let mut package = read_package(&samples().join("tank"));
        // The scripted host normally puts a standing point on its outdoor
        // grid. Keep these candidates in the hall and use its wall checks.
        let traps = package.files.get_mut("traps.lua").unwrap();
        traps.splice(
            ..0,
            br#"
local nav = {stand = function(p)
    -- The doorway has a narrow lip where it meets the broad hall.
    local origin = game.player.position
    local x, y = p.x - origin.x, math.abs(p.y - origin.y)
    if y < 1 and (math.abs(x-15) <= 0.5 or math.abs(x-25) <= 0.5) then return {} end
    if y > 4 and math.abs(x-24.5) < 0.5 then return {} end
    return {at = p}
end, walkable = nav.walkable}
"#
            .iter()
            .copied(),
        );
        package
            .files
            .get_mut("main.lua")
            .unwrap()
            .extend_from_slice(
                br#"
commands.add("hall", "", function(args)
    task.spawn(function()
        local p = game.player.position
        local rooms, ways = {}, {}
        for i, x in ipairs({0, 10, 20, 30, 40}) do
            local id = p.cell+i-1
            rooms[i] = {id=i, cells={id}, middle={cell=id, x=p.x+x, y=p.y, z=p.z}}
            if i > 1 then table.insert(ways, {a=i-1, b=i}) end
        end
        local offset = args == "offset" and 1.075 or args == "mirrored" and -1.075 or 2.3
        local spot = {block=patrol.block(p), cell=p.cell+2, x=p.x+20+offset, y=p.y+0.024, z=p.z, count=2}
        store.character.tank_traps = {spot}
        patrol.traps.reset()
        local r = patrol.from_rooms(p, {rooms=rooms, ways=ways}, function() return true end)
        local a, sides = r.points[#r.points].position, 0
        for i, point in ipairs(r.points) do
            local b = point.position
            assert(not patrol.crosses_trap(r, a, b), "unsafe leg")
            if math.abs(b.y-p.y) > 4 and math.abs(a.y-p.y) < 1 then
                -- At a run the character can come to a stop a meter beyond the turn.
                local past = {cell=a.cell, x=a.x+(b.x > a.x and 1 or -1), y=a.y, z=a.z}
                assert(not patrol.crosses_trap(r, past, b), "no room to stop")
            end
            if math.abs(b.y-p.y) > 4 then
                sides += 1
                assert(point.tight, "cutting a corner")
            end
            patrol.reached(r, i)
            a = b
        end
        if sides > 0 then
            local shorter = patrol.avoid(r, rooms[2].middle, rooms[3].middle.cell, function() return true end)
            assert(shorter and shorter.total == 2 and shorter.trap_blocked, "lost the reason the hall is blocked")
        end
        print("hall", r.total, r.visited, sides, r.trap_blocked and "blocked" or "open")
    end)
end)
"#,
            );
        let mut run = PluginRun::new();
        run.load(package);
        run.scripted_world("Tester", Vec::new());
        let mut p = dereth_plugin_host::places::from_coords(42.2, 33.8, 0.0).unwrap();
        p.cell.0 = (p.cell.0 & 0xFFFF_0000) | 0x0100;
        run.place_player_at(p);
        if case != "both" {
            run.wall(off(13., 3.), off(28., 3.));
        }
        if case == "neither" {
            run.wall(off(13., -3.), off(28., -3.));
        }
        run.advance(0.5);
        run.type_line(&format!("/hall {case}"));
        run.advance(2.);
        let expected = if case == "neither" {
            "hall\t2\t2\t0\tblocked"
        } else {
            "hall\t5\t5\t4\topen"
        };
        assert!(logged(&run, expected), "{case} {:?}", run.console(TANK));
    }
}

/// Behaviour: plugins.samples.the-tank-exports-character-status-only-when-enabled
#[test]
fn the_monitor_follows_the_attack_skill_and_defenses_when_the_fighting_style_changes() {
    let (mut run, mut files) = tank(Vec::new());
    for (name, level) in [
        ("Melee Defense", 406),
        ("Magic Defense", 238),
        ("Missile Defense", 277),
        ("Heavy Weapons", 406),
        ("Life Magic", 308),
        ("War Magic", 320),
        ("Missile Weapons", 375),
    ] {
        run.set_skill(name, level);
    }
    run.type_line("/tank monitor on");
    for (style, name, level) in [
        ("1h", "Heavy Weapons", 406),
        ("war", "War Magic", 320),
        ("harm", "Life Magic", 308),
        ("crossbow", "Missile Weapons", 375),
    ] {
        run.type_line(&format!("/tank set CombatStyle {style}"));
        run.advance(3.0);
        let path = files
            .list(TANK)
            .into_iter()
            .find(|s| s.starts_with("monitor/"))
            .unwrap();
        let sample: serde_json::Value =
            serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap();
        assert_eq!(sample["attack_skill"], name);
        assert_eq!(sample["attack_value"], level);
        assert_eq!(sample["attack_base"], level);
        assert_eq!(sample["melee_defense"], 406);
        assert_eq!(sample["missile_defense"], 277);
        assert_eq!(sample["magic_defense"], 238);
    }
    run.scripted_logout();
    let path = files
        .list(TANK)
        .into_iter()
        .find(|s| s.starts_with("monitor/"))
        .unwrap();
    let sample: serde_json::Value =
        serde_json::from_slice(&files.read(TANK, &path).unwrap()).unwrap();
    assert!(sample.get("attack_skill").is_none() && sample.get("melee_defense").is_none());
}

fn archer_pack(loaded: Option<usize>, ready: &[usize]) -> PluginRun {
    let mut pack = vec![
        monster_at(0x8000_0710, "Mite", 0., 1.),
        blade(0x8000_0740, "Sword", 12),
    ];
    for (i, (name, ammo)) in [
        ("Longbow", "Arrow"),
        ("Crossbow", "Quarrel"),
        ("Atlatl", "Dart"),
    ]
    .into_iter()
    .enumerate()
    {
        for (slot, name, base) in [
            (loc::MISSILE_WEAPON, name, 0x8000_0720),
            (loc::MISSILE_AMMO, ammo, 0x8000_0730),
        ] {
            if slot == loc::MISSILE_AMMO && !ready.contains(&i) {
                continue;
            }
            pack.push(ScriptedObject {
                worn: Some(i) == loaded,
                locations: Some(slot),
                ..held(
                    base + u32::try_from(i).unwrap(),
                    name,
                    item_type::MISSILE_WEAPON,
                )
            });
        }
    }
    let (mut run, _) = tank(pack);
    run.set_skill("Missile Weapons", 250);
    for i in 0..3 {
        for base in [0x8000_0720, 0x8000_0730] {
            if let Some(it) = run.world_mut().weenie_mut(ObjectId(base + i)) {
                it.pwd.ammo_type = Some(1 << i);
                it.pwd.combat_use = Some(if base == 0x8000_0720 { 2 } else { 3 });
            }
        }
    }
    run
}

fn give_archer_ammo(run: &mut PluginRun, kind: u32, name: &str) {
    let id = 0x8000_0730 + kind;
    run.spawn(vec![ScriptedObject {
        locations: Some(loc::MISSILE_AMMO),
        ..held(id, name, item_type::MISSILE_WEAPON)
    }]);
    let item = &mut run.world_mut().weenie_mut(ObjectId(id)).unwrap().pwd;
    item.ammo_type = Some(1 << kind);
    item.combat_use = Some(3);
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn an_automatic_archer_uses_a_supplied_launcher_and_keeps_a_loaded_one() {
    for (setting, held, stacks, pick) in [
        ("CombatStyle auto", Some(0), &[1][..], 1),
        ("CombatStyle auto", Some(0), &[2], 2),
        ("CombatStyle auto", Some(1), &[0, 1, 2], 1),
        ("Weapons Atlatl", None, &[0, 1, 2], 2),
        ("Ammo Dart", Some(0), &[0, 1, 2], 2),
        ("Weapon Crossbow", None, &[0, 1, 2], 1),
    ] {
        let mut run = archer_pack(held, stacks);
        run.world_mut().combat.current_style = [0x8000_003F, 0x8000_0041, 0x8000_013B][pick];
        hunt(&mut run, &[&format!("/tank set {setting}")], 6.);
        let actions = run.sent();
        let swaps: Vec<_> = actions
            .iter()
            .filter(|s| s.starts_with("wield "))
            .cloned()
            .collect();
        let expected = if held == Some(pick) {
            vec![]
        } else {
            vec![
                format!("wield 0x8000072{pick} 0x400000"),
                format!("wield 0x8000073{pick} 0x800000"),
            ]
        };
        assert_eq!(
            swaps,
            expected,
            "{setting} {stacks:?} {actions:?} {:?}",
            run.console(TANK)
        );
        assert!(
            actions.iter().any(|s| s == "missile_attack 0x80000710"),
            "{setting} {actions:?} {:?}",
            run.console(TANK)
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn the_last_arrow_switches_to_bolts_before_melee_unless_the_bow_is_required() {
    for (setting, change) in [
        ("CombatStyle auto", true),
        ("CombatStyle bow", false),
        ("Weapon Longbow", false),
        ("Ammo Arrow", false),
    ] {
        let mut run = archer_pack(Some(0), &[0, 1]);
        run.world_mut().combat.current_style = 0x8000_003F;
        hunt(&mut run, &[&format!("/tank set {setting}")], 4.);
        let shots = sent_count(&run, "missile_attack 0x80000710");
        assert!(
            shots > 0,
            "{setting} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        // The server empties the ammunition slot as the stack runs out.
        run.world_mut().server_says_remove(
            ObjectId(0x8000_0730),
            dereth_primitives::ServerTime(4.),
            &mut dereth_client_model::NullSink,
        );
        run.remove(0x8000_0730);
        run.world_mut().combat.current_style = 0x8000_0041;
        run.advance(4.);
        assert_eq!(
            sent_count(&run, "wield 0x80000721 0x400000"),
            usize::from(change),
            "{setting} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert_eq!(
            sent_count(&run, "wield 0x80000731 0x800000"),
            usize::from(change),
            "{setting} {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        if change {
            assert_eq!(
                sent_count(&run, "wield 0x80000740 0x100000"),
                0,
                "{:?}",
                run.sent()
            );
            assert!(
                sent_count(&run, "missile_attack 0x80000710") > shots,
                "{:?} {:?}",
                run.sent(),
                run.console(TANK)
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn an_automatic_archer_puts_the_sword_away_when_darts_for_a_spare_atlatl_arrive() {
    let mut run = archer_pack(Some(0), &[]);
    hunt(&mut run, &[], 6.);
    assert!(
        sent_count(&run, "melee_attack 0x80000710") > 0,
        "{:?} {:?}",
        run.sent(),
        run.console(TANK)
    );
    give_archer_ammo(&mut run, 2, "Dart");
    run.world_mut().combat.current_style = 0x8000_013B;
    run.advance(8.);
    assert!(
        sent_count(&run, "missile_attack 0x80000710") > 0,
        "{:?} {:?}",
        run.sent(),
        run.console(TANK)
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn a_new_launcher_choice_takes_effect_even_if_the_monitor_has_already_checked_the_pack() {
    let mut run = archer_pack(None, &[0, 1, 2]);
    run.type_line("/tank monitor on");
    run.advance(2.);
    run.world_mut().combat.current_style = 0x8000_0041;
    hunt(&mut run, &["/tank set Weapon Crossbow"], 5.);
    assert!(
        sent_count(&run, "missile_attack 0x80000710") > 0,
        "{:?} {:?}",
        run.sent(),
        run.console(TANK)
    );
    assert_eq!(
        sent_count(&run, "wield 0x80000720 0x400000"),
        0,
        "{:?}",
        run.sent()
    );
    assert_eq!(
        sent_count(&run, "wield 0x80000721 0x400000"),
        1,
        "{:?}",
        run.sent()
    );
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn better_ammunition_beats_starter_arrows_when_an_automatic_archer_has_no_launcher_in_hand() {
    for (name, choose_bolts) in [
        ("Greater Armor Piercing Quarrel", true),
        ("Raider Lightning Quarrel", false),
    ] {
        let mut run = archer_pack(None, &[0]);
        give_archer_ammo(&mut run, 1, name);
        run.world_mut().combat.current_style = if choose_bolts {
            0x8000_0041
        } else {
            0x8000_003F
        };
        hunt(&mut run, &[], 6.);
        let n = usize::from(choose_bolts);
        for action in [
            format!("wield 0x8000072{n} 0x400000"),
            format!("wield 0x8000073{n} 0x800000"),
        ] {
            assert_eq!(
                sent_count(&run, &action),
                1,
                "{name}: {:?} {:?}",
                run.sent(),
                run.console(TANK)
            );
        }
        assert!(
            sent_count(&run, "missile_attack 0x80000710") > 0,
            "{:?}",
            run.sent()
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn automatic_dual_wield_uses_the_attack_skill_and_keeps_both_hands_after_a_pack_check() {
    for case in [
        "trained",
        "stronger",
        "named",
        "worn shield",
        "starter shield",
        "trained shield",
        "named shield",
        "combat list",
        "no pair",
        "early world",
        "untrained",
        "weak offhand",
        "one hand",
    ] {
        let mut objects = vec![
            blade(0x8000_0870, "Sword", 12),
            ScriptedObject {
                locations: Some(loc::SHIELD),
                worn: case == "worn shield",
                ints: vec![(28, 100)],
                ..held(0x8000_0872, "Round Shield", item_type::ARMOR)
            },
            monster_at(0x8000_0873, "Guard", 1., 0.),
        ];
        if case != "no pair" {
            let mut knife = blade(0x8000_0871, "Knife", 10);
            if case == "weak offhand" {
                knife.ints.extend([(158, 7), (160, 275)]);
            }
            objects.push(knife);
        }
        let (mut run, _) = tank(objects);
        run.set_skill("Finesse Weapons", 330);
        if matches!(case, "trained shield" | "starter shield") {
            run.set_skill("Shield", if case == "trained shield" { 345 } else { 80 });
        }
        if case != "untrained" {
            run.set_skill(
                "Dual Wield",
                if matches!(
                    case,
                    "stronger" | "early world" | "combat list" | "weak offhand"
                ) {
                    350
                } else {
                    320
                },
            );
        }
        run.world_mut().era_features.dual_wield = case != "early world";
        let setting = match case {
            "named" => "/tank set Offhand Knife",
            "named shield" => "/tank set Offhand Round Shield",
            "one hand" => "/tank set CombatStyle 1h",
            "combat list" => "/tank set Weapons Sword",
            _ => "/tank set CombatStyle auto",
        };
        hunt(&mut run, &[setting], 24.);
        let dual = matches!(case, "trained" | "stronger" | "named" | "starter shield");
        let log = run.console(TANK);
        assert_eq!(
            sent_count(&run, "wield 0x80000871 0x200000"),
            usize::from(dual),
            "{case}: {:?} {log:?}",
            run.sent()
        );
        assert_eq!(
            sent_count(&run, "wield 0x80000872 0x200000"),
            usize::from(!dual && case != "worn shield"),
            "{case}: {:?} {log:?}",
            run.sent()
        );
        if dual {
            assert!(
                !run.sent()
                    .iter()
                    .any(|s| s.starts_with("put_item_in_container 0x80000871")),
                "{case}: {:?}",
                run.sent()
            );
        }
        assert!(!logged(&run, "paused:"), "{case}: {log:?}");
        assert!(
            sent_count(&run, "melee_attack 0x80000873") > 1,
            "{case}: {:?} {log:?}",
            run.sent()
        );
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn automatic_style_compares_attack_skills_with_the_spells_the_character_can_use() {
    for (skill, value, spell, expected) in [
        ("War Magic", 380, None, "cast 27"),
        (
            "Void Magic",
            380,
            Some((5349, "Nether Bolt I", 5)),
            "cast 5349",
        ),
        (
            "Life Magic",
            380,
            Some((1237, "Drain Health Other I", 2)),
            "cast 1237",
        ),
        ("Life Magic", 380, Some((7, "Harm Other I", 2)), "cast 7"),
        (
            "Life Magic",
            380,
            Some((1238, "Drain Mana Other I", 2)),
            "melee_attack",
        ),
        ("Void Magic", 380, None, "melee_attack"),
        ("War Magic", 82, None, "melee_attack"),
        ("Two Handed Combat", 350, None, "wield 0x80000301"),
    ] {
        let mut pack = blades();
        pack.push(wand());
        let mut run = tank_in(
            PluginRun::new().with_spells(spell.as_slice(), true),
            &SharedFiles::default(),
            pack,
        );
        run.specialize_skill("Finesse Weapons", 82);
        run.set_skill(skill, value);
        hunt(&mut run, &["/tank set CombatStyle auto"], 6.);
        let sent = run.sent();
        assert!(
            sent.iter().any(|s| s.starts_with(expected)),
            "{skill} {value} {spell:?}: {sent:?} {:?}",
            run.console(TANK),
        );
        if expected.starts_with("cast ") {
            assert!(
                !sent.iter().any(|s| s.starts_with("melee_attack")),
                "{sent:?}"
            );
        }
    }
}

/// Behaviour: plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style
#[test]
fn automatic_style_checks_the_actual_weapon_before_committing_to_an_attack_skill() {
    for (case, command, expected) in [
        ("named melee", "Weapon Sword", "melee_attack"),
        ("named caster", "Weapon Wand", "cast 27"),
        ("separate caster", "CasterWeapon Wand", "melee_attack"),
        ("restricted", "Weapons Axe", "cast 27"),
        ("too heavy", "CombatStyle auto", "cast 27"),
        ("other skill", "CombatStyle auto", "cast 27"),
        ("too advanced", "CombatStyle auto", "melee_attack"),
    ] {
        let mut sword = blade(0x8000_0880, "Sword", 25);
        let mut caster = wand();
        if case == "too heavy" {
            sword.ints.extend([(158, 2), (159, 2), (160, 500)]);
        }
        if case == "too advanced" {
            caster.ints.extend([(158, 7), (160, 275)]);
        }
        let (mut run, _) = tank(vec![sword, caster, monster_at(0x8000_0881, "Mite", 0., 1.)]);
        run.set_skill("Heavy Weapons", 400);
        run.set_skill(
            "Finesse Weapons",
            if case == "other skill" { 82 } else { 400 },
        );
        run.set_skill(
            "War Magic",
            if matches!(case, "named melee" | "too advanced") {
                450
            } else {
                375
            },
        );
        hunt(&mut run, &[&format!("/tank set {command}")], 6.);
        let attack = run
            .sent()
            .into_iter()
            .find(|s| s.starts_with("cast ") || s.starts_with("melee_attack"));
        assert!(
            attack.is_some_and(|s| s.starts_with(expected)),
            "{case}: {:?} {:?}",
            run.sent(),
            run.console(TANK)
        );
        assert!(!logged(&run, "paused:"), "{case}: {:?}", run.console(TANK));
    }

    let mut archer = archer_pack(None, &[0, 1, 2]);
    archer.set_skill("Finesse Weapons", 400);
    archer.world_mut().combat.current_style = 0x8000_0041;
    hunt(&mut archer, &["/tank set Weapon Crossbow"], 6.);
    assert_eq!(
        sent_count(&archer, "wield 0x80000721 0x400000"),
        1,
        "{:?}",
        archer.sent()
    );
    assert!(
        sent_count(&archer, "missile_attack 0x80000710") > 0,
        "{:?}",
        archer.sent()
    );
}

/// Behaviour: plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it
#[test]
fn a_hunter_hit_during_recall_finishes_the_recall_once_and_heals_on_the_walk_from_the_stone() {
    use dereth_testkit::scripted_travel::ScriptedRecall;
    let (mut run, _) = tank(recovery_potions());
    let stone = dereth_plugin_host::places::from_coords(42.2, 45., 0.).unwrap();
    run.scripted_portals(
        &[],
        vec![ScriptedRecall {
            recall: dereth_navigation::Recall::Lifestone,
            to: stone,
        }],
    );
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank hunt 42.2N 45.3E");
    let recalls = |run: &PluginRun| {
        run.moves()
            .iter()
            .filter(|m| m.as_str() == "travel recall lifestone")
            .count()
    };
    for _ in 0..80 {
        run.advance(0.05);
        if recalls(&run) > 0 {
            break;
        }
    }
    assert_eq!(
        recalls(&run),
        1,
        "{:?} {:?}",
        run.moves(),
        run.console(TANK)
    );
    // The body is busy until the recall lands, two seconds in this world.
    run.set_vitals((25, 100), (100, 100), (100, 100));
    run.advance(1.);
    assert_eq!(
        sent_count(&run, "use 0x80005301"),
        0,
        "{:?}",
        run.console(TANK)
    );
    for _ in 0..80 {
        run.advance(0.05);
        if sent_count(&run, "use 0x80005301") > 0 {
            break;
        }
    }
    let (_, ew, _) = run.player_place().unwrap();
    assert!(
        (44.99..45.2).contains(&ew),
        "by the stone: {ew} {:?}",
        run.console(TANK)
    );
    assert_eq!(
        sent_count(&run, "use 0x80005301"),
        1,
        "{:?}",
        run.console(TANK)
    );
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.advance(28.);
    assert_eq!(
        recalls(&run),
        1,
        "{:?} {:?}",
        run.moves(),
        run.console(TANK)
    );
    assert!(
        logged(&run, "hunting at 42.2N 45.3E"),
        "{:?}",
        run.console(TANK)
    );
}
