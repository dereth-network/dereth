//! The lines an automation plugin reads to follow its casts, kills, loot and refusals, each heard
//! through `chat.line` with the words and the type the final retail client prints for the same
//! message. The client words some itself, from an error code, a combat event, a salvage result or
//! the speech around a speaker's words; the rest are the server's words, printed as it sent them,
//! taken here from lines the retail game sent. Fixture: a scripted world and a plugin that prints
//! each line it hears as `<type>|<text>`.

use dereth_client_model::combat::damage_type;
use dereth_client_net::client_session::SessionEvent;
use dereth_plugin_host::Package;
use dereth_primitives::ObjectId;
use dereth_protocol::combat::{
    AttackerNotification, DefenderNotification, EvasionAttackerNotification,
    EvasionDefenderNotification, VictimNotificationOther,
};
use dereth_protocol::comms::{
    CommunicationChannelBroadcastRecv, CommunicationHearDirectSpeech, CommunicationHearSpeech,
    CommunicationTextboxString, CommunicationTransientString, CommunicationWeenieError,
    CommunicationWeenieErrorWithString,
};
use dereth_protocol::items::{SalvageResult, SalvageResultMessage};
use dereth_rules::slots::loc;
use dereth_rules::weenie::{bitfield, item_type};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::plugins::{ui_event, PluginRun, ScriptedObject, SCRIPTED_PLAYER};

dereth_testkit::scenarios! {
    scenario_a_refusal_while_busy_reads_youre_too_busy => a_refusal_while_busy_reads_youre_too_busy ["plugins.chat-lines.a-refusal-while-busy-reads-youre-too-busy"],
    scenario_a_spell_without_its_components_reads_you_dont_have_all_the_components => a_spell_without_its_components_reads_you_dont_have_all_the_components ["plugins.chat-lines.a-spell-without-its-components-reads-you-dont-have-all-the-components"],
    scenario_a_spell_without_the_mana_reads_you_dont_have_enough_mana => a_spell_without_the_mana_reads_you_dont_have_enough_mana ["plugins.chat-lines.a-spell-without-the-mana-reads-you-dont-have-enough-mana"],
    scenario_a_fizzled_spell_reads_your_spell_fizzled => a_fizzled_spell_reads_your_spell_fizzled ["plugins.chat-lines.a-fizzled-spell-reads-your-spell-fizzled"],
    scenario_a_gift_turned_down_reads_who_is_not_accepting_gifts => a_gift_turned_down_reads_who_is_not_accepting_gifts ["plugins.chat-lines.a-gift-turned-down-reads-who-is-not-accepting-gifts"],
    scenario_a_gift_to_someone_busy_reads_who_is_too_busy_to_accept_it => a_gift_to_someone_busy_reads_who_is_too_busy_to_accept_it ["plugins.chat-lines.a-gift-to-someone-busy-reads-who-is-too-busy-to-accept-it"],
    scenario_a_gift_to_a_frightened_creature_reads_who_cowers_from_you => a_gift_to_a_frightened_creature_reads_who_cowers_from_you ["plugins.chat-lines.a-gift-to-a-frightened-creature-reads-who-cowers-from-you"],
    scenario_a_heal_on_someone_unhurt_reads_who_is_already_at_full_health => a_heal_on_someone_unhurt_reads_who_is_already_at_full_health ["plugins.chat-lines.a-heal-on-someone-unhurt-reads-who-is-already-at-full-health"],
    scenario_salvaging_with_someone_elses_tool_reads_you_do_not_own_that_salvage_tool => salvaging_with_someone_elses_tool_reads_you_do_not_own_that_salvage_tool ["plugins.chat-lines.salvaging-with-someone-elses-tool-reads-you-do-not-own-that-salvage-tool"],
    scenario_salvaging_with_something_else_reads_that_is_not_a_salvaging_tool => salvaging_with_something_else_reads_that_is_not_a_salvaging_tool ["plugins.chat-lines.salvaging-with-something-else-reads-that-is-not-a-salvaging-tool"],
    scenario_salvaging_an_unsuitable_item_reads_which_was_not_suitable => salvaging_an_unsuitable_item_reads_which_was_not_suitable ["plugins.chat-lines.salvaging-an-unsuitable-item-reads-which-was-not-suitable"],
    scenario_salvaging_an_invalid_list_reads_the_list_is_invalid => salvaging_an_invalid_list_reads_the_list_is_invalid ["plugins.chat-lines.salvaging-an-invalid-list-reads-the-list-is-invalid"],
    scenario_salvaging_items_being_traded_reads_you_cannot_salvage_them => salvaging_items_being_traded_reads_you_cannot_salvage_them ["plugins.chat-lines.salvaging-items-being-traded-reads-you-cannot-salvage-them"],
    scenario_an_action_soon_after_a_player_killer_battle_reads_too_recently => an_action_soon_after_a_player_killer_battle_reads_too_recently ["plugins.chat-lines.an-action-soon-after-a-player-killer-battle-reads-too-recently"],
    scenario_a_spell_cast_on_you_that_cannot_land_reads_you_are_an_invalid_target => a_spell_cast_on_you_that_cannot_land_reads_you_are_an_invalid_target ["plugins.chat-lines.a-spell-cast-on-you-that-cannot-land-reads-you-are-an-invalid-target"],
    scenario_a_spell_cast_on_you_with_nothing_to_land_on_reads_no_appropriate_targets => a_spell_cast_on_you_with_nothing_to_land_on_reads_no_appropriate_targets ["plugins.chat-lines.a-spell-cast-on-you-with-nothing-to-land-on-reads-no-appropriate-targets"],
    scenario_a_locked_door_reads_the_door_is_locked => a_locked_door_reads_the_door_is_locked ["plugins.chat-lines.a-locked-door-reads-the-door-is-locked"],
    scenario_your_blow_reads_you_hit_it_for_its_points_of_damage => your_blow_reads_you_hit_it_for_its_points_of_damage ["plugins.chat-lines.your-blow-reads-you-hit-it-for-its-points-of-damage"],
    scenario_your_critical_blow_starts_critical_hit_and_two_spaces => your_critical_blow_starts_critical_hit_and_two_spaces ["plugins.chat-lines.your-critical-blow-starts-critical-hit-and-two-spaces"],
    scenario_your_blows_conditions_lead_the_line_in_order => your_blows_conditions_lead_the_line_in_order ["plugins.chat-lines.your-blows-conditions-lead-the-line-in-order"],
    scenario_a_blow_on_you_names_the_body_part_and_the_element => a_blow_on_you_names_the_body_part_and_the_element ["plugins.chat-lines.a-blow-on-you-names-the-body-part-and-the-element"],
    scenario_a_critical_blow_on_you_starts_critical_hit_and_one_space => a_critical_blow_on_you_starts_critical_hit_and_one_space ["plugins.chat-lines.a-critical-blow-on-you-starts-critical-hit-and-one-space"],
    scenario_an_attack_evaded_reads_it_evaded_your_attack => an_attack_evaded_reads_it_evaded_your_attack ["plugins.chat-lines.an-attack-evaded-reads-it-evaded-your-attack"],
    scenario_an_attack_you_evade_reads_you_evaded_it => an_attack_you_evade_reads_you_evaded_it ["plugins.chat-lines.an-attack-you-evade-reads-you-evaded-it"],
    scenario_a_kill_reads_the_servers_death_message => a_kill_reads_the_servers_death_message ["plugins.chat-lines.a-kill-reads-the-servers-death-message"],
    scenario_a_salvage_reads_what_you_obtain_using_your_knowledge => a_salvage_reads_what_you_obtain_using_your_knowledge ["plugins.chat-lines.a-salvage-reads-what-you-obtain-using-your-knowledge"],
    scenario_a_cast_at_a_creature_reads_casting_and_the_spell => a_cast_at_a_creature_reads_casting_and_the_spell ["plugins.chat-lines.a-cast-at-a-creature-reads-casting-and-the-spell"],
    scenario_a_cast_at_the_wrong_kind_of_target_reads_this_spell_cannot_be_cast_on_it => a_cast_at_the_wrong_kind_of_target_reads_this_spell_cannot_be_cast_on_it ["plugins.chat-lines.a-cast-at-the-wrong-kind-of-target-reads-this-spell-cannot-be-cast-on-it"],
    scenario_your_own_spell_words_read_you_say => your_own_spell_words_read_you_say ["plugins.chat-lines.your-own-spell-words-read-you-say"],
    scenario_another_speaker_reads_a_name_link_and_says => another_speaker_reads_a_name_link_and_says ["plugins.chat-lines.another-speaker-reads-a-name-link-and-says"],
    scenario_a_tell_to_you_reads_a_name_link_and_tells_you => a_tell_to_you_reads_a_name_link_and_tells_you ["plugins.chat-lines.a-tell-to-you-reads-a-name-link-and-tells-you"],
    scenario_a_fellowship_line_reads_fellowship_and_a_name_link => a_fellowship_line_reads_fellowship_and_a_name_link ["plugins.chat-lines.a-fellowship-line-reads-fellowship-and-a-name-link"],
    scenario_a_lines_breaks_at_either_end_are_not_part_of_it => a_lines_breaks_at_either_end_are_not_part_of_it ["plugins.chat-lines.a-lines-breaks-at-either-end-are-not-part-of-it"],
    scenario_a_cast_on_yourself_reads_as_the_server_words_it => a_cast_on_yourself_reads_as_the_server_words_it ["plugins.chat-lines.a-cast-on-yourself-reads-as-the-server-words-it"],
    scenario_a_cast_refreshing_its_own_reads_as_the_server_words_it => a_cast_refreshing_its_own_reads_as_the_server_words_it ["plugins.chat-lines.a-cast-refreshing-its-own-reads-as-the-server-words-it"],
    scenario_a_cast_on_a_creature_reads_as_the_server_words_it => a_cast_on_a_creature_reads_as_the_server_words_it ["plugins.chat-lines.a-cast-on-a-creature-reads-as-the-server-words-it"],
    scenario_a_cast_surpassed_reads_as_the_server_words_it => a_cast_surpassed_reads_as_the_server_words_it ["plugins.chat-lines.a-cast-surpassed-reads-as-the-server-words-it"],
    scenario_a_spell_resisted_reads_as_the_server_words_it => a_spell_resisted_reads_as_the_server_words_it ["plugins.chat-lines.a-spell-resisted-reads-as-the-server-words-it"],
    scenario_a_spell_you_resist_reads_as_the_server_words_it => a_spell_you_resist_reads_as_the_server_words_it ["plugins.chat-lines.a-spell-you-resist-reads-as-the-server-words-it"],
    scenario_a_dispel_on_you_reads_as_the_server_words_it => a_dispel_on_you_reads_as_the_server_words_it ["plugins.chat-lines.a-dispel-on-you-reads-as-the-server-words-it"],
    scenario_a_drain_you_cast_reads_as_the_server_words_it => a_drain_you_cast_reads_as_the_server_words_it ["plugins.chat-lines.a-drain-you-cast-reads-as-the-server-words-it"],
    scenario_a_drain_on_you_reads_as_the_server_words_it => a_drain_on_you_reads_as_the_server_words_it ["plugins.chat-lines.a-drain-on-you-reads-as-the-server-words-it"],
    scenario_a_harm_you_cast_reads_as_the_server_words_it => a_harm_you_cast_reads_as_the_server_words_it ["plugins.chat-lines.a-harm-you-cast-reads-as-the-server-words-it"],
    scenario_a_harm_on_you_reads_as_the_server_words_it => a_harm_on_you_reads_as_the_server_words_it ["plugins.chat-lines.a-harm-on-you-reads-as-the-server-words-it"],
    scenario_a_war_spell_you_land_reads_as_the_server_words_it => a_war_spell_you_land_reads_as_the_server_words_it ["plugins.chat-lines.a-war-spell-you-land-reads-as-the-server-words-it"],
    scenario_a_critical_war_spell_you_land_reads_as_the_server_words_it => a_critical_war_spell_you_land_reads_as_the_server_words_it ["plugins.chat-lines.a-critical-war-spell-you-land-reads-as-the-server-words-it"],
    scenario_a_war_spell_on_you_reads_as_the_server_words_it => a_war_spell_on_you_reads_as_the_server_words_it ["plugins.chat-lines.a-war-spell-on-you-reads-as-the-server-words-it"],
    scenario_spent_components_read_as_the_server_words_them => spent_components_read_as_the_server_words_them ["plugins.chat-lines.spent-components-read-as-the-server-words-them"],
    scenario_a_scroll_read_reads_as_the_server_words_it => a_scroll_read_reads_as_the_server_words_it ["plugins.chat-lines.a-scroll-read-reads-as-the-server-words-it"],
    scenario_a_scroll_too_hard_reads_as_the_server_words_it => a_scroll_too_hard_reads_as_the_server_words_it ["plugins.chat-lines.a-scroll-too-hard-reads-as-the-server-words-it"],
    scenario_a_scroll_already_known_reads_as_the_server_words_it => a_scroll_already_known_reads_as_the_server_words_it ["plugins.chat-lines.a-scroll-already-known-reads-as-the-server-words-it"],
    scenario_an_item_low_on_mana_reads_as_the_server_words_it => an_item_low_on_mana_reads_as_the_server_words_it ["plugins.chat-lines.an-item-low-on-mana-reads-as-the-server-words-it"],
    scenario_an_item_out_of_mana_reads_as_the_server_words_it => an_item_out_of_mana_reads_as_the_server_words_it ["plugins.chat-lines.an-item-out-of-mana-reads-as-the-server-words-it"],
    scenario_a_spell_expired_reads_as_the_server_words_it => a_spell_expired_reads_as_the_server_words_it ["plugins.chat-lines.a-spell-expired-reads-as-the-server-words-it"],
    scenario_an_aetheria_surge_reads_as_the_server_words_it => an_aetheria_surge_reads_as_the_server_words_it ["plugins.chat-lines.an-aetheria-surge-reads-as-the-server-words-it"],
    scenario_a_heal_from_another_reads_as_the_server_words_it => a_heal_from_another_reads_as_the_server_words_it ["plugins.chat-lines.a-heal-from-another-reads-as-the-server-words-it"],
    scenario_a_potion_reads_as_the_server_words_it => a_potion_reads_as_the_server_words_it ["plugins.chat-lines.a-potion-reads-as-the-server-words-it"],
    scenario_periodic_damage_reads_as_the_server_words_it => periodic_damage_reads_as_the_server_words_it ["plugins.chat-lines.periodic-damage-reads-as-the-server-words-it"],
    scenario_periodic_healing_reads_as_the_server_words_it => periodic_healing_reads_as_the_server_words_it ["plugins.chat-lines.periodic-healing-reads-as-the-server-words-it"],
    scenario_a_dirty_fighting_blow_reads_as_the_server_words_it => a_dirty_fighting_blow_reads_as_the_server_words_it ["plugins.chat-lines.a-dirty-fighting-blow-reads-as-the-server-words-it"],
    scenario_a_missile_that_hit_the_ground_reads_as_the_server_words_it => a_missile_that_hit_the_ground_reads_as_the_server_words_it ["plugins.chat-lines.a-missile-that-hit-the-ground-reads-as-the-server-words-it"],
    scenario_a_kit_used_reads_as_the_server_words_it => a_kit_used_reads_as_the_server_words_it ["plugins.chat-lines.a-kit-used-reads-as-the-server-words-it"],
    scenario_a_kit_used_up_reads_as_the_server_words_it => a_kit_used_up_reads_as_the_server_words_it ["plugins.chat-lines.a-kit-used-up-reads-as-the-server-words-it"],
    scenario_a_kit_that_failed_reads_as_the_server_words_it => a_kit_that_failed_reads_as_the_server_words_it ["plugins.chat-lines.a-kit-that-failed-reads-as-the-server-words-it"],
    scenario_a_key_used_reads_as_the_server_words_it => a_key_used_reads_as_the_server_words_it ["plugins.chat-lines.a-key-used-reads-as-the-server-words-it"],
    scenario_a_key_used_up_reads_as_the_server_words_it => a_key_used_up_reads_as_the_server_words_it ["plugins.chat-lines.a-key-used-up-reads-as-the-server-words-it"],
    scenario_a_lock_picked_reads_as_the_server_words_it => a_lock_picked_reads_as_the_server_words_it ["plugins.chat-lines.a-lock-picked-reads-as-the-server-words-it"],
    scenario_a_lock_not_picked_reads_as_the_server_words_it => a_lock_not_picked_reads_as_the_server_words_it ["plugins.chat-lines.a-lock-not-picked-reads-as-the-server-words-it"],
    scenario_a_mana_stone_charging_reads_as_the_server_words_it => a_mana_stone_charging_reads_as_the_server_words_it ["plugins.chat-lines.a-mana-stone-charging-reads-as-the-server-words-it"],
    scenario_a_mana_stone_draining_reads_as_the_server_words_it => a_mana_stone_draining_reads_as_the_server_words_it ["plugins.chat-lines.a-mana-stone-draining-reads-as-the-server-words-it"],
    scenario_a_mana_stone_spent_reads_as_the_server_words_it => a_mana_stone_spent_reads_as_the_server_words_it ["plugins.chat-lines.a-mana-stone-spent-reads-as-the-server-words-it"],
    scenario_a_give_reads_as_the_server_words_it => a_give_reads_as_the_server_words_it ["plugins.chat-lines.a-give-reads-as-the-server-words-it"],
    scenario_a_show_reads_as_the_server_words_it => a_show_reads_as_the_server_words_it ["plugins.chat-lines.a-show-reads-as-the-server-words-it"],
    scenario_a_pet_device_without_charges_reads_as_the_server_words_it => a_pet_device_without_charges_reads_as_the_server_words_it ["plugins.chat-lines.a-pet-device-without-charges-reads-as-the-server-words-it"],
    scenario_an_essence_filled_reads_as_the_server_words_it => an_essence_filled_reads_as_the_server_words_it ["plugins.chat-lines.an-essence-filled-reads-as-the-server-words-it"],
    scenario_an_essence_already_full_reads_as_the_server_words_it => an_essence_already_full_reads_as_the_server_words_it ["plugins.chat-lines.an-essence-already-full-reads-as-the-server-words-it"],
    scenario_arrows_made_read_as_the_server_words_them => arrows_made_read_as_the_server_words_them ["plugins.chat-lines.arrows-made-read-as-the-server-words-them"],
    scenario_arrows_not_made_read_as_the_server_words_them => arrows_not_made_read_as_the_server_words_them ["plugins.chat-lines.arrows-not-made-read-as-the-server-words-them"],
    scenario_herbs_crumbled_read_as_the_server_words_them => herbs_crumbled_read_as_the_server_words_them ["plugins.chat-lines.herbs-crumbled-read-as-the-server-words-them"],
    scenario_an_aetheria_sigil_reads_as_the_server_words_it => an_aetheria_sigil_reads_as_the_server_words_it ["plugins.chat-lines.an-aetheria-sigil-reads-as-the-server-words-it"],
    scenario_a_tinkering_success_reads_as_the_server_words_it => a_tinkering_success_reads_as_the_server_words_it ["plugins.chat-lines.a-tinkering-success-reads-as-the-server-words-it"],
    scenario_a_tinkering_failure_reads_as_the_server_words_it => a_tinkering_failure_reads_as_the_server_words_it ["plugins.chat-lines.a-tinkering-failure-reads-as-the-server-words-it"],
    scenario_your_corpse_place_reads_as_the_server_words_it => your_corpse_place_reads_as_the_server_words_it ["plugins.chat-lines.your-corpse-place-reads-as-the-server-words-it"],
    scenario_a_death_without_loss_reads_as_the_server_words_it => a_death_without_loss_reads_as_the_server_words_it ["plugins.chat-lines.a-death-without-loss-reads-as-the-server-words-it"],
    scenario_a_kill_task_done_reads_as_the_server_words_it => a_kill_task_done_reads_as_the_server_words_it ["plugins.chat-lines.a-kill-task-done-reads-as-the-server-words-it"],
    scenario_a_kill_task_step_reads_as_the_server_words_it => a_kill_task_step_reads_as_the_server_words_it ["plugins.chat-lines.a-kill-task-step-reads-as-the-server-words-it"],
    scenario_a_tell_sent_reads_as_the_server_words_it => a_tell_sent_reads_as_the_server_words_it ["plugins.chat-lines.a-tell-sent-reads-as-the-server-words-it"],
}

/// The listening plugin's id.
const LISTENER: &str = "test.listener";
/// The salvaging skill.
const SALVAGING: u32 = 40;
/// A material, which the client names from the game's data.
const STEEL: u32 = 64;

/// What a plugin hears when the server sends `events`: each line as `<type>|<text>`.
fn heard(events: &[SessionEvent]) -> Vec<String> {
    let mut run = PluginRun::new().with_material_names(&[(STEEL, "Steel")]);
    run.load(Package {
        origin: "listener".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.listener\"\nname = \"Listener\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                b"on('chat.line', function(e) print(e.type .. '|' .. e.text) end)\n".to_vec(),
            ),
        ]
        .into(),
    });
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    run.server_says(events);
    run.server_says(&[]);
    run.advance(0.2);
    run.console(LISTENER)
}

/// Asserts that a plugin hears exactly `lines` when the server sends `events`, and notes `id`.
fn assert_heard(events: &[SessionEvent], lines: &[&str], id: &'static str) {
    assert_eq!(heard(events), lines, "{id}");
    note_asserted(id);
}

/// `Communication_WeenieError` (0x028A) with `code`.
fn error(code: u32) -> SessionEvent {
    ui_event(&CommunicationWeenieError { error_type: code })
}

/// `Communication_WeenieErrorWithString` (0x028B) with `code` and the server's `text`.
fn error_naming(code: u32, text: &str) -> SessionEvent {
    ui_event(&CommunicationWeenieErrorWithString {
        error_type: code,
        text: text.into(),
    })
}

/// `Communication_TextboxString` (0xF7E0): the server's `text`, of type `ty`.
fn says(ty: u32, text: &str) -> SessionEvent {
    ui_event(&CommunicationTextboxString {
        text: text.into(),
        text_type: ty,
    })
}

/// `Communication_TransientString` (0x02EB): the server's `text`.
fn transient(text: &str) -> SessionEvent {
    ui_event(&CommunicationTransientString { text: text.into() })
}

/// What a plugin hears when it casts a creature spell at `target`, the character holding a wand
/// beside a drudge: each line as `<type>|<text>`; and the casts the client sent.
fn heard_casting_at(target: u32) -> (Vec<String>, Vec<String>) {
    let mut run = PluginRun::new().with_creature_spells(&[(3001, "Fire Vulnerability Other I")]);
    run.load(Package {
        origin: "caster".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.listener\"\nname = \"Listener\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                "local fight = require('dereth.combat')
on('chat.line', function(e) print(e.type .. '|' .. e.text) end)
commands.add('cast', 'casts at the drudge', function()
  task.spawn(function()
    fight.ready_magic({ purpose = 'support' })
    pawait(magic.cast(3001, TARGET))
  end)
end)
"
                .replace("TARGET", &target.to_string())
                .into_bytes(),
            ),
        ]
        .into(),
    });
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: 0x8000_00B0,
                name: "Wand".into(),
                obj_type: item_type::CASTER,
                container: Some(SCRIPTED_PLAYER),
                locations: Some(loc::HELD),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: 0x8000_0080,
                name: "Drudge".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::ATTACKABLE,
                place: Some((42.21, 33.81)),
                ..ScriptedObject::default()
            },
        ],
    );
    run.casts_land(true);
    run.advance(0.5);
    run.type_line("/cast");
    run.advance(10.0);
    let casts = run
        .sent()
        .into_iter()
        .filter(|s| s.starts_with("cast "))
        .collect();
    (run.console(LISTENER), casts)
}

/// The drudge and the wand a cast is aimed at, in [`whose_lines`].
const DRUDGE: u32 = 0x8000_0080;
const WAND: u32 = 0x8000_00B0;

/// The lines a plugin hears, each as `<type>|<text>|<whose>`, `whose` being `own` for a line
/// naming the plugin's own cast, `none` for one naming no action and `other` for one naming
/// another: when the plugin casts a creature spell at `target` (the character holding a wand
/// beside a drudge), then, once that cast is over, when the player casts it from the spell bar at
/// the same target.
fn whose_lines(target: u32) -> Vec<String> {
    let mut run = PluginRun::new().with_creature_spells(&[(3001, "Fire Vulnerability Other I")]);
    run.load(Package {
        origin: "caster".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.listener\"\nname = \"Listener\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                "local fight = require('dereth.combat')
local cast
on('chat.line', function(e)
  local whose = e.action == nil and 'none' or (e.action == cast and 'own' or 'other')
  print(e.type .. '|' .. e.text .. '|' .. whose)
end)
commands.add('cast', 'casts at the target', function()
  task.spawn(function()
    fight.ready_magic({ purpose = 'support' })
    local p = magic.cast(3001, TARGET)
    cast = p.id
    pawait(p)
  end)
end)
"
                .replace("TARGET", &target.to_string())
                .into_bytes(),
            ),
        ]
        .into(),
    });
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: WAND,
                name: "Wand".into(),
                obj_type: item_type::CASTER,
                container: Some(SCRIPTED_PLAYER),
                locations: Some(loc::HELD),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: DRUDGE,
                name: "Drudge".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::ATTACKABLE,
                place: Some((42.21, 33.81)),
                ..ScriptedObject::default()
            },
        ],
    );
    run.casts_land(true);
    run.advance(0.5);
    run.type_line("/cast");
    run.advance(10.0);
    run.select(target);
    run.player_casts(3001);
    run.advance(10.0);
    run.console(LISTENER)
}

/// The Casting line the client prints as it starts a plugin's cast at a creature reaches the
/// plugin naming that cast, the frame after the cast is sent; the same line for the player's cast
/// from the spell bar names no action.
///
/// Behaviour: plugins.chat.a-line-the-client-prints-for-a-plugins-action-names-the-action
#[test]
fn a_plugins_casting_line_names_its_cast_and_the_spell_bars_names_none() {
    assert_eq!(
        whose_lines(DRUDGE),
        [
            "26|Casting Fire Vulnerability Other I|own",
            "26|Casting Fire Vulnerability Other I|none",
        ]
    );
}

/// The client's refusal of a plugin's creature spell aimed at an item reaches the plugin naming
/// that cast, as its Casting line would; the same refusal of the player's cast names no action.
///
/// Behaviour: plugins.chat.a-line-the-client-prints-for-a-plugins-action-names-the-action
#[test]
fn a_plugins_cast_refused_by_the_client_names_its_cast_and_the_spell_bars_names_none() {
    assert_eq!(
        whose_lines(WAND),
        [
            "26|This spell cannot be cast on Wand|own",
            "26|This spell cannot be cast on Wand|none",
        ]
    );
}

/// A plugin that hears each line as `<type>|<text>|<whose>` (`own` for a line naming its last
/// action, `none` for one naming none, `other` for one naming another) and acts on its commands:
/// `/ready` takes the character into magic, `/cast` casts a creature spell at the drudge, `/move`
/// moves the token into the pack, `/fight` takes the character into combat.
const ACTS: &str = "local fight = require('dereth.combat')
local mine
on('chat.line', function(e)
  local whose = e.action == nil and 'none' or (e.action == mine and 'own' or 'other')
  print(e.type .. '|' .. e.text .. '|' .. whose)
end)
commands.add('ready', 'readies magic', function()
  task.spawn(function() fight.ready_magic({ purpose = 'support' }) end)
end)
commands.add('cast', 'casts at the drudge', function() mine = magic.cast(3001, DRUDGE).id end)
commands.add('move', 'moves the token', function() mine = items.move(TOKEN, PACK).id end)
commands.add('fight', 'into combat', function() mine = combat.set_mode('combat').id end)
";

/// The token and the pack [`ACTS`] moves it into.
const TOKEN: u32 = 0x8000_00C0;
const PACK: u32 = 0x8000_00C1;

/// A run with [`ACTS`] loaded, the character carrying a wand, a token and a pack beside a drudge.
fn acting_run() -> PluginRun {
    acting_run_holding("Wand", item_type::CASTER, false)
}

/// [`acting_run`], with `name` of type `obj_type` in place of the wand, which the character holds
/// in its hand when `in_hand`.
fn acting_run_holding(name: &str, obj_type: u32, in_hand: bool) -> PluginRun {
    let mut run = PluginRun::new().with_creature_spells(&[(3001, "Fire Vulnerability Other I")]);
    run.load(Package {
        origin: "acts".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.listener\"\nname = \"Listener\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                ACTS.replace("DRUDGE", &DRUDGE.to_string())
                    .replace("TOKEN", &TOKEN.to_string())
                    .replace("PACK", &PACK.to_string())
                    .into_bytes(),
            ),
        ]
        .into(),
    });
    let held = |id: u32, name: &str, obj_type: u32| ScriptedObject {
        id,
        name: name.into(),
        obj_type,
        container: Some(SCRIPTED_PLAYER),
        ..ScriptedObject::default()
    };
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                locations: Some(loc::HELD),
                worn: in_hand,
                ..held(WAND, name, obj_type)
            },
            held(TOKEN, "Token", item_type::MISC),
            held(PACK, "Pack", item_type::CONTAINER),
            ScriptedObject {
                id: DRUDGE,
                name: "Drudge".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::ATTACKABLE,
                place: Some((42.21, 33.81)),
                ..ScriptedObject::default()
            },
        ],
    );
    run.casts_land(true);
    run.advance(0.5);
    run
}

/// The player's own cast from the spell bar, carried out in the frame a plugin's cast goes out
/// (after it, at the drudge the plugin's cast selected), prints its Casting line naming no
/// action; the plugin's cast's Casting line names that cast.
///
/// Behaviour: plugins.chat.a-line-the-client-prints-for-a-plugins-action-names-the-action
#[test]
fn the_players_line_in_the_frame_a_plugins_action_goes_out_names_none() {
    let mut run = acting_run();
    run.type_line("/ready");
    run.advance(10.0);
    let before = run.console(LISTENER).len();
    run.player_asks_next_frame(dereth_client_contract::UiRequest::CastSpell { spell_id: 3001 });
    run.type_line("/cast");
    run.advance(10.0);
    assert_eq!(
        run.console(LISTENER)[before..],
        [
            "26|Casting Fire Vulnerability Other I|own",
            "26|Casting Fire Vulnerability Other I|none",
        ]
    );
}

/// The server's refusal of a plugin's move names the move: the client ties it to the request
/// that took its item lock. The same refusal of the player's own move names no action.
///
/// Behaviour: plugins.chat.a-line-the-client-prints-for-a-plugins-action-names-the-action
#[test]
fn the_servers_refusal_of_a_plugins_move_names_the_move_and_the_players_names_none() {
    use dereth_client_contract::view::InventoryIntent;
    use dereth_protocol::objects::CharacterServerSaysAttemptFailed;
    let refused = ui_event(&CharacterServerSaysAttemptFailed {
        object: ObjectId(TOKEN),
        reason: 0,
    });
    let mut run = acting_run();
    run.type_line("/move");
    run.server_says(std::slice::from_ref(&refused));
    run.advance(1.0);
    run.player_asks_next_frame(dereth_client_contract::UiRequest::Inventory(
        InventoryIntent::PutInContainer {
            item: ObjectId(TOKEN),
            container: ObjectId(PACK),
            place: 0,
        },
    ));
    run.frame();
    run.server_says(&[refused]);
    run.advance(1.0);
    assert_eq!(
        run.console(LISTENER),
        [
            "26|The Token can't be put in the container|own",
            "26|The Token can't be put in the container|none",
        ]
    );
}

/// The client's refusal to take the character into combat while it holds a torch names a
/// plugin's change of stance, which the client carries out later in the frame it goes out; the
/// same refusal of the player's own toggle names no action.
///
/// Behaviour: plugins.chat.a-line-the-client-prints-for-a-plugins-action-names-the-action
#[test]
fn the_refusal_of_a_plugins_stance_change_names_it_and_the_players_names_none() {
    let mut run = acting_run_holding("Torch", item_type::MISC, true);
    run.type_line("/fight");
    run.advance(1.0);
    run.player_asks_next_frame(dereth_client_contract::UiRequest::ToggleCombatMode);
    run.advance(1.0);
    assert_eq!(
        run.console(LISTENER),
        [
            "26|You can't enter combat mode while wielding the Torch|own",
            "26|You can't enter combat mode while wielding the Torch|none",
        ]
    );
}

/// A drudge's blow of `kind` on the character's upper leg, for `damage` points and a third of
/// his health (`Combat_HandleDefenderNotificationEvent` 0x01B2).
fn hit_you(kind: u32, damage: u32) -> SessionEvent {
    ui_event(&DefenderNotification {
        attacker_name: "Drudge Skulker".into(),
        damage_type: kind,
        percent: 0.3,
        damage,
        damage_location: 6,
        ..DefenderNotification::default()
    })
}

/// The server turns an action down because the character is still busy (`Communication_WeenieError`
/// 0x028A, 0x001D).
fn a_refusal_while_busy_reads_youre_too_busy() {
    assert_heard(
        &[error(0x001D)],
        &["26|You're too busy!"],
        "plugins.chat-lines.a-refusal-while-busy-reads-youre-too-busy",
    );
}

/// The server refuses a cast for its components (`Communication_WeenieError` 0x028A, 0x0400).
fn a_spell_without_its_components_reads_you_dont_have_all_the_components() {
    assert_heard(
        &[error(0x0400)],
        &["26|You don't have all the components for this spell."],
        "plugins.chat-lines.a-spell-without-its-components-reads-you-dont-have-all-the-components",
    );
}

/// The server refuses a cast for its mana (`Communication_WeenieError` 0x028A, 0x0401).
fn a_spell_without_the_mana_reads_you_dont_have_enough_mana() {
    assert_heard(
        &[error(0x0401)],
        &["26|You don't have enough Mana to cast this spell."],
        "plugins.chat-lines.a-spell-without-the-mana-reads-you-dont-have-enough-mana",
    );
}

/// The server says a cast fizzled (`Communication_WeenieError` 0x028A, 0x0402).
fn a_fizzled_spell_reads_your_spell_fizzled() {
    assert_heard(
        &[error(0x0402)],
        &["7|Your spell fizzled."],
        "plugins.chat-lines.a-fizzled-spell-reads-your-spell-fizzled",
    );
}

/// The server says the one given to takes no gifts (`Communication_WeenieErrorWithString` 0x028B,
/// 0x03EF).
fn a_gift_turned_down_reads_who_is_not_accepting_gifts() {
    assert_heard(
        &[error_naming(0x03EF, "Town Crier")],
        &["0|Town Crier is not accepting gifts right now."],
        "plugins.chat-lines.a-gift-turned-down-reads-who-is-not-accepting-gifts",
    );
}

/// The server says the one given to is too busy (`Communication_WeenieErrorWithString` 0x028B,
/// 0x001E).
fn a_gift_to_someone_busy_reads_who_is_too_busy_to_accept_it() {
    assert_heard(
        &[error_naming(0x001E, "Town Crier")],
        &["0|Town Crier is too busy to accept gifts right now."],
        "plugins.chat-lines.a-gift-to-someone-busy-reads-who-is-too-busy-to-accept-it",
    );
}

/// The server says the one given to cowers (`Communication_WeenieErrorWithString` 0x028B, 0x058A).
fn a_gift_to_a_frightened_creature_reads_who_cowers_from_you() {
    assert_heard(
        &[error_naming(0x058A, "Town Crier")],
        &["0|Town Crier cowers from you!"],
        "plugins.chat-lines.a-gift-to-a-frightened-creature-reads-who-cowers-from-you",
    );
}

/// The server says the one healed is unhurt (`Communication_WeenieErrorWithString` 0x028B, 0x04FF).
fn a_heal_on_someone_unhurt_reads_who_is_already_at_full_health() {
    assert_heard(
        &[error_naming(0x04FF, "Tester")],
        &["26|Tester is already at full health!"],
        "plugins.chat-lines.a-heal-on-someone-unhurt-reads-who-is-already-at-full-health",
    );
}

/// The server refuses a salvage with a tool not the character's (`Communication_WeenieError`
/// 0x028A, 0x04BD).
fn salvaging_with_someone_elses_tool_reads_you_do_not_own_that_salvage_tool() {
    assert_heard(
        &[error(0x04BD)],
        &["0|You do not own that salvage tool!"],
        "plugins.chat-lines.salvaging-with-someone-elses-tool-reads-you-do-not-own-that-salvage-tool",
    );
}

/// The server refuses a salvage with something that is no tool (`Communication_WeenieError` 0x028A,
/// 0x052A).
fn salvaging_with_something_else_reads_that_is_not_a_salvaging_tool() {
    assert_heard(
        &[error(0x052A)],
        &["26|That is not a salvaging tool."],
        "plugins.chat-lines.salvaging-with-something-else-reads-that-is-not-a-salvaging-tool",
    );
}

/// The server refuses one item of a salvage (`Communication_WeenieErrorWithString` 0x028B, 0x04BF).
fn salvaging_an_unsuitable_item_reads_which_was_not_suitable() {
    assert_heard(
        &[error_naming(0x04BF, "Robe")],
        &["26|The Robe was not suitable for salvaging."],
        "plugins.chat-lines.salvaging-an-unsuitable-item-reads-which-was-not-suitable",
    );
}

/// The server refuses a salvage's whole list (`Communication_WeenieError` 0x028A, 0x04C2).
fn salvaging_an_invalid_list_reads_the_list_is_invalid() {
    assert_heard(
        &[error(0x04C2)],
        &["0|The list of items you are attempting to salvage is invalid."],
        "plugins.chat-lines.salvaging-an-invalid-list-reads-the-list-is-invalid",
    );
}

/// The server refuses to salvage what is in a trade (`Communication_WeenieError` 0x028A, 0x04C3).
fn salvaging_items_being_traded_reads_you_cannot_salvage_them() {
    assert_heard(
        &[error(0x04C3)],
        &["0|You cannot salvage items that you are trading!"],
        "plugins.chat-lines.salvaging-items-being-traded-reads-you-cannot-salvage-them",
    );
}

/// The server refuses an action soon after a player killer fight (`Communication_WeenieError`
/// 0x028A, 0x04CC).
fn an_action_soon_after_a_player_killer_battle_reads_too_recently() {
    assert_heard(
        &[error(0x04CC)],
        &["7|You have been involved in a player killer battle too recently to do that!"],
        "plugins.chat-lines.an-action-soon-after-a-player-killer-battle-reads-too-recently",
    );
}

/// The server says a creature's spell could not land on the character
/// (`Communication_WeenieErrorWithString` 0x028B, 0x04FB).
fn a_spell_cast_on_you_that_cannot_land_reads_you_are_an_invalid_target() {
    assert_heard(
        &[error_naming(0x04FB, "Ruschk Draktehn")],
        &["7|You are an invalid target for the spell of Ruschk Draktehn."],
        "plugins.chat-lines.a-spell-cast-on-you-that-cannot-land-reads-you-are-an-invalid-target",
    );
}

/// The server says a creature's item spell found nothing on the character
/// (`Communication_WeenieErrorWithString` 0x028B, 0x050A).
fn a_spell_cast_on_you_with_nothing_to_land_on_reads_no_appropriate_targets() {
    assert_heard(
        &[error_naming(0x050A, "Mu-miyah Sentinel")],
        &["7|You have no appropriate targets equipped for Mu-miyah Sentinel's spell."],
        "plugins.chat-lines.a-spell-cast-on-you-with-nothing-to-land-on-reads-no-appropriate-targets",
    );
}

/// The server says a door is locked (`Communication_TransientString` 0x02EB); the client prints the
/// server's words as an error line.
fn a_locked_door_reads_the_door_is_locked() {
    assert_heard(
        &[transient("The door is locked!")],
        &["26|The door is locked!"],
        "plugins.chat-lines.a-locked-door-reads-the-door-is-locked",
    );
}

/// A blow the character lands (`Combat_HandleAttackerNotificationEvent` 0x01B1).
fn your_blow_reads_you_hit_it_for_its_points_of_damage() {
    assert_heard(
        &[ui_event(&AttackerNotification {
            defender_name: "Drudge Skulker".into(),
            damage_type: damage_type::SLASH,
            percent: 0.3,
            damage: 10,
            ..AttackerNotification::default()
        })],
        &["22|You slash Drudge Skulker for 10 points of slashing damage!"],
        "plugins.chat-lines.your-blow-reads-you-hit-it-for-its-points-of-damage",
    );
}

/// A critical blow the character lands (`Combat_HandleAttackerNotificationEvent` 0x01B1, critical):
/// two spaces after the prefix.
fn your_critical_blow_starts_critical_hit_and_two_spaces() {
    assert_heard(
        &[ui_event(&AttackerNotification {
            defender_name: "Drudge Skulker".into(),
            damage_type: damage_type::FIRE,
            percent: 0.6,
            damage: 88,
            critical: 1,
            ..AttackerNotification::default()
        })],
        &["22|Critical hit!  You incinerate Drudge Skulker for 88 points of fire damage!"],
        "plugins.chat-lines.your-critical-blow-starts-critical-hit-and-two-spaces",
    );
}

/// A blow with overpower, a sneak attack and recklessness (`Combat_HandleAttackerNotificationEvent`
/// 0x01B1, its conditions).
fn your_blows_conditions_lead_the_line_in_order() {
    assert_heard(
        &[ui_event(&AttackerNotification { defender_name: "Drudge Skulker".into(), damage_type: damage_type::BLUDGEON, percent: 0.3, damage: 54, attack_conditions: 0x0E, ..AttackerNotification::default() })],
        &["22|Overpower! Sneak Attack! Recklessness! You smash Drudge Skulker for 54 points of bludgeoning damage!"],
        "plugins.chat-lines.your-blows-conditions-lead-the-line-in-order",
    );
}

/// A blow on the character, one of each element (`Combat_HandleDefenderNotificationEvent` 0x01B2):
/// the element words are the client's own.
fn a_blow_on_you_names_the_body_part_and_the_element() {
    assert_heard(
        &[
            hit_you(damage_type::SLASH, 6),
            hit_you(damage_type::PIERCE, 6),
            hit_you(damage_type::BLUDGEON, 6),
            hit_you(damage_type::COLD, 6),
            hit_you(damage_type::FIRE, 6),
            hit_you(damage_type::ACID, 6),
            hit_you(damage_type::ELECTRIC, 6),
            hit_you(damage_type::NETHER, 6),
        ],
        &[
            "21|Drudge Skulker slashes your upper leg for 6 points of slashing damage!",
            "21|Drudge Skulker impales your upper leg for 6 points of piercing damage!",
            "21|Drudge Skulker smashes your upper leg for 6 points of bludgeoning damage!",
            "21|Drudge Skulker frosts your upper leg for 6 points of cold damage!",
            "21|Drudge Skulker burns your upper leg for 6 points of fire damage!",
            "21|Drudge Skulker corrodes your upper leg for 6 points of acid damage!",
            "21|Drudge Skulker jolts your upper leg for 6 points of electrical damage!",
            "21|Drudge Skulker withers your upper leg for 6 points of nether damage!",
        ],
        "plugins.chat-lines.a-blow-on-you-names-the-body-part-and-the-element",
    );
}

/// A critical blow on the character (`Combat_HandleDefenderNotificationEvent` 0x01B2, critical):
/// one space after the prefix.
fn a_critical_blow_on_you_starts_critical_hit_and_one_space() {
    assert_heard(
        &[ui_event(&DefenderNotification {
            attacker_name: "Olthoi Swarm Nymph".into(),
            damage_type: damage_type::PIERCE,
            percent: 0.05,
            damage: 21,
            damage_location: 0,
            critical: 1,
            ..DefenderNotification::default()
        })],
        &["21|Critical hit! Olthoi Swarm Nymph nicks your head for 21 points of piercing damage!"],
        "plugins.chat-lines.a-critical-blow-on-you-starts-critical-hit-and-one-space",
    );
}

/// The target evades the character's attack (`Combat_HandleEvasionAttackerNotificationEvent`
/// 0x01B3).
fn an_attack_evaded_reads_it_evaded_your_attack() {
    assert_heard(
        &[ui_event(&EvasionAttackerNotification {
            defender_name: "Drudge Skulker".into(),
        })],
        &["22|Drudge Skulker evaded your attack."],
        "plugins.chat-lines.an-attack-evaded-reads-it-evaded-your-attack",
    );
}

/// The character evades an attack (`Combat_HandleEvasionDefenderNotificationEvent` 0x01B4).
fn an_attack_you_evade_reads_you_evaded_it() {
    assert_heard(
        &[ui_event(&EvasionDefenderNotification {
            attacker_name: "Olthoi Grub".into(),
        })],
        &["21|You evaded Olthoi Grub!"],
        "plugins.chat-lines.an-attack-you-evade-reads-you-evaded-it",
    );
}

/// The server tells the killer of a death (`Combat_HandleVictimNotificationEventOther` 0x01AD): its
/// words, as a broadcast line.
fn a_kill_reads_the_servers_death_message() {
    assert_heard(
        &[ui_event(&VictimNotificationOther {
            message: "Tusker Guard is incinerated by your assault!".into(),
        })],
        &["0|Tusker Guard is incinerated by your assault!"],
        "plugins.chat-lines.a-kill-reads-the-servers-death-message",
    );
}

/// The server reports a salvage (`Inventory_SalvageOperationsResultData` 0x02B4): the client words
/// it from the results.
fn a_salvage_reads_what_you_obtain_using_your_knowledge() {
    assert_heard(
        &[ui_event(&SalvageResultMessage {
            skill_used: SALVAGING,
            not_salvagable: Vec::new(),
            results: vec![SalvageResult {
                material: STEEL,
                workmanship: 7.0,
                units: 100,
            }],
            aug_bonus: 0,
        })],
        &["0|You obtain 100 Steel (ws 7.00) using your knowledge of Salvaging."],
        "plugins.chat-lines.a-salvage-reads-what-you-obtain-using-your-knowledge",
    );
}

/// A cast at a creature starts (here a plugin's, carried out as the spell bar's): the client's own
/// line, before anything is sent.
fn a_cast_at_a_creature_reads_casting_and_the_spell() {
    let (heard, casts) = heard_casting_at(0x8000_0080);
    assert_eq!(
        heard,
        ["26|Casting Fire Vulnerability Other I"],
        "{casts:?}"
    );
    assert_eq!(casts, ["cast 3001 0x80000080"]);
    note_asserted("plugins.chat-lines.a-cast-at-a-creature-reads-casting-and-the-spell");
}

/// A creature spell aimed at an item (here a plugin's, carried out as the spell bar's): the client
/// refuses it itself and sends nothing.
fn a_cast_at_the_wrong_kind_of_target_reads_this_spell_cannot_be_cast_on_it() {
    let (heard, casts) = heard_casting_at(0x8000_00B0);
    assert_eq!(heard, ["26|This spell cannot be cast on Wand"], "{casts:?}");
    assert!(casts.is_empty(), "{casts:?}");
    note_asserted("plugins.chat-lines.a-cast-at-the-wrong-kind-of-target-reads-this-spell-cannot-be-cast-on-it");
}

/// The character's own spell words (`Communication_HearSpeech` 0x02BB, spellcasting, from the
/// character).
fn your_own_spell_words_read_you_say() {
    assert_heard(
        &[ui_event(&CommunicationHearSpeech {
            message: "Puish Zharil".into(),
            sender_name: "Tester".into(),
            sender_id: ObjectId(SCRIPTED_PLAYER),
            text_type: 17,
        })],
        &["17|You say, \"Puish Zharil\""],
        "plugins.chat-lines.your-own-spell-words-read-you-say",
    );
}

/// Another character speaks (`Communication_HearSpeech` 0x02BB, speech): the name is a link.
fn another_speaker_reads_a_name_link_and_says() {
    assert_heard(
        &[ui_event(&CommunicationHearSpeech {
            message: "hi".into(),
            sender_name: "Bob".into(),
            sender_id: ObjectId(0x5000_0002),
            text_type: 2,
        })],
        &["2|<Tell:IIDString:1342177282:Bob>Bob<\\Tell> says, \"hi\""],
        "plugins.chat-lines.another-speaker-reads-a-name-link-and-says",
    );
}

/// A tell to the character (`Communication_HearDirectSpeech` 0x02BD).
fn a_tell_to_you_reads_a_name_link_and_tells_you() {
    assert_heard(
        &[ui_event(&CommunicationHearDirectSpeech {
            message: "!buy 2".into(),
            sender_name: "Alice".into(),
            sender_id: ObjectId(0x5000_0003),
            target_id: ObjectId(SCRIPTED_PLAYER),
            text_type: 3,
            secret_flags: 0,
        })],
        &["3|<Tell:IIDString:1342177283:Alice>Alice<\\Tell> tells you, \"!buy 2\""],
        "plugins.chat-lines.a-tell-to-you-reads-a-name-link-and-tells-you",
    );
}

/// A fellow speaks to the fellowship (`Communication_ChannelBroadcast` 0x0147, the fellowship
/// channel).
fn a_fellowship_line_reads_fellowship_and_a_name_link() {
    assert_heard(
        &[ui_event(&CommunicationChannelBroadcastRecv {
            channel: 0x800,
            sender_name: "Bob".into(),
            message: "pull".into(),
        })],
        &["19|[Fellowship] <Tell:IIDString:0:Bob>Bob<\\Tell> says, \"pull\""],
        "plugins.chat-lines.a-fellowship-line-reads-fellowship-and-a-name-link",
    );
}

/// A server line that ends in a line break, as an ACE-style server sends most
/// (`Communication_TextboxString` 0xF7E0), and a line break inside one: the ends are trimmed as the
/// chat window trims them, the inside kept.
fn a_lines_breaks_at_either_end_are_not_part_of_it() {
    assert_heard(
        &[
            says(7, "The scroll is destroyed.\n"),
            says(
                0,
                "The Door has been unlocked.\nYour key has 9 uses left.\n",
            ),
        ],
        &[
            "7|The scroll is destroyed.",
            "0|The Door has been unlocked.\nYour key has 9 uses left.",
        ],
        "plugins.chat-lines.a-lines-breaks-at-either-end-are-not-part-of-it",
    );
}

/// The character's spell lands on himself (`Communication_TextboxString` 0xF7E0, type 7): printed
/// as the server words it.
fn a_cast_on_yourself_reads_as_the_server_words_it() {
    assert_heard(
        &[says(7, "You cast Surge of Protection on yourself")],
        &["7|You cast Surge of Protection on yourself"],
        "plugins.chat-lines.a-cast-on-yourself-reads-as-the-server-words-it",
    );
}

/// The character's spell refreshes the same spell (`Communication_TextboxString` 0xF7E0, type 7):
/// printed as the server words it.
fn a_cast_refreshing_its_own_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "You cast Surge of Regeneration on yourself, refreshing Surge of Regeneration",
        )],
        &["7|You cast Surge of Regeneration on yourself, refreshing Surge of Regeneration"],
        "plugins.chat-lines.a-cast-refreshing-its-own-reads-as-the-server-words-it",
    );
}

/// The character's spell lands on a creature (`Communication_TextboxString` 0xF7E0, type 7):
/// printed as the server words it.
fn a_cast_on_a_creature_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "You cast Bludgeoning Vulnerability Other VI on Granite Golem",
        )],
        &["7|You cast Bludgeoning Vulnerability Other VI on Granite Golem"],
        "plugins.chat-lines.a-cast-on-a-creature-reads-as-the-server-words-it",
    );
}

/// A creature's spell on the character is outdone by one he has (`Communication_TextboxString`
/// 0xF7E0, type 7): printed as the server words it.
fn a_cast_surpassed_reads_as_the_server_words_it() {
    assert_heard(
        &[says(7, "Drudge Sorcerer cast Might of the Lugians on you, but it is surpassed by Incantation of Strength Self")],
        &["7|Drudge Sorcerer cast Might of the Lugians on you, but it is surpassed by Incantation of Strength Self"],
        "plugins.chat-lines.a-cast-surpassed-reads-as-the-server-words-it",
    );
}

/// A creature resists the character's spell (`Communication_TextboxString` 0xF7E0, type 7): printed
/// as the server words it.
fn a_spell_resisted_reads_as_the_server_words_it() {
    assert_heard(
        &[says(7, "Granite Golem resists your spell")],
        &["7|Granite Golem resists your spell"],
        "plugins.chat-lines.a-spell-resisted-reads-as-the-server-words-it",
    );
}

/// The character resists a creature's spell (`Communication_TextboxString` 0xF7E0, type 7): printed
/// as the server words it.
fn a_spell_you_resist_reads_as_the_server_words_it() {
    assert_heard(
        &[says(7, "You resist the spell cast by Fire Wisp")],
        &["7|You resist the spell cast by Fire Wisp"],
        "plugins.chat-lines.a-spell-you-resist-reads-as-the-server-words-it",
    );
}

/// A creature dispels the character's spells (the name keeps its curly apostrophe)
/// (`Communication_TextboxString` 0xF7E0, type 7): printed as the server words it.
fn a_dispel_on_you_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "Shadow Vortex casts Nullify All Magic Other on you and dispels: Blackmoor’s Favor.",
        )],
        &["7|Shadow Vortex casts Nullify All Magic Other on you and dispels: Blackmoor’s Favor."],
        "plugins.chat-lines.a-dispel-on-you-reads-as-the-server-words-it",
    );
}

/// The character's drain spell lands (`Communication_TextboxString` 0xF7E0, type 7): printed as the
/// server words it.
fn a_drain_you_cast_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "You gain 60 points of health due to casting Drain Health Other I on Olthoi Warrior",
        )],
        &["7|You gain 60 points of health due to casting Drain Health Other I on Olthoi Warrior"],
        "plugins.chat-lines.a-drain-you-cast-reads-as-the-server-words-it",
    );
}

/// A creature's drain lands on the character (`Communication_TextboxString` 0xF7E0, type 7):
/// printed as the server words it.
fn a_drain_on_you_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "You lose 93 points of health due to Panumbris Shadow casting Vitality Siphon on you",
        )],
        &["7|You lose 93 points of health due to Panumbris Shadow casting Vitality Siphon on you"],
        "plugins.chat-lines.a-drain-on-you-reads-as-the-server-words-it",
    );
}

/// The character's harm spell lands (`Communication_TextboxString` 0xF7E0, type 7): printed as the
/// server words it.
fn a_harm_you_cast_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "With Harm Other I you drain 8 points of health from Drudge Skulker.",
        )],
        &["7|With Harm Other I you drain 8 points of health from Drudge Skulker."],
        "plugins.chat-lines.a-harm-you-cast-reads-as-the-server-words-it",
    );
}

/// A creature's harm spell lands on the character (`Communication_TextboxString` 0xF7E0, type 7):
/// printed as the server words it.
fn a_harm_on_you_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "Panumbris Shadow casts Heart Rend and drains 26 points of your health.",
        )],
        &["7|Panumbris Shadow casts Heart Rend and drains 26 points of your health."],
        "plugins.chat-lines.a-harm-on-you-reads-as-the-server-words-it",
    );
}

/// The character's war spell hits (`Communication_TextboxString` 0xF7E0, type 7): printed as the
/// server words it.
fn a_war_spell_you_land_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "You bash Olthoi Slasher for 405 points with Crushing Shame.",
        )],
        &["7|You bash Olthoi Slasher for 405 points with Crushing Shame."],
        "plugins.chat-lines.a-war-spell-you-land-reads-as-the-server-words-it",
    );
}

/// The character's war spell hits critically (one space after the prefix, the server's own)
/// (`Communication_TextboxString` 0xF7E0, type 7): printed as the server words it.
fn a_critical_war_spell_you_land_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "Critical hit! You stab Swarm Demon for 920 points with Incantation of Force Bolt.",
        )],
        &["7|Critical hit! You stab Swarm Demon for 920 points with Incantation of Force Bolt."],
        "plugins.chat-lines.a-critical-war-spell-you-land-reads-as-the-server-words-it",
    );
}

/// A creature's war spell hits the character (`Communication_TextboxString` 0xF7E0, type 7):
/// printed as the server words it.
fn a_war_spell_on_you_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "Shivering Pillar numbs you for 18 points with Sudden Frost.",
        )],
        &["7|Shivering Pillar numbs you for 18 points with Sudden Frost."],
        "plugins.chat-lines.a-war-spell-on-you-reads-as-the-server-words-it",
    );
}

/// A cast spends its components (`Communication_TextboxString` 0xF7E0, type 7): printed as the
/// server words it.
fn spent_components_read_as_the_server_words_them() {
    assert_heard(
        &[says(
            7,
            "The spell consumed the following components: Prismatic Taper",
        )],
        &["7|The spell consumed the following components: Prismatic Taper"],
        "plugins.chat-lines.spent-components-read-as-the-server-words-them",
    );
}

/// A scroll read is used up (`Communication_TextboxString` 0xF7E0, type 7): printed as the server
/// words it.
fn a_scroll_read_reads_as_the_server_words_it() {
    assert_heard(
        &[says(7, "The scroll is destroyed.")],
        &["7|The scroll is destroyed."],
        "plugins.chat-lines.a-scroll-read-reads-as-the-server-words-it",
    );
}

/// A scroll is beyond the character's skill (`Communication_TextboxString` 0xF7E0, type 7): printed
/// as the server words it.
fn a_scroll_too_hard_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "You are not skilled enough in Creature Enchantment to learn this spell.",
        )],
        &["7|You are not skilled enough in Creature Enchantment to learn this spell."],
        "plugins.chat-lines.a-scroll-too-hard-reads-as-the-server-words-it",
    );
}

/// A scroll the character already knows (`Communication_TextboxString` 0xF7E0, type 0): printed as
/// the server words it.
fn a_scroll_already_known_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "You already know that spell!")],
        &["0|You already know that spell!"],
        "plugins.chat-lines.a-scroll-already-known-reads-as-the-server-words-it",
    );
}

/// A worn item runs low on mana (`Communication_TextboxString` 0xF7E0, type 7): printed as the
/// server words it.
fn an_item_low_on_mana_reads_as_the_server_words_it() {
    assert_heard(
        &[says(7, "Your Lorica Helm is low on Mana.")],
        &["7|Your Lorica Helm is low on Mana."],
        "plugins.chat-lines.an-item-low-on-mana-reads-as-the-server-words-it",
    );
}

/// A worn item runs out of mana (`Communication_TextboxString` 0xF7E0, type 7): printed as the
/// server words it.
fn an_item_out_of_mana_reads_as_the_server_words_it() {
    assert_heard(
        &[says(7, "Your Ring is out of Mana.")],
        &["7|Your Ring is out of Mana."],
        "plugins.chat-lines.an-item-out-of-mana-reads-as-the-server-words-it",
    );
}

/// A spell on an item runs out (`Communication_TextboxString` 0xF7E0, type 7): printed as the
/// server words it.
fn a_spell_expired_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "The spell Incantation of Impenetrability on Trousers has expired.",
        )],
        &["7|The spell Incantation of Impenetrability on Trousers has expired."],
        "plugins.chat-lines.a-spell-expired-reads-as-the-server-words-it",
    );
}

/// The character's aetheria surges (`Communication_TextboxString` 0xF7E0, type 17): printed as the
/// server words it.
fn an_aetheria_surge_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            17,
            "Aetheria surges on Tester with the power of Surge of Protection!",
        )],
        &["17|Aetheria surges on Tester with the power of Surge of Protection!"],
        "plugins.chat-lines.an-aetheria-surge-reads-as-the-server-words-it",
    );
}

/// Another character heals the character (`Communication_TextboxString` 0xF7E0, type 7): printed as
/// the server words it.
fn a_heal_from_another_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            7,
            "Bob casts Incantation of Heal Other and restores 44 points of your health.",
        )],
        &["7|Bob casts Incantation of Heal Other and restores 44 points of your health."],
        "plugins.chat-lines.a-heal-from-another-reads-as-the-server-words-it",
    );
}

/// A potion drunk (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words it.
fn a_potion_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "The Stamina Tincture restores 60 points of your stamina.",
        )],
        &["0|The Stamina Tincture restores 60 points of your stamina."],
        "plugins.chat-lines.a-potion-reads-as-the-server-words-it",
    );
}

/// Damage over time (`Communication_TextboxString` 0xF7E0, type 6): printed as the server words it.
fn periodic_damage_reads_as_the_server_words_it() {
    assert_heard(
        &[says(6, "You receive 18 points of periodic nether damage.")],
        &["6|You receive 18 points of periodic nether damage."],
        "plugins.chat-lines.periodic-damage-reads-as-the-server-words-it",
    );
}

/// Healing over time (`Communication_TextboxString` 0xF7E0, type 6): printed as the server words
/// it.
fn periodic_healing_reads_as_the_server_words_it() {
    assert_heard(
        &[says(6, "You receive 30 points of periodic healing.")],
        &["6|You receive 30 points of periodic healing."],
        "plugins.chat-lines.periodic-healing-reads-as-the-server-words-it",
    );
}

/// A dirty fighting blow lands ("a Unbalancing", the server's own article)
/// (`Communication_TextboxString` 0xF7E0, type 6): printed as the server words it.
fn a_dirty_fighting_blow_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            6,
            "Dirty Fighting! Tester delivers a Unbalancing Blow to Tusker Guard!",
        )],
        &["6|Dirty Fighting! Tester delivers a Unbalancing Blow to Tusker Guard!"],
        "plugins.chat-lines.a-dirty-fighting-blow-reads-as-the-server-words-it",
    );
}

/// A missile hits the ground (`Communication_TextboxString` 0xF7E0, type 0): printed as the server
/// words it.
fn a_missile_that_hit_the_ground_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "Your missile attack hit the environment.")],
        &["0|Your missile attack hit the environment."],
        "plugins.chat-lines.a-missile-that-hit-the-ground-reads-as-the-server-words-it",
    );
}

/// A healing kit used on the character (`Communication_TextboxString` 0xF7E0, type 0): printed as
/// the server words it.
fn a_kit_used_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "You heal yourself for 110 Health points. Your Treated Healing Kit has 37 uses left.",
        )],
        &["0|You heal yourself for 110 Health points. Your Treated Healing Kit has 37 uses left."],
        "plugins.chat-lines.a-kit-used-reads-as-the-server-words-it",
    );
}

/// A healing kit's last use (`Communication_TextboxString` 0xF7E0, type 0): printed as the server
/// words it.
fn a_kit_used_up_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "You heal yourself for 115 Health points. Your Treated Healing Kit is used up.",
        )],
        &["0|You heal yourself for 115 Health points. Your Treated Healing Kit is used up."],
        "plugins.chat-lines.a-kit-used-up-reads-as-the-server-words-it",
    );
}

/// A healing kit fails (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words
/// it.
fn a_kit_that_failed_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "You fail to heal yourself. Your Treated Healing Kit has 4 uses left.",
        )],
        &["0|You fail to heal yourself. Your Treated Healing Kit has 4 uses left."],
        "plugins.chat-lines.a-kit-that-failed-reads-as-the-server-words-it",
    );
}

/// A key opens a chest (two lines in one) (`Communication_TextboxString` 0xF7E0, type 0): printed
/// as the server words it.
fn a_key_used_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "The Grand Casino Chest has been unlocked.\nYour key has 14 uses left.",
        )],
        &["0|The Grand Casino Chest has been unlocked.\nYour key has 14 uses left."],
        "plugins.chat-lines.a-key-used-reads-as-the-server-words-it",
    );
}

/// A key's last use (two lines in one) (`Communication_TextboxString` 0xF7E0, type 0): printed as
/// the server words it.
fn a_key_used_up_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "The Colosseum Vault has been unlocked.\nYour key is used up.",
        )],
        &["0|The Colosseum Vault has been unlocked.\nYour key is used up."],
        "plugins.chat-lines.a-key-used-up-reads-as-the-server-words-it",
    );
}

/// A lock picked (two spaces, then a line break and a space) (`Communication_TextboxString` 0xF7E0,
/// type 0): printed as the server words it.
fn a_lock_picked_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "You have successfully picked the lock!  It is now unlocked.\n Your lockpicks have 31 uses left.")],
        &["0|You have successfully picked the lock!  It is now unlocked.\n Your lockpicks have 31 uses left."],
        "plugins.chat-lines.a-lock-picked-reads-as-the-server-words-it",
    );
}

/// A lock not picked (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words
/// it.
fn a_lock_not_picked_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "You have failed to pick the lock.  It is still locked.  Your lockpicks have 20 uses left.")],
        &["0|You have failed to pick the lock.  It is still locked.  Your lockpicks have 20 uses left."],
        "plugins.chat-lines.a-lock-not-picked-reads-as-the-server-words-it",
    );
}

/// A mana stone charges worn items (two lines in one) (`Communication_TextboxString` 0xF7E0, type
/// 0): printed as the server words it.
fn a_mana_stone_charging_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "The Mana Stone gives 5,000 points of mana to the following items: Pants, Cloth Cap, Ring\nYour items are fully charged.")],
        &["0|The Mana Stone gives 5,000 points of mana to the following items: Pants, Cloth Cap, Ring\nYour items are fully charged."],
        "plugins.chat-lines.a-mana-stone-charging-reads-as-the-server-words-it",
    );
}

/// A mana stone drains an item (two lines in one) (`Communication_TextboxString` 0xF7E0, type 0):
/// printed as the server words it.
fn a_mana_stone_draining_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "The Mana Stone drains 9,000 points of mana from the Shield of Yanshi.\nThe Shield of Yanshi is destroyed.")],
        &["0|The Mana Stone drains 9,000 points of mana from the Shield of Yanshi.\nThe Shield of Yanshi is destroyed."],
        "plugins.chat-lines.a-mana-stone-draining-reads-as-the-server-words-it",
    );
}

/// A mana stone used up (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words
/// it.
fn a_mana_stone_spent_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "The Mana Stone is destroyed.")],
        &["0|The Mana Stone is destroyed."],
        "plugins.chat-lines.a-mana-stone-spent-reads-as-the-server-words-it",
    );
}

/// An item given (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words it.
fn a_give_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "You give Agent of the Arcanum Greater Gem of Knowledge.",
        )],
        &["0|You give Agent of the Arcanum Greater Gem of Knowledge."],
        "plugins.chat-lines.a-give-reads-as-the-server-words-it",
    );
}

/// An item shown, not given (`Communication_TextboxString` 0xF7E0, type 0): printed as the server
/// words it.
fn a_show_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "You allow Master Arbitrator to examine your Red Empyrean Ring.",
        )],
        &["0|You allow Master Arbitrator to examine your Red Empyrean Ring."],
        "plugins.chat-lines.a-show-reads-as-the-server-words-it",
    );
}

/// A summoning device is empty (`Communication_TextboxString` 0xF7E0, type 0): printed as the
/// server words it.
fn a_pet_device_without_charges_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "Your summoning device does not have enough charges to function!",
        )],
        &["0|Your summoning device does not have enough charges to function!"],
        "plugins.chat-lines.a-pet-device-without-charges-reads-as-the-server-words-it",
    );
}

/// An essence refilled (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words
/// it.
fn an_essence_filled_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "You add the spirit to the essence.")],
        &["0|You add the spirit to the essence."],
        "plugins.chat-lines.an-essence-filled-reads-as-the-server-words-it",
    );
}

/// An essence already full (`Communication_TextboxString` 0xF7E0, type 0): printed as the server
/// words it.
fn an_essence_already_full_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "This essence is already full.")],
        &["0|This essence is already full."],
        "plugins.chat-lines.an-essence-already-full-reads-as-the-server-words-it",
    );
}

/// Arrows made (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words it.
fn arrows_made_read_as_the_server_words_them() {
    assert_heard(
        &[says(0, "You make a bundle of arrows.")],
        &["0|You make a bundle of arrows."],
        "plugins.chat-lines.arrows-made-read-as-the-server-words-them",
    );
}

/// Arrows not made (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words it.
fn arrows_not_made_read_as_the_server_words_them() {
    assert_heard(
        &[says(0, "You fail to make any greater prismatic arrows.")],
        &["0|You fail to make any greater prismatic arrows."],
        "plugins.chat-lines.arrows-not-made-read-as-the-server-words-them",
    );
}

/// A kit-making step (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words
/// it.
fn herbs_crumbled_read_as_the_server_words_them() {
    assert_heard(
        &[says(
            0,
            "You crumble the dried and treated leaves together.",
        )],
        &["0|You crumble the dried and treated leaves together."],
        "plugins.chat-lines.herbs-crumbled-read-as-the-server-words-them",
    );
}

/// An aetheria revealed (a space at the end, the server's own) (`Communication_TextboxString`
/// 0xF7E0, type 0): printed as the server words it.
fn an_aetheria_sigil_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "A sigil rises to the surface as you bathe the aetheria in mana. ",
        )],
        &["0|A sigil rises to the surface as you bathe the aetheria in mana. "],
        "plugins.chat-lines.an-aetheria-sigil-reads-as-the-server-words-it",
    );
}

/// A tinkering lands (`Communication_TextboxString` 0xF7E0, type 24): printed as the server words
/// it.
fn a_tinkering_success_reads_as_the_server_words_it() {
    assert_heard(
        &[says(24, "Tester successfully applies the Steel Salvage (100) (workmanship 7.30) to the Ivory Acid Bow.")],
        &["24|Tester successfully applies the Steel Salvage (100) (workmanship 7.30) to the Ivory Acid Bow."],
        "plugins.chat-lines.a-tinkering-success-reads-as-the-server-words-it",
    );
}

/// A tinkering fails (`Communication_TextboxString` 0xF7E0, type 24): printed as the server words
/// it.
fn a_tinkering_failure_reads_as_the_server_words_it() {
    assert_heard(
        &[says(24, "Tester fails to apply the Emerald Salvage (100) (workmanship 7.50) to the Copper Acid Staff. The target is destroyed.")],
        &["24|Tester fails to apply the Emerald Salvage (100) (workmanship 7.50) to the Copper Acid Staff. The target is destroyed."],
        "plugins.chat-lines.a-tinkering-failure-reads-as-the-server-words-it",
    );
}

/// Where the character's corpse lies (`Communication_TextboxString` 0xF7E0, type 0): printed as the
/// server words it.
fn your_corpse_place_reads_as_the_server_words_it() {
    assert_heard(
        &[says(0, "Your corpse is located at (42.1N, 33.6E).")],
        &["0|Your corpse is located at (42.1N, 33.6E)."],
        "plugins.chat-lines.your-corpse-place-reads-as-the-server-words-it",
    );
}

/// A death that kept everything (`Communication_TextboxString` 0xF7E0, type 0): printed as the
/// server words it.
fn a_death_without_loss_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "You have retained all your items. You do not need to recover your corpse!",
        )],
        &["0|You have retained all your items. You do not need to recover your corpse!"],
        "plugins.chat-lines.a-death-without-loss-reads-as-the-server-words-it",
    );
}

/// A kill task finished (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words
/// it.
fn a_kill_task_done_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "You have killed 50 Paradox-touched Olthoi Eviscerator Grubs! Your task is complete!",
        )],
        &["0|You have killed 50 Paradox-touched Olthoi Eviscerator Grubs! Your task is complete!"],
        "plugins.chat-lines.a-kill-task-done-reads-as-the-server-words-it",
    );
}

/// A kill task's count (`Communication_TextboxString` 0xF7E0, type 0): printed as the server words
/// it.
fn a_kill_task_step_reads_as_the_server_words_it() {
    assert_heard(
        &[says(
            0,
            "You have killed 2 Voracious Eaters! You must kill 50 to complete your task.",
        )],
        &["0|You have killed 2 Voracious Eaters! You must kill 50 to complete your task."],
        "plugins.chat-lines.a-kill-task-step-reads-as-the-server-words-it",
    );
}

/// The echo of the character's own tell (`Communication_TextboxString` 0xF7E0, type 4): printed as
/// the server words it.
fn a_tell_sent_reads_as_the_server_words_it() {
    assert_heard(
        &[says(4, "You tell Bob, \"on my way\"")],
        &["4|You tell Bob, \"on my way\""],
        "plugins.chat-lines.a-tell-sent-reads-as-the-server-words-it",
    );
}
