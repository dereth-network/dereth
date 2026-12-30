//! Plugins: this client's driver over a replayed recording, a scripted world or frames alone, with
//! no data file: the spec's conformance cases; the samples (the Tank, the Navigator, the looter,
//! auto-login, follow) against their documented behavior; what the server's refusals settle; the
//! plugin audit's answer with plugins loaded; what a plugin reads, calls and hides; and the spec's
//! generated files held to the code that generates them.
//!
//! A case is a folder under `docs/plugins/conformance/<profile>/`: a test plugin and the
//! `expect.toml` it is checked against (see `dereth_testkit::conformance`). A scenario runs its
//! cases and asserts its row once every case held.

use dereth_client_net::client_session::SessionEvent;
use dereth_client_runtime::frame_hook::{audit_reply, AuditReply, FrameHook};
use dereth_plugin_host::{Package, PluginHook};
use dereth_protocol::admin::{AdminQueryPlugin, AdminQueryPluginList};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::conformance::assert_case;
use dereth_testkit::plugins::{read_package, PluginRun, SharedFiles};

/// The Trackers sample: Mag-Tools' trackers.
pub(crate) mod admin;

pub(super) mod trackers;

/// The Buffbot sample: buffs for other players on request.
pub(crate) mod buffbot;

/// The Inventory sample: Mag-Tools' inventory tools, and the suits it builds from them.
pub(crate) mod inventory;

pub(crate) mod navigator;

/// Routes run smoothly, and what a movement leaves held for the next.
pub(crate) mod routes;

/// The samples' windows: what each command changes, in the window too.
pub(crate) mod windows;

/// The XP Meter sample's monster statistics and session counts.
pub(crate) mod xp_meter;

/// The Tank sample against VTank's documented behavior.
pub(crate) mod tank;

/// The Tank sample's looting, items and trading against VTank's documented behavior.
pub(crate) mod tank_items;

/// Crafting for plugins: the world's recipe answers and the server's craft questions.
pub(crate) mod crafting;

/// The server's Yes/No questions after a plugin's own give or use.
pub(crate) mod questions;

/// Who changed the selection, as `world.selection_changed` says it.
pub(crate) mod selection_source;

/// When a plugin's actions go out: the quick ones at once, the ones the server is busy with one at
/// a time.
pub(crate) mod pace;

/// The status board between plugins.
pub(crate) mod status;

/// The Tank sample's crafting of missile ammunition and healing kits against VTank's documented
/// behavior.
pub(crate) mod tank_crafting;

/// The Tank sample's following, fellows, summoning and locks against VTank's documented behavior.
pub(crate) mod tank_fellows;

/// The Tank sample's quest steps, its journey with the macro stopped, and its Academy profile.
pub(crate) mod tank_quests;

/// The Tank sample's buffbot trips and its corpse recovery after a death.
pub(crate) mod tank_buffbot;
pub(crate) mod tank_recovery;
pub(crate) mod tank_retreat;

/// The Tank sample's windows and profiles: its meta editor, hotkeys, remote control, Items and
/// Buffs pages, and VTank settings profiles' items, consumables and buffs.
pub(crate) mod tank_windows;

/// Scripts written for UtilityBelt's scripting, through the host's library of its script API.
pub(crate) mod ubscript;

/// The author's tool's plugin template: its plugin runs.
pub(crate) mod template;

/// Plugins in processes of their own, over the socket binding.
pub(crate) mod remote;
pub(crate) mod snapshot;

/// The character's contracts: the spec's `quests` and `quests-flags` conformance cases, and the
/// Quest Tracker sample.
pub(crate) mod quests;

/// The events a plugin hears, held to the shapes the schema declares.
pub(crate) mod shapes;

/// A plugin's own windows: the spec's `immediate` conformance cases.
pub(crate) mod immediate;

/// A plugin's sounds: the spec's `audio` conformance cases.
pub(crate) mod audio;

/// What a plugin asks of the world without moving: many lines of sight, and route options.
pub(crate) mod queries;

/// A Lua engine whose layers are read from their files, over the Core and UI cases.
pub(crate) mod lua_layers;

/// The lines an automation plugin reads, as the final retail client prints them.
pub(crate) mod chat_lines;

/// What a plugin is told of players of other worlds.
pub(crate) mod other_worlds;

dereth_testkit::scenarios! {
    scenario_a_record_still_being_read_answers_nil_and_pending_until_the_host_has_it => a_record_still_being_read_answers_nil_and_pending_until_the_host_has_it ["plugins.game.a-record-still-being-read-answers-nil-and-pending-until-the-host-has-it"],
    scenario_a_typed_line_is_read_as_its_verb_and_its_trimmed_arguments => a_typed_line_is_read_as_its_verb_and_its_trimmed_arguments ["plugins.commands.a-typed-line-is-read-as-its-verb-and-its-trimmed-arguments"],
    scenario_a_plugin_listens_only_for_the_events_and_messages_the_api_names => a_plugin_listens_only_for_the_events_and_messages_the_api_names ["plugins.events.a-plugin-listens-only-for-the-events-and-messages-the-api-names"],
    scenario_an_error_names_the_entry_file_by_its_path_and_a_module_by_its_name => an_error_names_the_entry_file_by_its_path_and_a_module_by_its_name ["plugins.faults.an-error-names-the-entry-file-by-its-path-and-a-module-by-its-name"],
    scenario_a_plugins_vm_has_luaus_libraries_and_its_console_cuts_a_long_line => a_plugins_vm_has_luaus_libraries_and_its_console_cuts_a_long_line ["plugins.sandbox.a-plugins-vm-has-luaus-libraries-and-its-console-cuts-a-long-line"],
    scenario_a_tables_keys_cross_as_text_and_the_character_store_waits_for_login => a_tables_keys_cross_as_text_and_the_character_store_waits_for_login ["plugins.store.a-tables-keys-cross-as-text-and-the-character-store-waits-for-login"],
    scenario_timers_due_together_fire_in_the_order_they_were_started => timers_due_together_fire_in_the_order_they_were_started ["plugins.tasks.timers-due-together-fire-in-the-order-they-were-started"],
    scenario_a_window_as_text_escapes_its_json_and_a_missing_node_is_named => a_window_as_text_escapes_its_json_and_a_missing_node_is_named ["plugins.ui.a-window-as-text-escapes-its-json-and-a-missing-node-is-named"],
    scenario_a_turn_while_running_keeps_the_plugins_run_lock => a_turn_while_running_keeps_the_plugins_run_lock ["plugins.nav.a-turn-while-running-keeps-the-plugins-run-lock"],
    scenario_a_turn_at_once_sets_the_heading_on_the_spot => a_turn_at_once_sets_the_heading_on_the_spot ["plugins.nav.a-turn-at-once-sets-the-heading-on-the-spot"],
    scenario_a_turn_beside_a_held_control_keeps_it_held => a_turn_beside_a_held_control_keeps_it_held ["plugins.nav.a-turn-beside-a-held-control-keeps-it-held"],
    scenario_a_move_turns_as_it_runs_and_stops_to_turn_only_when_sharp => a_move_turns_as_it_runs_and_stops_to_turn_only_when_sharp ["plugins.nav.a-move-turns-as-it-runs-and-stops-to-turn-only-when-sharp"],
    scenario_a_motion_with_no_time_is_held_until_the_plugin_lets_it_go => a_motion_with_no_time_is_held_until_the_plugin_lets_it_go ["plugins.nav.a-motion-with-no-time-is-held-until-the-plugin-lets-it-go"],
    scenario_a_click_loots_a_corpse_one_awaited_request_at_a_time => a_click_loots_a_corpse_one_awaited_request_at_a_time ["plugins.actions.a-click-loots-a-corpse-one-awaited-request-at-a-time"],
    scenario_a_plugin_closes_the_container_it_opened_and_clears_the_selection => a_plugin_closes_the_container_it_opened_and_clears_the_selection ["plugins.actions.a-plugin-closes-the-container-it-opened-and-clears-the-selection"],
    scenario_a_trade_and_a_salvage_end_at_the_servers_word => a_trade_and_a_salvage_end_at_the_servers_word ["plugins.actions.a-trade-and-a-salvage-end-at-the-servers-word"],
    scenario_every_capability_a_host_names_is_backed => every_capability_a_host_names_is_backed ["plugins.host.every-capability-a-host-names-is-backed"],
    scenario_a_plugin_reads_a_vendors_terms_and_hears_its_list_change => a_plugin_reads_a_vendors_terms_and_hears_its_list_change ["plugins.actions.a-plugin-reads-a-vendors-terms-and-hears-its-list-change"],
    scenario_an_item_used_on_a_target_sends_one_use_with_target_and_a_wielded_caster_stays_in_hand => an_item_used_on_a_target_sends_one_use_with_target_and_a_wielded_caster_stays_in_hand ["plugins.actions.an-item-used-on-a-target-sends-one-use-with-target-and-a-wielded-caster-stays-in-hand"],
    scenario_an_appraisal_settles_its_promise_with_what_it_told => an_appraisal_settles_its_promise_with_what_it_told ["plugins.actions.an-appraisal-settles-its-promise-with-what-it-told"],
    scenario_without_a_gesture_an_action_needs_its_domain_and_the_worlds_leave => without_a_gesture_an_action_needs_its_domain_and_the_worlds_leave ["plugins.actions.without-a-gesture-an-action-needs-its-domain-and-the-worlds-leave"],
    scenario_a_plugin_works_the_camera_only_when_its_manifest_names_ui_camera => a_plugin_works_the_camera_only_when_its_manifest_names_ui_camera ["plugins.ui.a-plugin-works-the-camera-only-when-its-manifest-names-ui-camera"],
    scenario_the_players_pick_in_the_world_tells_the_object_and_leaves_the_selection => the_players_pick_in_the_world_tells_the_object_and_leaves_the_selection ["plugins.events.the-players-pick-in-the-world-tells-the-object-and-leaves-the-selection"],
    scenario_an_item_moved_into_a_container_goes_to_the_place_its_slot_names_counting_from_one => an_item_moved_into_a_container_goes_to_the_place_its_slot_names_counting_from_one ["plugins.actions.an-item-moved-into-a-container-goes-to-the-place-its-slot-names-counting-from-one"],
    scenario_a_give_to_an_object_the_world_does_not_hold_is_refused_and_the_item_stays => a_give_to_an_object_the_world_does_not_hold_is_refused_and_the_item_stays ["plugins.actions.a-give-to-an-object-the-world-does-not-hold-is-refused-and-the-item-stays"],
    scenario_a_plugin_changes_the_shortcut_bar_only_after_the_players_gesture => a_plugin_changes_the_shortcut_bar_only_after_the_players_gesture ["plugins.actions.a-plugin-changes-the-shortcut-bar-only-after-the-players-gesture"],
    scenario_a_plugin_reads_the_shortcut_bar_hears_it_change_and_uses_a_slot_without_a_gesture => a_plugin_reads_the_shortcut_bar_hears_it_change_and_uses_a_slot_without_a_gesture ["plugins.actions.a-plugin-reads-the-shortcut-bar-hears-it-change-and-uses-a-slot-without-a-gesture"],
    scenario_a_plugin_gives_a_key_the_player_pressed_to_an_action_taking_it_from_whatever_had_it => a_plugin_gives_a_key_the_player_pressed_to_an_action_taking_it_from_whatever_had_it ["plugins.bindings.a-plugin-gives-a-key-the-player-pressed-to-an-action-taking-it-from-whatever-had-it"],
    scenario_a_key_given_to_a_plugins_command_runs_it_as_a_gesture_and_comes_off_what_had_it => a_key_given_to_a_plugins_command_runs_it_as_a_gesture_and_comes_off_what_had_it ["plugins.bindings.a-key-given-to-a-plugins-command-runs-it-as-a-gesture-and-comes-off-what-had-it"],
    scenario_a_skill_is_trained_only_after_the_players_gesture_at_its_price_in_credits => a_skill_is_trained_only_after_the_players_gesture_at_its_price_in_credits ["plugins.actions.a-skill-is-trained-only-after-the-players-gesture-at-its-price-in-credits"],
    scenario_the_audit_names_each_loaded_plugin_and_the_permissions_its_manifest_names => the_audit_names_each_loaded_plugin_and_the_permissions_its_manifest_names ["plugins.audit.the-audit-names-each-loaded-plugin-and-the-permissions-its-manifest-names"],
    scenario_a_plugin_hears_each_line_and_prints_its_own_locally => a_plugin_hears_each_line_and_prints_its_own_locally ["plugins.chat.a-plugin-hears-each-line-and-prints-its-own-locally"],
    scenario_a_plugins_own_line_is_never_taken_for_a_command => a_plugins_own_line_is_never_taken_for_a_command ["plugins.chat.a-plugins-own-line-is-never-taken-for-a-command"],
    scenario_a_plugin_hides_incoming_lines => a_plugin_hides_incoming_lines ["plugins.chat.a-plugin-hides-incoming-lines"],
    scenario_a_claimed_command_reaches_its_plugin_and_the_clients_own_win => a_claimed_command_reaches_its_plugin_and_the_clients_own_win ["plugins.commands.a-claimed-command-reaches-its-plugin-and-the-clients-own-win"],
    scenario_state_changes_arrive_in_the_order_the_client_applied_them => state_changes_arrive_in_the_order_the_client_applied_them ["plugins.events.state-changes-arrive-in-the-order-the-client-applied-them"],
    scenario_a_plugin_reads_the_character_animating_through_a_stance_change => a_plugin_reads_the_character_animating_through_a_stance_change ["plugins.player.the-character-reads-animating-while-a-motion-it-was-given-plays"],
    scenario_a_failing_or_runaway_plugin_is_suspended => a_failing_or_runaway_plugin_is_suspended ["plugins.faults.a-failing-or-runaway-plugin-is-suspended-and-the-client-carries-on"],
    scenario_a_plugin_that_needs_what_the_host_lacks_is_refused => a_plugin_that_needs_what_the_host_lacks_is_refused ["plugins.load.a-plugin-that-needs-what-the-host-lacks-is-refused-with-the-reason"],
    scenario_a_one_x_host_runs_a_zero_x_plugin_as_one_for_one_zero => a_one_x_host_runs_a_zero_x_plugin_as_one_for_one_zero ["plugins.load.a-one-x-host-runs-a-plugin-for-any-zero-x-as-one-for-one-zero"],
    scenario_a_manifest_naming_an_x_capability_is_refused => a_manifest_naming_an_x_capability_is_refused ["plugins.load.a-manifest-naming-an-x-capability-is-refused"],
    scenario_a_plugin_for_a_newer_contract_is_refused_for_its_version_first => a_plugin_for_a_newer_contract_is_refused_for_its_version_first ["plugins.load.a-plugin-for-a-newer-contract-is-refused-for-its-version-first"],
    scenario_from_one_zero_a_plugin_meets_only_the_contract_it_declares => from_one_zero_a_plugin_meets_only_the_contract_it_declares ["plugins.host.from-one-zero-a-plugin-meets-only-the-contract-it-declares"],
    scenario_a_plugin_reaches_nothing_but_its_package_and_the_host => a_plugin_reaches_nothing_but_its_package_and_the_host ["plugins.sandbox.a-plugin-reaches-nothing-but-its-package-and-the-host"],
    scenario_the_character_store_opens_at_login_and_keeps_plain_values => the_character_store_opens_at_login_and_keeps_plain_values ["plugins.store.the-character-store-opens-at-login-and-keeps-plain-values"],
    scenario_the_global_world_and_character_stores_keep_values_within_their_quota => the_global_world_and_character_stores_keep_values_within_their_quota ["plugins.store.the-global-world-and-character-stores-keep-values-within-their-quota"],
    scenario_timers_and_sleeping_tasks_run_on_the_frame_clock => timers_and_sleeping_tasks_run_on_the_frame_clock ["plugins.tasks.timers-and-sleeping-tasks-run-on-the-frame-clock"],
    scenario_a_declared_window_takes_clicks_and_changes => a_declared_window_takes_clicks_and_changes ["plugins.ui.a-declared-window-takes-clicks-and-changes"],
    scenario_tabs_a_number_and_a_choice_take_the_players_changes => tabs_a_number_and_a_choice_take_the_players_changes ["plugins.ui.tabs-a-number-and-a-choice-take-the-players-changes"],
    scenario_the_plugin_bar_shows_each_plugin_and_toggles_its_main_window => the_plugin_bar_shows_each_plugin_and_toggles_its_main_window ["plugins.ui.the-plugin-bar-shows-each-plugin-and-toggles-its-main-window"],
    scenario_a_resizable_window_takes_the_players_size_within_its_bounds => a_resizable_window_takes_the_players_size_within_its_bounds ["plugins.ui.a-resizable-window-takes-the-players-size-within-its-bounds"],
    scenario_a_window_with_a_minimize_button_rolls_up_and_back => a_window_with_a_minimize_button_rolls_up_and_back ["plugins.ui.a-window-with-a-minimize-button-rolls-up-and-back"],
    scenario_a_node_stretches_across_its_container_unless_it_keeps_its_own_size => a_node_stretches_across_its_container_unless_it_keeps_its_own_size ["plugins.ui.a-node-stretches-across-its-container-unless-it-keeps-its-own-size"],
    scenario_a_nodes_own_width_bounds_win_over_its_least_width => a_nodes_own_width_bounds_win_over_its_least_width ["plugins.ui.a-nodes-own-width-bounds-win-over-its-least-width"],
    scenario_a_button_or_toggle_shows_a_game_icon_and_a_toggle_its_state => a_button_or_toggle_shows_a_game_icon_and_a_toggle_its_state ["plugins.ui.a-button-or-toggle-shows-a-game-icon-and-a-toggle-its-state"],
    scenario_growing_nodes_share_the_room_left_in_proportion_within_their_bounds => growing_nodes_share_the_room_left_in_proportion_within_their_bounds ["plugins.ui.growing-nodes-share-the-room-left-in-proportion-within-their-bounds"],
    scenario_where_nothing_says_the_last_list_or_text_box_grows => where_nothing_says_the_last_list_or_text_box_grows ["plugins.ui.where-nothing-says-the-last-list-or-text-box-grows"],
    scenario_a_canvas_that_fits_takes_the_room_left_and_draws_as_large_as_fits => a_canvas_that_fits_takes_the_room_left_and_draws_as_large_as_fits ["plugins.ui.a-canvas-that-fits-takes-the-room-left-and-draws-as-large-as-fits"],
    scenario_a_canvas_that_takes_the_pointer_hears_the_wheel_and_a_drag => a_canvas_that_takes_the_pointer_hears_the_wheel_and_a_drag ["plugins.ui.a-canvas-that-takes-the-pointer-hears-the-wheel-and-a-drag"],
    scenario_a_lists_columns_are_fixed_or_share_its_width => a_lists_columns_are_fixed_or_share_its_width ["plugins.ui.a-lists-columns-are-fixed-or-share-its-width"],
    scenario_a_window_shorter_than_its_nodes_scrolls_through_them => a_window_shorter_than_its_nodes_scrolls_through_them ["plugins.ui.a-window-shorter-than-its-nodes-scrolls-through-them"],
    scenario_with_tabs_only_the_pages_content_scrolls => with_tabs_only_the_pages_content_scrolls ["plugins.ui.with-tabs-only-the-pages-content-scrolls"],
    scenario_while_the_huds_are_unlocked_a_huds_controls_take_no_input => while_the_huds_are_unlocked_a_huds_controls_take_no_input ["plugins.ui.while-the-huds-are-unlocked-a-huds-controls-take-no-input"],
    scenario_the_spell_book_is_read_whole_or_a_page_at_a_time => the_spell_book_is_read_whole_or_a_page_at_a_time ["plugins.game.the-spell-book-is-read-whole-or-a-page-at-a-time"],
    scenario_a_spell_is_found_by_its_name_known_ones_first => a_spell_is_found_by_its_name_known_ones_first ["plugins.game.a-spell-is-found-by-its-name-known-ones-first"],
    scenario_a_hud_is_kept_with_its_anchor_and_changes_like_a_window => a_hud_is_kept_with_its_anchor_and_changes_like_a_window ["plugins.ui.a-hud-is-kept-with-its-anchor-and-changes-like-a-window"],
    scenario_markers_are_kept_with_what_they_mark_and_go_when_removed_or_due => markers_are_kept_with_what_they_mark_and_go_when_removed_or_due ["plugins.overlay.markers-are-kept-with-what-they-mark-and-go-when-removed-or-due"],
    scenario_an_image_shows_a_png_from_the_package_or_one_fetched => an_image_shows_a_png_from_the_package_or_one_fetched ["plugins.ui.an-image-shows-a-png-from-the-package-or-one-fetched"],
    scenario_requests_reach_only_the_listed_domains_over_https => requests_reach_only_the_listed_domains_over_https ["plugins.net.requests-reach-only-the-listed-domains-over-https"],
    scenario_a_published_policy_sets_each_domains_rule_and_denies_the_rest => a_published_policy_sets_each_domains_rule_and_denies_the_rest ["plugins.policy.a-published-policy-sets-each-domains-rule-and-denies-the-rest"],
    scenario_a_plugin_that_names_no_permission_may_do_what_each_covers => a_plugin_that_names_no_permission_may_do_what_each_covers ["plugins.permissions.a-plugin-that-names-no-permission-may-do-what-each-covers"],
    scenario_a_move_turns_toward_the_place_runs_and_stops_within_range => a_move_turns_toward_the_place_runs_and_stops_within_range ["plugins.nav.a-move-turns-toward-the-place-runs-and-stops-within-range"],
    scenario_movement_without_a_gesture_needs_its_domain_and_the_worlds_leave => movement_without_a_gesture_needs_its_domain_and_the_worlds_leave ["plugins.nav.movement-without-a-gesture-needs-its-domain-and-the-worlds-leave"],
    scenario_a_follow_holds_within_range_until_stopped => a_follow_holds_within_range_until_stopped ["plugins.nav.a-follow-holds-within-range-until-stopped"],
    scenario_a_held_motion_presses_a_movement_control_for_the_time_asked => a_held_motion_presses_a_movement_control_for_the_time_asked ["plugins.nav.a-held-motion-presses-a-movement-control-for-the-time-asked"],
    scenario_two_controls_held_together_move_the_character_on_a_diagonal => two_controls_held_together_move_the_character_on_a_diagonal ["plugins.nav.two-controls-held-together-move-the-character-on-a-diagonal"],
    scenario_a_jump_faces_its_heading_charges_for_the_time_asked_and_leaps_the_way_held => a_jump_faces_its_heading_charges_for_the_time_asked_and_leaps_the_way_held ["plugins.nav.a-jump-faces-its-heading-charges-for-the-time-asked-and-leaps-the-way-held"],
    scenario_a_path_move_runs_through_its_points_with_the_forward_key => a_path_move_runs_through_its_points_with_the_forward_key ["plugins.nav.a-path-move-runs-through-its-points-with-the-forward-key"],
    scenario_a_move_along_through_packed_places_runs_them_as_the_places_listed => a_move_along_through_packed_places_runs_them_as_the_places_listed ["plugins.nav.a-move-along-through-packed-places-runs-them-as-the-places-listed"],
    scenario_a_move_chained_on_arrival_keeps_the_run_lock => a_move_chained_on_arrival_keeps_the_run_lock ["plugins.nav.a-move-chained-on-arrival-keeps-the-run-lock"],
    scenario_a_vtank_route_is_walked_point_by_point => a_vtank_route_is_walked_point_by_point ["plugins.nav.a-vtank-route-is-walked-point-by-point"],
    scenario_a_journey_reaches_a_dungeon_through_the_portal_that_leads_there => a_journey_reaches_a_dungeon_through_the_portal_that_leads_there ["plugins.nav.a-journey-reaches-a-dungeon-through-the-portal-that-leads-there"],
    scenario_a_refused_portal_is_learned_and_the_journey_planned_again => a_refused_portal_is_learned_and_the_journey_planned_again ["plugins.nav.a-refused-portal-is-learned-and-the-journey-planned-again"],
    scenario_a_journey_a_creature_stops_says_which_creature => a_journey_a_creature_stops_says_which_creature ["plugins.nav.a-journey-creatures-stop-says-which-and-does-not-go-back-and-forth"],
    scenario_a_journey_a_door_stops_says_which_door_and_goes_through_once_it_is_opened => a_journey_a_door_stops_says_which_door_and_goes_through_once_it_is_opened ["plugins.nav.a-journey-a-door-stops-says-which-door-and-goes-through-once-it-is-opened"],
    scenario_a_plan_answers_the_journey_without_moving => a_plan_answers_the_journey_without_moving ["plugins.nav.a-plan-answers-the-journey-without-moving"],
    scenario_a_search_finds_the_nearest_names_each_word_begins_and_goes_on_from_the_last => a_search_finds_the_nearest_names_each_word_begins_and_goes_on_from_the_last ["plugins.nav.a-search-finds-the-nearest-names-each-word-begins-and-goes-on-from-the-last"],
    scenario_a_list_of_known_places_that_narrows_nothing_answers_a_page_nearest_first => a_list_of_known_places_that_narrows_nothing_answers_a_page_nearest_first ["plugins.nav.a-list-of-known-places-that-narrows-nothing-answers-a-page-nearest-first"],
    scenario_a_walking_route_goes_round_walls_and_through_doors_and_a_line_of_sight_stops_at_them => a_walking_route_goes_round_walls_and_through_doors_and_a_line_of_sight_stops_at_them ["plugins.nav.a-walking-route-goes-round-walls-and-through-doors-and-a-line-of-sight-stops-at-them"],
    scenario_a_journey_needs_its_domain_and_ends_when_stopped_or_interrupted => a_journey_needs_its_domain_and_ends_when_stopped_or_interrupted ["plugins.nav.a-journey-needs-its-domain-and-ends-when-stopped-or-interrupted"],
    scenario_a_journey_is_drawn_until_the_plugin_hides_it => a_journey_is_drawn_until_the_plugin_hides_it ["plugins.overlay.a-journey-is-drawn-until-the-plugin-hides-it"],
    scenario_a_plugin_is_active_only_in_the_parts_of_the_session_it_names => a_plugin_is_active_only_in_the_parts_of_the_session_it_names ["plugins.pregame.a-plugin-is-active-only-in-the-parts-of-the-session-it-names"],
    scenario_a_plugin_keeps_its_fellows_vitals_live_until_none_wants_them => a_plugin_keeps_its_fellows_vitals_live_until_none_wants_them ["plugins.actions.a-plugin-keeps-its-fellows-vitals-live-until-none-wants-them"],
    scenario_a_plugin_tells_an_object_something_by_its_id => a_plugin_tells_an_object_something_by_its_id ["plugins.chat.a-plugin-tells-an-object-something-by-its-id"],
    scenario_a_plugins_log_out_can_leave_a_notice_on_the_character_screen => a_plugins_log_out_can_leave_a_notice_on_the_character_screen ["plugins.pregame.a-plugins-log-out-can-leave-a-notice-on-the-character-screen"],
    scenario_a_plugin_picks_a_character_and_retries_a_refused_entry => a_plugin_picks_a_character_and_retries_a_refused_entry ["plugins.pregame.a-plugin-picks-a-character-and-retries-a-refused-entry"],
    scenario_a_world_that_denies_session_control_refuses_a_plugins_entry => a_world_that_denies_session_control_refuses_a_plugins_entry ["plugins.pregame.a-world-that-denies-session-control-refuses-a-plugins-entry"],
    scenario_a_plugin_hears_its_copies_in_the_other_clients => a_plugin_hears_its_copies_in_the_other_clients ["plugins.peers.a-plugin-hears-its-copies-in-the-other-clients"],
    scenario_a_plugin_fights_through_the_combat_controls => a_plugin_fights_through_the_combat_controls ["plugins.automation.a-plugin-fights-through-the-combat-controls"],
    scenario_a_player_killers_automation_stops_where_the_world_says => a_player_killers_automation_stops_where_the_world_says ["plugins.automation.a-player-killers-automation-stops-where-the-world-says"],
    scenario_read_parity_limits_a_search_to_the_radar_and_the_pack => read_parity_limits_a_search_to_the_radar_and_the_pack ["plugins.automation.read-parity-limits-a-search-to-the-radar-and-the-pack"],
    scenario_a_meta_runs_its_states_rules_on_a_timer => a_meta_runs_its_states_rules_on_a_timer ["plugins.automation.a-meta-runs-its-states-rules-on-a-timer"],
    scenario_portal_space_and_death_are_heard_in_order => portal_space_and_death_are_heard_in_order ["plugins.automation.portal-space-and-death-are-heard-in-order"],
    scenario_a_watchdog_moves_a_still_meta_on => a_watchdog_moves_a_still_meta_on ["plugins.automation.a-watchdog-moves-a-still-meta-on"],
    scenario_expressions_evaluate_in_vtanks_language => expressions_evaluate_in_vtanks_language ["plugins.automation.expressions-evaluate-in-vtanks-language"],
    scenario_a_vtank_meta_file_imports_and_runs_in_vtanks_order => a_vtank_meta_file_imports_and_runs_in_vtanks_order ["plugins.automation.a-vtank-meta-file-imports-and-runs-in-vtanks-order"],
    scenario_a_vtank_meta_file_read_as_data_writes_back_as_vtank_writes_it => a_vtank_meta_file_read_as_data_writes_back_as_vtank_writes_it ["plugins.automation.a-vtank-meta-file-read-as-data-writes-back-as-vtank-writes-it"],
    scenario_stopping_and_letting_go_are_always_allowed => stopping_and_letting_go_are_always_allowed ["plugins.automation.stopping-and-letting-go-are-always-allowed"],
    scenario_stopping_an_attack_cancels_it_and_fails_its_promise => stopping_an_attack_cancels_it_and_fails_its_promise ["plugins.automation.stopping-an-attack-cancels-it-and-fails-its-promise"],
    scenario_a_heal_is_its_own_domain_and_a_debuff_is_cast_once_per_target => a_heal_is_its_own_domain_and_a_debuff_is_cast_once_per_target ["plugins.automation.a-heal-is-its-own-domain-and-a-debuff-is-cast-once-per-target"],
    scenario_a_plugin_crafts_by_the_worlds_recipe_answer_and_answers_its_own_craft_question => a_plugin_crafts_by_the_worlds_recipe_answer_and_answers_its_own_craft_question ["plugins.automation.a-plugin-crafts-by-the-worlds-recipe-answer-and-answers-its-own-craft-question"],
    scenario_a_plugin_answers_the_question_after_its_own_give_or_use => a_plugin_answers_the_question_after_its_own_give_or_use ["plugins.automation.a-plugin-answers-the-question-after-its-own-give-or-use"],
    scenario_a_plugin_may_answer_a_question_put_to_the_character => a_plugin_may_answer_a_question_put_to_the_character ["plugins.automation.a-plugin-may-answer-a-question-put-to-the-character"],
    scenario_answering_a_question_put_to_the_character_is_a_social_action => answering_a_question_put_to_the_character_is_a_social_action ["plugins.automation.answering-a-question-put-to-the-character-is-a-social-action"],
    scenario_beneficial_spells_on_another_character_are_their_own_domain => beneficial_spells_on_another_character_are_their_own_domain ["plugins.automation.beneficial-spells-on-another-character-are-their-own-domain"],
    scenario_the_players_own_movement_ends_a_plugins_movement_and_comes_first => the_players_own_movement_ends_a_plugins_movement_and_comes_first ["plugins.nav.the-players-own-movement-ends-a-plugins-movement-and-comes-first"],
    scenario_a_plugins_movement_gives_way_when_the_server_takes_control => a_plugins_movement_gives_way_when_the_server_takes_control ["plugins.nav.a-plugins-movement-gives-way-when-the-server-takes-control"],
    scenario_an_unloaded_or_suspended_plugin_lets_go_of_the_character => an_unloaded_or_suspended_plugin_lets_go_of_the_character ["plugins.nav.an-unloaded-or-suspended-plugin-lets-go-of-the-character"],
    scenario_an_attack_settles_on_what_the_server_does_with_it => an_attack_settles_on_what_the_server_does_with_it ["plugins.automation.an-attack-settles-on-what-the-server-does-with-it"],
    scenario_an_attacks_swing_goes_only_at_its_target => an_attacks_swing_goes_only_at_its_target ["plugins.automation.an-attacks-swing-goes-only-at-its-target"],
    scenario_a_plugin_reads_each_message_decoded_and_can_send_none => a_plugin_reads_each_message_decoded_and_can_send_none ["plugins.messages.a-plugin-reads-each-message-decoded-and-can-send-none"],
    scenario_a_plugin_hears_objects_change_and_move_and_finds_them_by_their_properties => a_plugin_hears_objects_change_and_move_and_finds_them_by_their_properties ["plugins.objects.a-plugin-hears-objects-change-and-move-and-finds-them-by-their-properties"],
    scenario_utilitybelts_additions_to_the_expression_language_evaluate_as_documented => utilitybelts_additions_to_the_expression_language_evaluate_as_documented ["plugins.automation.utilitybelts-additions-to-the-expression-language-evaluate-as-documented"],
    scenario_a_plugin_draws_lines_rings_squares_text_and_nametags_in_the_world => a_plugin_draws_lines_rings_squares_text_and_nametags_in_the_world ["plugins.overlay.a-plugin-draws-lines-rings-squares-text-and-nametags-in-the-world"],
    scenario_a_plugin_draws_a_kept_path_in_the_world => a_plugin_draws_a_kept_path_in_the_world ["plugins.overlay.a-plugin-draws-a-kept-path-in-the-world"],
    scenario_places_given_packed_draw_the_same_marks_as_the_places_listed => places_given_packed_draw_the_same_marks_as_the_places_listed ["plugins.overlay.places-given-packed-draw-the-same-marks-as-the-places-listed"],
    scenario_a_plugins_batch_of_world_drawing_replaces_the_one_before => a_plugins_batch_of_world_drawing_replaces_the_one_before ["plugins.overlay.a-plugins-batch-of-world-drawing-replaces-the-one-before"],
    scenario_a_canvas_and_a_chart_draw_what_a_plugin_gives_them => a_canvas_and_a_chart_draw_what_a_plugin_gives_them ["plugins.ui.a-canvas-and-a-chart-draw-what-a-plugin-gives-them"],
    scenario_text_inputs_sliders_rich_list_cells_tooltips_and_toasts_work_as_declared => text_inputs_sliders_rich_list_cells_tooltips_and_toasts_work_as_declared ["plugins.ui.text-inputs-sliders-rich-list-cells-tooltips-and-toasts-work-as-declared"],
    scenario_a_hotkey_runs_its_plugins_command_as_a_gesture => a_hotkey_runs_its_plugins_command_as_a_gesture ["plugins.ui.a-hotkey-runs-its-plugins-command-as-a-gesture"],
    scenario_a_plugin_opens_and_closes_the_games_pages_after_the_players_gesture => a_plugin_opens_and_closes_the_games_pages_after_the_players_gesture ["plugins.ui.a-plugin-opens-and-closes-the-games-pages-after-the-players-gesture"],
    scenario_a_plugin_opens_and_closes_the_fellowship_page => a_plugin_opens_and_closes_the_fellowship_page ["plugins.ui.a-plugin-opens-and-closes-the-fellowship-page"],
    scenario_a_mark_may_stay_on_top_of_what_stands_in_front_and_nametags_keep_to_the_nearest => a_mark_may_stay_on_top_of_what_stands_in_front_and_nametags_keep_to_the_nearest ["plugins.overlay.a-mark-may-stay-on-top-of-what-stands-in-front-and-nametags-keep-to-the-nearest"],
    scenario_a_press_on_the_map_is_heard_where_it_falls => a_press_on_the_map_is_heard_where_it_falls ["plugins.overlay.a-press-on-the-map-is-heard-where-it-falls"],
    scenario_a_plugin_sets_a_floor_under_the_worlds_light_and_reads_the_light_drawn => a_plugin_sets_a_floor_under_the_worlds_light_and_reads_the_light_drawn ["plugins.overlay.a-plugin-sets-a-floor-under-the-worlds-light-and-reads-the-light-drawn"],
    scenario_the_last_floor_set_under_the_worlds_light_stands_for_every_plugin => the_last_floor_set_under_the_worlds_light_stands_for_every_plugin ["plugins.overlay.the-last-floor-set-under-the-worlds-light-stands-for-every-plugin"],
    scenario_a_floor_under_the_worlds_light_goes_when_the_plugin_that_set_it_stops => a_floor_under_the_worlds_light_goes_when_the_plugin_that_set_it_stops ["plugins.overlay.a-floor-under-the-worlds-light-goes-when-the-plugin-that-set-it-stops"],
    scenario_a_host_that_draws_nothing_passes_every_core_case => a_host_that_draws_nothing_passes_every_core_case ["plugins.host.a-host-that-draws-nothing-passes-every-core-case"],
    scenario_a_refusal_of_something_the_character_said_settles_no_action => a_refusal_of_something_the_character_said_settles_no_action ["plugins.actions.a-refusal-of-something-the-character-said-settles-no-action"],
    scenario_a_teleport_notice_leaves_a_use_to_its_own_answer => a_teleport_notice_leaves_a_use_to_its_own_answer ["plugins.actions.a-teleport-notice-leaves-a-use-to-its-own-answer"],
    scenario_a_cast_behind_one_refused_after_its_windup_waits_for_the_servers_second_end => a_cast_behind_one_refused_after_its_windup_waits_for_the_servers_second_end ["plugins.actions.a-cast-behind-one-refused-after-its-windup-waits-for-the-servers-second-end"],
    scenario_a_cast_the_server_refuses_in_words_fails_with_them => a_cast_the_server_refuses_in_words_fails_with_them ["plugins.actions.a-cast-the-server-refuses-in-words-fails-with-them"],
    scenario_a_refusal_of_the_action_itself_fails_it_with_its_reason => a_refusal_of_the_action_itself_fails_it_with_its_reason ["plugins.actions.a-refusal-of-the-action-itself-fails-it-with-its-reason"],
    scenario_a_friend_add_of_a_name_no_character_has_fails_with_the_servers_words => a_friend_add_of_a_name_no_character_has_fails_with_the_servers_words ["plugins.actions.a-friend-add-of-a-name-no-character-has-fails-with-the-servers-words"],
    scenario_a_fellowship_recruit_the_client_would_not_send_fails_naming_the_check_that_stopped_it => a_fellowship_recruit_the_client_would_not_send_fails_naming_the_check_that_stopped_it ["plugins.actions.a-fellowship-recruit-the-client-would-not-send-fails-naming-the-check-that-stopped-it"],
    scenario_a_fellowship_leadership_the_client_would_not_send_fails_naming_the_check_that_stopped_it => a_fellowship_leadership_the_client_would_not_send_fails_naming_the_check_that_stopped_it ["plugins.actions.a-fellowship-leadership-the-client-would-not-send-fails-naming-the-check-that-stopped-it"],
    scenario_a_line_reaches_a_plugin_as_the_player_reads_it => a_line_reaches_a_plugin_as_the_player_reads_it ["plugins.chat.a-line-reaches-a-plugin-as-the-player-reads-it"],
    scenario_a_found_plugin_is_listed_off_until_the_player_ticks_it => a_found_plugin_is_listed_off_until_the_player_ticks_it ["plugins.load.a-found-plugin-is-listed-off-until-the-player-ticks-it"],
    scenario_the_looter_keeps_what_its_profile_keeps_and_id_notices_reports_it => the_looter_keeps_what_its_profile_keeps_and_id_notices_reports_it ["plugins.samples.the-looter-keeps-what-its-profile-keeps-and-id-notices-reports-it"],
    scenario_the_tank_confirms_an_item_buff_by_the_items_appraisal => the_tank_confirms_an_item_buff_by_the_items_appraisal ["plugins.samples.the-tank-confirms-an-item-buff-by-the-items-appraisal"],
    scenario_the_tank_casts_a_buff_again_until_its_effect_shows => the_tank_casts_a_buff_again_until_its_effect_shows ["plugins.samples.the-tank-casts-a-buff-again-until-its-effect-shows"],
    scenario_the_tank_buffs_at_the_level_its_skill_reaches_and_climbs_as_it_rises => the_tank_buffs_at_the_level_its_skill_reaches_and_climbs_as_it_rises ["plugins.samples.the-tank-buffs-at-the-level-its-skill-reaches-and-climbs-as-it-rises"],
    scenario_a_world_with_no_policy_allows_every_kind_of_automation => a_world_with_no_policy_allows_every_kind_of_automation ["plugins.policy.a-world-with-no-policy-allows-every-kind-of-automation"],
    scenario_the_tank_fights_by_its_monster_list_with_debuffs_and_spells => the_tank_fights_by_its_monster_list_with_debuffs_and_spells ["plugins.samples.the-tank-fights-by-its-monster-list-with-debuffs-and-spells"],
    scenario_the_tank_travels_to_its_hunting_place_and_hunts_there => the_tank_travels_to_its_hunting_place_and_hunts_there ["plugins.samples.the-tank-travels-to-its-hunting-place-and-hunts-there"],
    scenario_the_tank_is_driven_by_a_vtank_meta => the_tank_is_driven_by_a_vtank_meta ["plugins.samples.the-tank-is-driven-by-a-vtank-meta"],
    scenario_the_tank_reads_and_writes_vtank_settings_profiles => the_tank_reads_and_writes_vtank_settings_profiles ["plugins.samples.the-tank-reads-and-writes-vtank-settings-profiles"],
    scenario_the_tank_keeps_its_buffs_up => the_tank_keeps_its_buffs_up ["plugins.samples.the-tank-keeps-its-buffs-up"],
    scenario_the_tank_takes_the_selected_item_for_a_slot => the_tank_takes_the_selected_item_for_a_slot ["plugins.samples.the-tank-takes-the-selected-item-for-a-slot"],
    scenario_the_tank_pauses_a_domain_it_may_not_automate_and_says_why_once => the_tank_pauses_a_domain_it_may_not_automate_and_says_why_once ["plugins.samples.the-tank-pauses-a-domain-it-may-not-automate-and-says-why-once"],
    scenario_the_tank_recharges_by_vtanks_lists_and_refills_worn_mana => the_tank_recharges_by_vtanks_lists_and_refills_worn_mana ["plugins.samples.the-tank-recharges-by-vtanks-lists-and-refills-worn-mana"],
    scenario_the_tank_fights_loots_its_kill_and_walks_its_route => the_tank_fights_loots_its_kill_and_walks_its_route ["plugins.samples.the-tank-fights-loots-its-kill-and-walks-its-route"],
    scenario_the_tank_makes_a_route_in_the_game_and_walks_it_jumping_and_through_its_portal => the_tank_makes_a_route_in_the_game_and_walks_it_jumping_and_through_its_portal ["plugins.samples.the-tank-makes-a-route-in-the-game-and-walks-it-jumping-and-through-its-portal"],
    scenario_the_tank_answers_vtanks_route_and_jump_commands => the_tank_answers_vtanks_route_and_jump_commands ["plugins.samples.the-tank-answers-vtanks-route-and-jump-commands"],
    scenario_a_compiled_plugin_counts_what_the_same_lua_plugin_counts => a_compiled_plugin_counts_what_the_same_lua_plugin_counts ["plugins.packages.a-compiled-plugin-counts-what-the-same-lua-plugin-counts"],
    scenario_a_package_loads_whatever_signature_file_it_carries => a_package_loads_whatever_signature_file_it_carries ["plugins.packages.a-package-loads-whatever-signature-file-it-carries"],
    scenario_the_navigator_points_at_a_place_and_walks_there => the_navigator_points_at_a_place_and_walks_there ["plugins.samples.the-navigator-points-at-a-place-and-walks-there"],
    scenario_auto_login_enters_the_chosen_character_and_retries_while_it_is_still_in_the_world => auto_login_enters_the_chosen_character_and_retries_while_it_is_still_in_the_world ["plugins.samples.auto-login-enters-the-chosen-character-and-retries"],
    scenario_follow_brings_another_client_to_the_leader => follow_brings_another_client_to_the_leader ["plugins.samples.follow-brings-another-client-to-the-leader"],
    scenario_an_object_sent_again_while_held_is_still_loose_in_the_world => an_object_sent_again_while_held_is_still_loose_in_the_world ["plugins.objects.an-object-sent-again-while-held-is-still-loose-in-the-world"],
    scenario_a_plugin_reads_the_characters_fellowship_titles_augmentations_bars_and_options => a_plugin_reads_the_characters_fellowship_titles_augmentations_bars_and_options ["plugins.character.a-plugin-reads-the-characters-fellowship-titles-augmentations-bars-and-options"],
    scenario_a_plugin_calls_a_service_another_plugin_offers => a_plugin_calls_a_service_another_plugin_offers ["plugins.services.a-plugin-calls-a-service-another-plugin-offers"],
    scenario_a_file_the_player_picks_reaches_the_plugin_and_nothing_else_does => a_file_the_player_picks_reaches_the_plugin_and_nothing_else_does ["plugins.files.a-file-the-player-picks-reaches-the-plugin-and-nothing-else-does"],
    scenario_a_plugin_hides_and_moves_the_games_panels_and_lets_go_when_it_unloads => a_plugin_hides_and_moves_the_games_panels_and_lets_go_when_it_unloads ["plugins.ui.a-plugin-hides-and-moves-the-games-panels-and-lets-go-when-it-unloads"],
    scenario_a_plugin_reads_how_far_the_host_backs_each_capability => a_plugin_reads_how_far_the_host_backs_each_capability ["plugins.host.a-plugin-reads-how-far-the-host-backs-each-capability"],
}

/// A plugin audit message as the session hands it over: its type dword, then its payload.
fn ui_event<M: dereth_protocol::Message>(m: &M) -> SessionEvent {
    let mut w = dereth_protocol::archive::Writer::new();
    w.u32(M::OPCODE.0);
    m.write(&mut w).expect("the audit query writes");
    SessionEvent::UiEvent {
        opcode: M::OPCODE,
        blob: w.into_inner(),
    }
}

/// The server puts the character in a fellowship named Hunters, led by `leader` (id and name),
/// with the character and `fellows` (id and name) as its members.
fn fellowship(run: &mut PluginRun, leader: (u32, &str), fellows: &[(u32, &str)]) {
    use dereth_protocol::social::{Fellow, Fellowship, FellowshipFullUpdate, FellowshipLocks};
    let me = dereth_testkit::plugins::SCRIPTED_PLAYER;
    let fellow = |id: u32, name: &str| {
        (
            id,
            Fellow {
                name: name.into(),
                level: 10,
                ..Fellow::default()
            },
        )
    };
    let mut entries = vec![fellow(me, "Tester")];
    if leader.0 != me {
        entries.push(fellow(leader.0, leader.1));
    }
    for &(id, name) in fellows {
        entries.push(fellow(id, name));
    }
    run.server_says(&[ui_event(&FellowshipFullUpdate(Fellowship {
        members: dereth_protocol::archive::PackedHash {
            table_size: 16,
            entries,
        },
        name: "Hunters".into(),
        leader: dereth_primitives::ObjectId(leader.0),
        share_xp: 1,
        even_xp_split: 0,
        open_fellow: 1,
        locked: 0,
        fellows_departed: dereth_protocol::archive::PackedHash::default(),
        locks: FellowshipLocks::default(),
    }))]);
}

/// A system line and a fellowship line holding web addresses, a Dereth Network channel's line,
/// the world's echo of the player's own line to the channel, and a tell from a character, heard
/// by a plugin naming no permission: each line as its kind and its text.
fn a_line_reaches_a_plugin_as_the_player_reads_it() {
    use dereth_client_model::chat::text_type;
    use dereth_primitives::ObjectId;
    use dereth_protocol::comms::{
        CommunicationChannelBroadcastRecv, CommunicationHearDirectSpeech,
        CommunicationTextboxString,
    };
    let me = ObjectId(dereth_testkit::plugins::SCRIPTED_PLAYER);
    let tell = |sender: u32, name: &str, message: &str| {
        ui_event(&CommunicationHearDirectSpeech {
            message: message.into(),
            sender_name: name.into(),
            sender_id: ObjectId(sender),
            target_id: me,
            text_type: text_type::SPEECH_DIRECT,
            secret_flags: 0,
        })
    };
    let mut run = PluginRun::new();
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
                b"on('chat.line', function(e) print(e.kind .. '|' .. e.text) end)\n".to_vec(),
            ),
        ]
        .into(),
    });
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    run.server_says(&[
        ui_event(&CommunicationTextboxString {
            text: "Notes at https://example.com/notes.".into(),
            text_type: 0,
        }),
        ui_event(&CommunicationChannelBroadcastRecv {
            channel: 0x800,
            sender_name: "Alba".into(),
            message: "see (https://example.com/a?b=1)".into(),
        }),
        // A network channel's line, from its stand-in id, and the world's echo of the player's.
        tell(
            0x6000_0007,
            "group@channel",
            "Person@world: meet at https://example.com/b",
        ),
        ui_event(&CommunicationTextboxString {
            text: "You tell group@channel, \"on my way\"".into(),
            text_type: text_type::SPEECH_DIRECT_SEND,
        }),
        tell(0x5000_0002, "Alba", "a private word"),
    ]);
    run.advance(0.2);
    assert_eq!(
        run.console("test.listener"),
        [
            "default|Notes at https://example.com/notes.",
            "fellowship|[Fellowship] <Tell:IIDString:0:Alba>Alba<\\Tell> says, \"see (https://example.com/a?b=1)\"",
            "channel|[group] <Tell:IIDString:0:Person@world>Person@world<\\Tell> says, \"meet at https://example.com/b\"",
            "channel_sent|[group] You say, \"on my way\"",
            "tell|<Tell:IIDString:1342177282:Alba>Alba<\\Tell> tells you, \"a private word\"",
        ],
        "the addresses as written, the channel's lines as channel lines, and the tell as a tell"
    );
    note_asserted("plugins.chat.a-line-reaches-a-plugin-as-the-player-reads-it");
}

/// An action's promise settles on the answer to that action. After a vendor's window closes, the
/// server refuses a tell the character sent (the one told is not there: a vendor answered by
/// tell) while a use, a buy and a give are each waiting for their own answer: the refusal is the
/// tell's, and each still ends as the server answers it.
fn a_refusal_of_something_the_character_said_settles_no_action() {
    use dereth_protocol::comms::CommunicationWeenieError;
    use dereth_rules::weenie::item_type;
    use dereth_testkit::plugins::{ScriptedObject, ScriptedVendor, SCRIPTED_PLAYER};
    const VENDOR: u32 = 0x8000_0D00;
    const TAPER: u32 = 0x8000_0D01;
    const BREAD: u32 = 0x8000_0D02;
    const GIFT: u32 = 0x8000_0D03;
    const FRIEND: u32 = 0x8000_0D04;
    /// `CharacterNotAvailable`: the one a tell was sent to is not there.
    const NOT_THERE: u32 = 0x052B;
    let main = format!(
        r#"
local function act_on(name, p)
	task.spawn(function()
		print(name, pawait(p))
	end)
end
commands.add("open", "", function() act_on("open", act.use({VENDOR})) end)
commands.add("close", "", function() act_on("close", vendor.close()) end)
commands.add("buy", "", function() act_on("buy", vendor.buy({{ {{ id = {TAPER}, count = 5 }} }})) end)
commands.add("eat", "", function() act_on("eat", act.use({BREAD})) end)
commands.add("give", "", function() act_on("give", items.give({GIFT}, {FRIEND})) end)
"#
    );
    let package = Package {
        origin: "answers".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.answers\"\nname = \"Answers\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\n[permissions]\n\"act.interactive\" = \"Acts when typed to.\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into(),
    };
    let mut run = PluginRun::new();
    run.load(package);
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: VENDOR,
                name: "Tester the Shopkeeper".into(),
                obj_type: item_type::CREATURE,
                place: Some((42.2, 33.80001)),
                vendor: Some(ScriptedVendor {
                    buys: 0,
                    ..Default::default()
                }),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: TAPER,
                name: "Prismatic Taper".into(),
                obj_type: item_type::SPELL_COMPONENTS,
                container: Some(VENDOR),
                value: 5,
                max_stack: Some(1000),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: BREAD,
                name: "Bread".into(),
                obj_type: item_type::FOOD,
                container: Some(SCRIPTED_PLAYER),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: GIFT,
                name: "Token".into(),
                obj_type: item_type::MISC,
                container: Some(SCRIPTED_PLAYER),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: FRIEND,
                name: "Training Master".into(),
                obj_type: item_type::CREATURE,
                place: Some((42.2, 33.80002)),
                ..ScriptedObject::default()
            },
        ],
    );
    run.set_coins(1000);
    run.advance(0.5);
    let not_there = || {
        dereth_testkit::plugins::ui_event(&CommunicationWeenieError {
            error_type: NOT_THERE,
        })
    };
    run.type_line("/open");
    run.advance(1.0);
    run.type_line("/close");
    run.advance(1.0);
    // The vendor used again, a buy, a use and a give: each sent, and a frame later the tell's
    // refusal, before its own answer.
    for line in ["/open", "/buy", "/eat", "/give"] {
        run.type_line(line);
        run.advance(1.0 / 30.0);
        run.server_says(&[not_there()]);
        run.advance(2.0);
    }
    assert_eq!(
        run.console("test.answers"),
        ["open", "close", "open", "buy", "eat", "give"]
            .map(|name| format!("{name}\ttrue\tnil"))
            .to_vec()
    );
    note_asserted("plugins.actions.a-refusal-of-something-the-character-said-settles-no-action");
}

/// A teleport notice can arrive before the answer to the use that opened a portal.
/// The notice also arrives when a character simply walks through a portal.
fn a_teleport_notice_leaves_a_use_to_its_own_answer() {
    use dereth_protocol::comms::CommunicationWeenieError;
    use dereth_rules::weenie::item_type;
    use dereth_testkit::plugins::{ui_event, ScriptedObject};
    const PORTAL: u32 = 0x8000_0D05;
    let mut run = PluginRun::new();
    let main = format!(
        r#"
commands.add("go", "", function()
    task.spawn(function() print("go", pawait(act.use({PORTAL}))) end)
end)
"#
    );
    run.load(Package {
        origin: "portal".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.portal\"\nname = \"Portal\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\n[permissions]\n\"act.interactive\" = \"Use the portal.\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into(),
    });
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: PORTAL,
            name: "Gateway".to_owned(),
            obj_type: item_type::PORTAL,
            place: Some((42.2, 33.80001)),
            ..ScriptedObject::default()
        }],
    );
    run.advance(0.5);
    let notice = |error_type| ui_event(&CommunicationWeenieError { error_type });
    for too_soon in [false, true] {
        run.type_line("/go");
        run.advance(1.0 / 30.0);
        if too_soon {
            run.server_says(&[notice(0x003C), notice(0x04A7)]);
        } else {
            run.server_says(&[notice(0x003C)]);
        }
        run.advance(2.0);
    }
    assert_eq!(
        run.console("test.portal"),
        ["go\ttrue\tnil", "go\tfalse\trefused (0x04A7)"]
    );
    note_asserted("plugins.actions.a-teleport-notice-leaves-a-use-to-its-own-answer");
}

/// A friend add of a name no character has fails with the server's own words: as the game's own
/// server said them, in a transient line, or as a server that says them in chat does, in a line of
/// the default type. So does an add of the character itself, in the chat line the servers answer
/// it with. The same words with no add out settle nothing, and another transient line while an add
/// is out does not settle it.
fn a_friend_add_of_a_name_no_character_has_fails_with_the_servers_words() {
    use dereth_protocol::comms::{CommunicationTextboxString, CommunicationTransientString};
    use dereth_testkit::plugins::ui_event;
    const MAIN: &str = r#"
commands.add("add", "", function()
	task.spawn(function()
		print("add", pawait(social.friend_add("Nobody")))
	end)
end)
"#;
    let package = Package {
        origin: "friends".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.friends\"\nname = \"Friends\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), MAIN.as_bytes().to_vec()),
        ]
        .into(),
    };
    let mut run = PluginRun::new();
    run.load(package);
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    let transient = |text: &str| {
        ui_event(&CommunicationTransientString {
            text: text.to_owned(),
        })
    };
    let said = |text: &str| {
        ui_event(&CommunicationTextboxString {
            text: text.to_owned(),
            text_type: 0,
        })
    };
    // Each add sent, and a frame later the server's answer.
    let add = |run: &mut PluginRun, answer: SessionEvent| {
        run.type_line("/add");
        run.advance(1.0 / 30.0);
        run.server_says(&[answer]);
    };
    add(&mut run, transient("That character does not exist."));
    run.advance(1.0);
    add(&mut run, said("That character does not exist"));
    run.advance(1.0);
    add(
        &mut run,
        said("Sorry, but you can't be friends with yourself."),
    );
    run.advance(1.0);
    run.server_says(&[
        transient("That character does not exist."),
        said("That character does not exist"),
    ]);
    run.advance(1.0);
    assert_eq!(run.console("test.friends").len(), 3, "nothing more settled");
    add(&mut run, transient("You can't do that now."));
    run.advance(11.0);
    assert_eq!(
        run.console("test.friends"),
        [
            "add\tfalse\trefused (That character does not exist.)",
            "add\tfalse\trefused (That character does not exist)",
            "add\tfalse\trefused (Sorry, but you can't be friends with yourself.)",
            "add\tfalse\ttimeout",
        ]
        .map(str::to_owned)
        .to_vec()
    );
    note_asserted(
        "plugins.actions.a-friend-add-of-a-name-no-character-has-fails-with-the-servers-words",
    );
}

/// A fellowship recruit the client's own checks would not send fails at once, with nothing sent,
/// naming the check that stopped it: the character in no fellowship, or a target the client does
/// not know as a player, whether out of sight or one the world holds that is not a player.
fn a_fellowship_recruit_the_client_would_not_send_fails_naming_the_check_that_stopped_it() {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    const BOB: u32 = 0x5000_0002;
    const MONSTER: u32 = 0x8000_0C01;
    const OUT_OF_SIGHT: u32 = 0x5000_0BAD;
    let main = r#"
local function act_on(name, p)
	task.spawn(function()
		print(name, pawait(p))
	end)
end
commands.add("recruit", "", function(args) act_on("recruit", social.fellowship_recruit(tonumber(args))) end)
"#;
    let package = Package {
        origin: "fellows".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.fellows\"\nname = \"Fellows\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    };
    let mut run = PluginRun::new();
    run.load(package);
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: BOB,
                name: "Bob".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::PLAYER,
                place: Some((42.2, 33.80002)),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: MONSTER,
                name: "Drudge Skulker".into(),
                obj_type: item_type::CREATURE,
                place: Some((42.2, 33.80003)),
                ..ScriptedObject::default()
            },
        ],
    );
    run.advance(0.5);
    // In no fellowship: a recruit fails saying the character is in none.
    run.type_line(&format!("/recruit {BOB}"));
    run.advance(0.5);
    // In a fellowship: a target the client doesn't know as a player fails saying it is not one,
    // out of sight or one the world holds that is not a player.
    fellowship(&mut run, (SCRIPTED_PLAYER, "Tester"), &[]);
    run.type_line(&format!("/recruit {OUT_OF_SIGHT}"));
    run.advance(0.5);
    run.type_line(&format!("/recruit {MONSTER}"));
    run.advance(0.5);
    assert_eq!(
        run.console("test.fellows"),
        [
            "recruit\tfalse\trefused by the client (not in a fellowship)",
            "recruit\tfalse\trefused by the client (not a player)",
            "recruit\tfalse\trefused by the client (not a player)",
        ]
        .map(str::to_owned)
        .to_vec()
    );
    note_asserted(
        "plugins.actions.a-fellowship-recruit-the-client-would-not-send-fails-naming-the-check-that-stopped-it",
    );
}

/// A fellowship leadership the client's own checks would not send fails at once, with nothing
/// sent, naming the check that stopped it: the character in no fellowship, the leadership of the
/// character itself in a fellowship led by another, or of one not in the character's fellowship.
fn a_fellowship_leadership_the_client_would_not_send_fails_naming_the_check_that_stopped_it() {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    const BOB: u32 = 0x5000_0002;
    const CAROL: u32 = 0x5000_0003;
    let main = r#"
local function act_on(name, p)
	task.spawn(function()
		print(name, pawait(p))
	end)
end
commands.add("leader", "", function(args) act_on("leader", social.fellowship_leader(tonumber(args))) end)
"#;
    let package = Package {
        origin: "fellows".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.fellows\"\nname = \"Fellows\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    };
    let mut run = PluginRun::new();
    run.load(package);
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: BOB,
                name: "Bob".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::PLAYER,
                place: Some((42.2, 33.80002)),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: CAROL,
                name: "Carol".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::PLAYER,
                place: Some((42.2, 33.80003)),
                ..ScriptedObject::default()
            },
        ],
    );
    run.advance(0.5);
    // In no fellowship: a leadership fails saying the character is in none.
    run.type_line(&format!("/leader {BOB}"));
    run.advance(0.5);
    // In a fellowship led by Bob: the character itself fails saying so, and one not in the
    // fellowship fails saying it is not a member.
    fellowship(&mut run, (BOB, "Bob"), &[]);
    run.type_line(&format!("/leader {SCRIPTED_PLAYER}"));
    run.advance(0.5);
    run.type_line(&format!("/leader {CAROL}"));
    run.advance(0.5);
    assert_eq!(
        run.console("test.fellows"),
        [
            "leader\tfalse\trefused by the client (not in a fellowship)",
            "leader\tfalse\trefused by the client (the character itself)",
            "leader\tfalse\trefused by the client (not a member)",
        ]
        .map(str::to_owned)
        .to_vec()
    );
    note_asserted(
        "plugins.actions.a-fellowship-leadership-the-client-would-not-send-fails-naming-the-check-that-stopped-it",
    );
}

/// A refusal of the action itself still fails it, with the reason the server gave: a buy refused
/// naming the item bought, or refused whole (the server's failed save of the character, its reason
/// with the acknowledgement); a sale refused naming the item sold; a use on a target refused
/// naming the target; a trade add refused naming the item; a cast refused outright.
fn a_refusal_of_the_action_itself_fails_it_with_its_reason() {
    use dereth_protocol::comms::CommunicationWeenieError;
    use dereth_protocol::objects::{CharacterServerSaysAttemptFailed, ItemUseDone};
    use dereth_protocol::trade::{TradeRegisterTrade, TradeTradeFailure};
    use dereth_rules::weenie::item_type;
    use dereth_testkit::plugins::{ui_event, ScriptedObject, ScriptedVendor, SCRIPTED_PLAYER};
    const VENDOR: u32 = 0x8000_0D10;
    const TAPER: u32 = 0x8000_0D11;
    const DAGGER: u32 = 0x8000_0D12;
    const KIT: u32 = 0x8000_0D13;
    const GIFT: u32 = 0x8000_0D14;
    const FRIEND: u32 = 0x8000_0D15;
    const WAND: u32 = 0x8000_0D16;
    let main = format!(
        r#"
local fight = require("dereth.combat")
local function act_on(name, p)
	task.spawn(function()
		print(name, pawait(p))
	end)
end
commands.add("open", "", function() act_on("open", act.use({VENDOR})) end)
commands.add("buy", "", function() act_on("buy", vendor.buy({{ {{ id = {TAPER}, count = 5 }} }})) end)
commands.add("sell", "", function() act_on("sell", vendor.sell({{ {DAGGER} }})) end)
commands.add("close", "", function() act_on("close", vendor.close()) end)
commands.add("useon", "", function() act_on("useon", act.use_on({KIT}, {FRIEND})) end)
commands.add("trade", "", function() act_on("trade", trade.add({GIFT})) end)
commands.add("magic", "", function() task.spawn(function() print("magic", fight.ready_magic()) end) end)
commands.add("cast", "", function() act_on("cast", magic.cast(1)) end)
"#
    );
    let package = Package {
        origin: "own".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.own\"\nname = \"Own\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\n[permissions]\n\"act.interactive\" = \"Acts when typed to.\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into(),
    };
    let held = |id: u32, name: &str, obj_type: u32| ScriptedObject {
        id,
        name: name.into(),
        obj_type,
        container: Some(SCRIPTED_PLAYER),
        value: 50,
        ..ScriptedObject::default()
    };
    let mut run = PluginRun::new();
    run.load(package);
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: VENDOR,
                name: "Tester the Shopkeeper".into(),
                obj_type: item_type::CREATURE,
                place: Some((42.2, 33.80001)),
                vendor: Some(ScriptedVendor {
                    buys: item_type::MELEE_WEAPON,
                    ..Default::default()
                }),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: TAPER,
                name: "Prismatic Taper".into(),
                obj_type: item_type::SPELL_COMPONENTS,
                container: Some(VENDOR),
                value: 5,
                max_stack: Some(1000),
                ..ScriptedObject::default()
            },
            held(DAGGER, "Rusty Dagger", item_type::MELEE_WEAPON),
            held(KIT, "Healing Kit", item_type::MISC),
            held(GIFT, "Token", item_type::MISC),
            ScriptedObject {
                locations: Some(0x0100_0000),
                ..held(WAND, "Wand", item_type::CASTER)
            },
            ScriptedObject {
                id: FRIEND,
                name: "Friend".into(),
                obj_type: item_type::CREATURE,
                place: Some((42.2, 33.80002)),
                ..ScriptedObject::default()
            },
        ],
    );
    run.set_coins(1000);
    run.advance(0.5);
    let attempt = |object: u32, reason: u32| {
        ui_event(&CharacterServerSaysAttemptFailed {
            object: dereth_primitives::ObjectId(object),
            reason,
        })
    };
    // Each action sent, and a frame later its refusal, before anything else answers it.
    let act = |run: &mut PluginRun, line: &str, refusal: Vec<_>| {
        run.type_line(line);
        run.advance(1.0 / 30.0);
        if !refusal.is_empty() {
            run.server_says(&refusal);
        }
        run.advance(2.0);
    };
    act(&mut run, "/open", Vec::new());
    act(&mut run, "/buy", vec![attempt(TAPER, 0x002A)]);
    act(
        &mut run,
        "/buy",
        vec![
            attempt(SCRIPTED_PLAYER, 0),
            ui_event(&ItemUseDone {
                failure_type: 0x001D,
            }),
        ],
    );
    act(&mut run, "/sell", vec![attempt(DAGGER, 0x002B)]);
    act(&mut run, "/useon", vec![attempt(FRIEND, 0x002C)]);
    run.server_says(&[ui_event(&TradeRegisterTrade {
        initiator: dereth_primitives::ObjectId(SCRIPTED_PLAYER),
        partner: dereth_primitives::ObjectId(FRIEND),
        stamp: 1.0,
    })]);
    act(
        &mut run,
        "/trade",
        vec![ui_event(&TradeTradeFailure {
            item: dereth_primitives::ObjectId(GIFT),
            reason: 0x002D,
        })],
    );
    act(&mut run, "/magic", Vec::new());
    act(
        &mut run,
        "/cast",
        vec![ui_event(&CommunicationWeenieError { error_type: 0x0401 })],
    );
    assert_eq!(
        run.console("test.own"),
        [
            "open\ttrue\tnil",
            "buy\tfalse\trefused (0x002A)",
            "buy\tfalse\trefused (0x001D)",
            "sell\tfalse\trefused (0x002B)",
            "useon\tfalse\trefused (0x002C)",
            "trade\tfalse\trefused (0x002D)",
            "magic\ttrue\tnil",
            "cast\tfalse\trefused (0x0401)",
        ]
        .map(str::to_owned)
        .to_vec()
    );
    note_asserted("plugins.actions.a-refusal-of-the-action-itself-fails-it-with-its-reason");
}

/// A plugin that casts when typed to: `/cast` a spell of the character's, `/wand` the wielded wand's
/// own at a friend. Its answers are in the console of `test.casts`; the character is in the magic
/// stance.
fn a_run_that_casts() -> PluginRun {
    use dereth_rules::weenie::item_type;
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    const WAND: u32 = 0x8000_0D20;
    const FRIEND: u32 = 0x8000_0D21;
    let main = format!(
        r#"
local fight = require("dereth.combat")
local function act_on(name, p)
	task.spawn(function()
		print(name, pawait(p))
	end)
end
commands.add("magic", "", function() task.spawn(function() print("magic", fight.ready_magic()) end) end)
commands.add("cast", "", function() act_on("cast", magic.cast(1)) end)
commands.add("wand", "", function() act_on("wand", act.use_on({WAND}, {FRIEND})) end)
"#
    );
    let mut run = PluginRun::new();
    run.load(Package {
        origin: "casts".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.casts\"\nname = \"Casts\"\nversion = \"1.0.0\"\napi = \"0.7\"\n\n[permissions]\n\"act.interactive\" = \"Casts when typed to.\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.into_bytes()),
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
                locations: Some(0x0100_0000),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: FRIEND,
                name: "Friend".into(),
                obj_type: item_type::CREATURE,
                place: Some((42.2, 33.80002)),
                ..ScriptedObject::default()
            },
        ],
    );
    run.advance(0.5);
    run.type_line("/magic");
    run.advance(2.0);
    run
}

/// The character heard saying a spell's words.
fn spell_words() -> dereth_client_net::client_session::SessionEvent {
    dereth_testkit::plugins::ui_event(&dereth_protocol::comms::CommunicationHearSpeech {
        message: "Malar Cazael".into(),
        sender_name: "Tester".into(),
        sender_id: dereth_primitives::ObjectId(dereth_testkit::plugins::SCRIPTED_PLAYER),
        text_type: dereth_client_model::chat::text_type::SPELLCASTING,
    })
}

/// A cast the server refuses once the character has said its words ends twice: with the refusal, and
/// with no error a second later. The next cast is not sent before that second end, which would
/// answer it, nor kept waiting for good when none comes; one refused before the words waits for
/// nothing. A wand's own spell has no words, so the wait follows its refusal all the same.
fn a_cast_behind_one_refused_after_its_windup_waits_for_the_servers_second_end() {
    use dereth_protocol::objects::ItemUseDone;
    use dereth_testkit::plugins::ui_event;
    /// `MissileOutOfRange`: the target is out of the spell's reach.
    const OUT_OF_REACH: u32 = 0x0550;
    let frame = 1.0 / 30.0;
    let casts = |run: &PluginRun| run.sent().iter().filter(|s| s.starts_with("cast ")).count();
    let mut run = a_run_that_casts();
    let refused = |run: &mut PluginRun, ask: &str, words: bool| {
        run.fail_casts([OUT_OF_REACH]);
        run.type_line(ask);
        run.advance(frame);
        if words {
            run.server_says(&[spell_words()]);
        }
        run.advance(0.2);
    };
    // The second end comes: the next cast goes then, and is answered by its own end.
    refused(&mut run, "/cast", true);
    let before = casts(&run);
    run.fail_casts([0x0402]);
    run.type_line("/cast");
    run.advance(0.8);
    assert_eq!(casts(&run), before, "sent before the server was done");
    run.server_says(&[ui_event(&ItemUseDone { failure_type: 0 })]);
    run.advance(0.5);
    assert_eq!(casts(&run), before + 1);
    // None comes: the next cast goes all the same.
    refused(&mut run, "/cast", true);
    let before = casts(&run);
    run.type_line("/cast");
    run.advance(1.0);
    assert_eq!(casts(&run), before);
    run.advance(2.0);
    assert_eq!(
        casts(&run),
        before + 1,
        "a second end that never comes holds nothing up for good"
    );
    // Refused before the words: nothing more is owed.
    refused(&mut run, "/cast", false);
    let before = casts(&run);
    run.type_line("/cast");
    run.advance(0.5);
    assert_eq!(casts(&run), before + 1);
    assert_eq!(
        run.console("test.casts"),
        [
            "magic\ttrue\tnil",
            "cast\tfalse\tfailed (0x0550)",
            "cast\tfalse\tfailed (0x0402)",
            "cast\tfalse\tfailed (0x0550)",
            "cast\ttrue\tnil",
            "cast\tfalse\tfailed (0x0550)",
            "cast\ttrue\tnil",
        ]
        .map(str::to_owned)
        .to_vec()
    );
    // A wand's own spell, refused.
    run.type_line("/wand");
    run.advance(frame);
    run.server_says(&[ui_event(&ItemUseDone {
        failure_type: OUT_OF_REACH,
    })]);
    let before = casts(&run);
    run.type_line("/cast");
    run.advance(0.05);
    assert_eq!(casts(&run), before);
    run.advance(3.0);
    assert_eq!(casts(&run), before + 1);
    assert_eq!(
        run.console("test.casts")[7..],
        ["wand\tfalse\tfailed (0x0550)", "cast\ttrue\tnil"].map(str::to_owned)
    );
    note_asserted("plugins.actions.a-cast-behind-one-refused-after-its-windup-waits-for-the-servers-second-end");
}

/// A server that refuses a cast says so before it acknowledges it, and the acknowledgement itself
/// has no error: in words (a transient line) or as an error. A line that comes once the character
/// has said the spell's words, or that a link was made, is no refusal.
fn a_cast_the_server_refuses_in_words_fails_with_them() {
    use dereth_protocol::comms::{CommunicationTransientString, CommunicationWeenieError};
    use dereth_protocol::objects::ItemUseDone;
    use dereth_testkit::plugins::ui_event;
    let mut run = a_run_that_casts();
    let line = |text: &str| ui_event(&CommunicationTransientString { text: text.into() });
    let error = |error_type: u32| ui_event(&CommunicationWeenieError { error_type });
    let done = || ui_event(&ItemUseDone { failure_type: 0 });
    // Each asked for, and what the server says a frame later, before its own answer comes.
    for (ask, said) in [
        ("/cast", vec![vec![line("No spell for them."), done()]]),
        ("/cast", vec![vec![line("Not on them.")], vec![done()]]),
        ("/cast", vec![vec![error(0x03FF), done()]]),
        (
            "/cast",
            vec![
                vec![spell_words()],
                vec![line("You're exhausted!")],
                vec![done()],
            ],
        ),
        (
            "/cast",
            vec![
                vec![line("Someone is busy.")],
                vec![spell_words()],
                vec![done()],
            ],
        ),
        ("/cast", vec![vec![error(0x04A1)], vec![done()]]),
        ("/cast", vec![vec![done()]]),
        ("/wand", vec![vec![line("Not with a wand."), done()]]),
        ("/wand", vec![vec![done()]]),
    ] {
        run.type_line(ask);
        run.advance(1.0 / 30.0);
        for events in said {
            run.server_says(&events);
        }
        run.advance(2.0);
    }
    assert_eq!(
        run.console("test.casts"),
        [
            "magic\ttrue\tnil",
            "cast\tfalse\trefused (No spell for them.)",
            "cast\tfalse\trefused (Not on them.)",
            "cast\tfalse\trefused (0x03FF)",
            "cast\ttrue\tnil",
            "cast\ttrue\tnil",
            "cast\ttrue\tnil",
            "cast\ttrue\tnil",
            "wand\tfalse\trefused (Not with a wand.)",
            "wand\ttrue\tnil",
        ]
        .map(str::to_owned)
        .to_vec()
    );
    note_asserted("plugins.actions.a-cast-the-server-refuses-in-words-fails-with-them");
}

/// The sample plugins that ship with the client, together in a scripted world: each loads, and the
/// looter, clicked with a corpse selected, opens it and keeps the pyreals and the gem its profile
/// keeps and leaves the dagger, while ID Notices appraises what the corpse held and reports the
/// valuable gem.
fn the_looter_keeps_what_its_profile_keeps_and_id_notices_reports_it() {
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    const CORPSE: u32 = 0x8000_0100;
    let samples = dereth_testkit::conformance::workspace_root().join("dereth/plugins");
    let mut run = PluginRun::new();
    run.load(read_package(&samples.join("looter")));
    run.load(read_package(&samples.join("id-notices")));
    run.load(read_package(&samples.join("trackers")));
    let item = |id: u32, name: &str, obj_type: u32, value: u32| ScriptedObject {
        id,
        name: name.into(),
        obj_type,
        container: Some(CORPSE),
        value,
        ..ScriptedObject::default()
    };
    use dereth_rules::weenie::{bitfield, item_type};
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: CORPSE,
                name: "Corpse of a Drudge".into(),
                obj_type: item_type::CONTAINER,
                bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
                ..ScriptedObject::default()
            },
            item(0x8000_0101, "Pyreal", item_type::MONEY, 100),
            item(0x8000_0102, "Opal", item_type::GEM, 6000),
            item(0x8000_0103, "Rusty Dagger", item_type::MELEE_WEAPON, 5),
        ],
    );
    run.select(CORPSE);
    for id in [
        "network.dereth.looter",
        "network.dereth.idnotices",
        "network.dereth.trackers",
    ] {
        assert_eq!(run.status(id), "running", "{id}: {:?}", run.console(id));
    }
    run.click("network.dereth.looter", "main.loot");
    run.advance(4.0);
    let kept = [0x8000_0101, 0x8000_0102].map(|i| run.container_of(i));
    let left = run.container_of(0x8000_0103);
    let printed = run.printed();
    let ui = run.ui_dump();
    assert_eq!(
        kept,
        [Some(SCRIPTED_PLAYER); 2],
        "the pyreals and the gem are in the pack (console {:?})",
        run.console("network.dereth.looter")
    );
    assert_eq!(left, Some(CORPSE), "the dagger stays in the corpse");
    assert!(
        printed.iter().any(|l| l == "[ID] Opal: worth 6000"),
        "ID Notices reported the gem: {printed:?}"
    );
    assert!(
        ui.contains("status text=\"Kept 2 of 3.\""),
        "the looter's window says what it kept:\n{ui}"
    );
    note_asserted(
        "plugins.samples.the-looter-keeps-what-its-profile-keeps-and-id-notices-reports-it",
    );
}

fn a_world_with_no_policy_allows_every_kind_of_automation() {
    let mut run = PluginRun::new();
    let open = run.host().policy().clone();
    assert!(!open.published);
    for d in dereth_plugin_api::AutoDomain::ALL {
        assert!(open.allows(d, false), "{d:?} without a gesture");
    }
    assert!(open.allows_session(false));
    let closed = dereth_plugin_api::WorldPolicy::published(std::collections::BTreeMap::new());
    for d in dereth_plugin_api::AutoDomain::ALL {
        assert!(!closed.allows(d, true), "{d:?} denied when not named");
    }
    note_asserted("plugins.policy.a-world-with-no-policy-allows-every-kind-of-automation");
}

fn samples() -> std::path::PathBuf {
    dereth_testkit::conformance::workspace_root().join("dereth/plugins")
}

/// The sample plugins, found as a fresh install finds them: each listed disabled and none loaded;
/// one enabled by command loads and answers its own command; the panel lists the rest disabled,
/// and its Enable loads the one chosen.
fn a_found_plugin_is_listed_off_until_the_player_ticks_it() {
    let found: Vec<Package> = ["xp-meter", "tank", "trackers", "navigator"]
        .iter()
        .map(|f| read_package(&samples().join(f)))
        .collect();
    let mut run = PluginRun::new().with_found(found);
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    assert!(
        run.host().plugins().is_empty(),
        "none loaded: {:?}",
        run.host().plugins()
    );
    run.type_line("/plugin list");
    run.advance(0.2);
    let printed = run.printed();
    for id in [
        "network.dereth.xpmeter",
        "network.dereth.tank",
        "network.dereth.trackers",
        "network.dereth.navigator",
    ] {
        assert!(
            printed
                .iter()
                .any(|l| l.contains(id) && l.contains(&format!("disabled (/plugin enable {id})"))),
            "{id} listed disabled: {printed:#?}"
        );
    }
    run.type_line("/plugin enable network.dereth.xpmeter");
    run.advance(0.5);
    run.type_line("/xp");
    run.advance(0.2);
    let loaded: Vec<String> = run.host().plugins().into_iter().map(|p| p.id).collect();
    assert_eq!(loaded, ["network.dereth.xpmeter"]);
    assert!(
        run.printed()
            .iter()
            .any(|l| l.starts_with("XP this session:")),
        "{:#?}",
        run.printed()
    );
    // The panel: the loaded plugin first, then the three that are disabled; the trackers enabled
    // by its button.
    run.type_line("/plugin");
    run.advance(0.2);
    let panel = run
        .host()
        .window("dereth.plugins", "panel")
        .map(|w| w.tree.dump())
        .unwrap_or_default();
    assert!(
        panel.contains(r#""text":"\"Trackers\""},"0.3.0","disabled"]"#)
            && panel.contains("\"Enable\""),
        "{panel}"
    );
    let row = 1
        + 1
        + run
            .host()
            .found()
            .iter()
            .filter(|b| !b.on)
            .position(|b| b.id == "network.dereth.trackers")
            .expect("listed");
    run.host()
        .ui_input(
            "dereth.plugins",
            "panel",
            dereth_plugin_host::UiInput::Select {
                node: "plugins".into(),
                rows: vec![i64::try_from(row).expect("small")],
                column: None,
            },
        )
        .expect("chosen");
    run.host()
        .ui_input(
            "dereth.plugins",
            "panel",
            dereth_plugin_host::UiInput::Click {
                node: "enable".into(),
            },
        )
        .expect("clicked");
    run.advance(0.5);
    let loaded: Vec<String> = run.host().plugins().into_iter().map(|p| p.id).collect();
    assert_eq!(
        loaded,
        ["network.dereth.xpmeter", "network.dereth.trackers"]
    );
    assert!(run
        .host()
        .found()
        .iter()
        .all(|b| b.on == (b.id == "network.dereth.xpmeter" || b.id == "network.dereth.trackers")));
    note_asserted("plugins.load.a-found-plugin-is-listed-off-until-the-player-ticks-it");
}

/// The Navigator sample: `/nav` with coordinates makes them the destination, a world marker and
/// a map marker on the place and no arrow, the window naming it; `/nav go` walks there.
fn the_navigator_points_at_a_place_and_walks_there() {
    let mut run = PluginRun::new();
    run.load(read_package(&samples().join("navigator")));
    run.scripted_world("Tester", Vec::new());
    run.type_line("/nav 42.2N, 33.9E");
    run.advance(0.5);
    let overlays = run.overlays();
    assert!(
        overlays.contains("world network.dereth.navigator")
            && overlays.contains("map network.dereth.navigator")
            && !overlays.contains("arrow network.dereth.navigator"),
        "the markers are up, and no arrow:\n{overlays}"
    );
    assert!(
        run.ui_dump()
            .contains("Destination: 42.2N 33.9E (42.2N 33.9E)"),
        "the window names the destination:\n{}",
        run.ui_dump()
    );
    run.type_line("/nav go");
    run.advance(10.0);
    let (ns, ew, _) = run.player_place().expect("placed");
    assert!(
        (ns - 42.2).abs() < 0.02 && (ew - 33.9).abs() < 0.02,
        "walked to the place: {ns} {ew}"
    );
    assert!(
        run.printed()
            .iter()
            .any(|l| l == "[Nav] Arrived at 42.2N 33.9E."),
        "{:?}",
        run.printed()
    );
    note_asserted("plugins.samples.the-navigator-points-at-a-place-and-walks-there");
}

/// The Auto-login sample: set in the world, it logs the chosen character in at the next character
/// list, tries again while the server says it is still in the world, and types the listed command
/// after login.
fn auto_login_enters_the_chosen_character_and_retries_while_it_is_still_in_the_world() {
    use dereth_testkit::plugins::ScriptedPregame;
    let mut run = PluginRun::new();
    run.load(read_package(&samples().join("autologin")));
    run.scripted_pregame(ScriptedPregame {
        characters: vec![(0x5000_0001, "Alpha".into()), (0x5000_0002, "Bravo".into())],
        still_in_world: vec!["Bravo".into()],
        objects: Vec::new(),
    });
    run.log_on("Alpha");
    run.advance(0.5);
    run.type_line("/autologin set Bravo");
    run.type_line("/autologin cmd add /em waves");
    run.type_line("/autologin next");
    run.advance(12.0);
    assert_eq!(
        run.moves(),
        ["log_on Alpha", "log_off", "log_on Bravo", "log_on Bravo"],
        "console {:?}",
        run.console("network.dereth.autologin")
    );
    let console = run.console("network.dereth.autologin");
    assert!(
        console.contains(&"login refused\tBravo\tcharacter_in_world".to_owned())
            && console.contains(&"logged in as\tBravo".to_owned()),
        "{console:?}"
    );
    assert!(
        run.sent()
            .iter()
            .any(|s| s.contains("Emote") || s.contains("emote")),
        "the command was typed after login: {:?}",
        run.sent()
    );
    note_asserted("plugins.samples.auto-login-enters-the-chosen-character-and-retries");
}

/// The Follow sample on two clients: the follower, told to follow the leading character, closes on
/// it as it moves.
fn follow_brings_another_client_to_the_leader() {
    use dereth_plugin_host::LocalBus;
    use dereth_testkit::plugins::ScriptedObject;
    const LEADER: u32 = 0x5000_0002;
    let bus = LocalBus::new();
    let mut leader = PluginRun::new()
        .with_peers(Box::new(bus.endpoint()))
        .with_player_id(LEADER);
    let mut follower = PluginRun::new().with_peers(Box::new(bus.endpoint()));
    leader.load(read_package(&samples().join("follow")));
    follower.load(read_package(&samples().join("follow")));
    leader.scripted_world("Leader", Vec::new());
    follower.scripted_world(
        "Follower",
        vec![ScriptedObject {
            id: LEADER,
            name: "Leader".into(),
            obj_type: dereth_rules::weenie::item_type::CREATURE,
            place: Some((42.25, 33.8)),
            ..ScriptedObject::default()
        }],
    );
    leader.type_line("/follow lead");
    follower.type_line("/follow Leader");
    for step in 0..40 {
        leader.advance(0.25);
        follower.advance(0.25);
        if step == 20 {
            follower.move_object(LEADER, 42.25, 33.85);
        }
    }
    let (ns, ew, _) = follower.player_place().expect("placed");
    let d = (((ns - 42.25) * 240.0).powi(2) + ((ew - 33.85) * 240.0).powi(2)).sqrt();
    assert!(
        d <= 4.5,
        "the follower is within range of the leader: {d:.1} m ({:?})",
        follower.moves()
    );
    note_asserted("plugins.samples.follow-brings-another-client-to-the-leader");
}

/// The test suite's compiled plugin (the XP Meter compiled from Rust to WebAssembly) and the Lua
/// XP Meter, loaded together over a recorded session, answer their commands (`/xpc` and `/xp`)
/// with the same line and show the same total in their windows.
fn a_compiled_plugin_counts_what_the_same_lua_plugin_counts() {
    let mut run = PluginRun::new();
    run.load(read_package(&samples().join("xp-meter")));
    run.load(read_package(&compiled_fixture().join("package")));
    run.login("long-solo-play", Some("+Aldric"));
    run.advance(1050.0);
    // Both asked in the same frame, so both measure the rate at the same moment.
    run.type_line("/xp");
    run.type_line("/xpc");
    run.advance(0.5);
    let answers: Vec<String> = run
        .printed()
        .into_iter()
        .filter(|l| l.starts_with("XP this session:"))
        .collect();
    assert_eq!(answers.len(), 2, "{:?}", run.printed());
    assert!(
        answers[0].starts_with("XP this session: 23,651 in "),
        "{}",
        answers[0]
    );
    assert_eq!(answers[0], answers[1]);
    let ui = run.ui_dump();
    assert_eq!(
        ui.matches("text=\"23,651\"").count(),
        2,
        "both windows show the total:\n{ui}"
    );
    note_asserted("plugins.packages.a-compiled-plugin-counts-what-the-same-lua-plugin-counts");
}

/// The compiled plugin the tests run: its package and the Rust crate it is built from.
fn compiled_fixture() -> std::path::PathBuf {
    dereth_testkit::conformance::workspace_root()
        .join("dereth/testkit/tests/fixtures/compiled-plugin")
}

/// A package carrying a `plugin.sig` file loads as any other: the file is just a file in it, read
/// by no one, whatever it holds.
fn a_package_loads_whatever_signature_file_it_carries() {
    let with = |text: &str| {
        let mut p = read_package(&samples().join("xp-meter"));
        p.files
            .insert("plugin.sig".into(), text.as_bytes().to_vec());
        p
    };
    let mut run = PluginRun::new();
    run.load(with("key = \"00\"\nsignature = \"00\"\n"));
    let listed = run.host().plugins();
    assert_eq!(listed.len(), 1, "{:?}", run.printed());
    assert_eq!(listed[0].status, "running");
    run.host().request_unload("network.dereth.xpmeter");
    run.frame();
    run.load(with("not even TOML"));
    assert_eq!(run.host().plugins().len(), 1, "{:?}", run.printed());
    note_asserted("plugins.packages.a-package-loads-whatever-signature-file-it-carries");
}

/// The Tank sample's loop in a scripted world: it closes on the monster in range and attacks it;
/// when the monster falls and its corpse appears it counts the kill, walks to the corpse, opens it
/// and keeps what its loot profile keeps; with nothing left it walks its route.
fn the_tank_fights_loots_its_kill_and_walks_its_route() {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::ScriptedObject;
    const MONSTER: u32 = 0x8000_0080;
    const CORPSE: u32 = 0x8000_0081;
    const GEM: u32 = 0x8000_0082;
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: MONSTER,
            name: "Drudge Skulker".into(),
            obj_type: item_type::CREATURE,
            bitfield: bitfield::ATTACKABLE,
            place: Some((42.2, 33.85)),
            ..ScriptedObject::default()
        }],
    );
    run.type_line("/tank route holtburg-loop.nav");
    run.type_line("/tank profile basic.utl");
    run.type_line("/tank start");
    run.advance(15.0);
    let sent = run.sent();
    assert!(
        sent.iter()
            .any(|s| s == &format!("melee_attack {MONSTER:#x}")),
        "a swing at the monster: {sent:?} (console {:?})",
        run.console("network.dereth.tank")
    );
    // The monster falls where it stood, and its corpse holds a gem.
    run.remove(MONSTER);
    run.spawn(vec![
        ScriptedObject {
            id: CORPSE,
            name: "Corpse of Drudge Skulker".into(),
            obj_type: item_type::CONTAINER,
            bitfield: bitfield::CORPSE | bitfield::OPENABLE | bitfield::STUCK,
            place: Some((42.2, 33.85)),
            ..ScriptedObject::default()
        },
        ScriptedObject {
            id: GEM,
            name: "Black Garnet".into(),
            obj_type: item_type::GEM,
            container: Some(CORPSE),
            value: 500,
            ..ScriptedObject::default()
        },
    ]);
    run.advance(20.0);
    let console = run.console("network.dereth.tank");
    let said = |s: &str| console.iter().any(|l| l.contains(s));
    assert!(said("killed Drudge Skulker (1 so far)"), "{console:#?}");
    assert!(said("kept Black Garnet"), "{console:#?}");
    assert_eq!(
        run.container_of(GEM),
        Some(0x5000_0001),
        "the gem is in the pack"
    );
    assert!(said("route: starting at waypoint"), "{console:#?}");
    note_asserted("plugins.samples.the-tank-fights-loots-its-kill-and-walks-its-route");
}

/// The Tank by its monster list: of three monsters in range it leaves the one set to be left alone
/// (though it is nearest) and fights the one of highest priority first; holding a caster, it casts
/// the debuff the list asks for on it, then its attack spell.
fn the_tank_fights_by_its_monster_list_with_debuffs_and_spells() {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    const RAT: u32 = 0x8000_0090;
    const SKULKER: u32 = 0x8000_0091;
    const PROWLER: u32 = 0x8000_0092;
    const WAND: u32 = 0x8000_0093;
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    let monster = |id: u32, name: &str, ew: f64| ScriptedObject {
        id,
        name: name.into(),
        obj_type: item_type::CREATURE,
        bitfield: bitfield::ATTACKABLE,
        place: Some((42.2, ew)),
        ..ScriptedObject::default()
    };
    run.scripted_world(
        "Tester",
        vec![
            monster(RAT, "Rat", 33.8001),
            monster(SKULKER, "Drudge Skulker", 33.8002),
            monster(PROWLER, "Drudge Prowler", 33.8003),
            ScriptedObject {
                id: WAND,
                name: "Wand".into(),
                obj_type: item_type::CASTER,
                container: Some(SCRIPTED_PLAYER),
                locations: Some(0x0100_0000),
                ..ScriptedObject::default()
            },
        ],
    );
    for line in [
        "/tank set EnableNav false",
        "/tank set Weapon Wand",
        "/tank monster priority -1 Rat",
        "/tank monster priority 0 Drudge Skulker",
        "/tank monster priority 3 Drudge Prowler",
        "/tank monster imperil on Drudge Prowler",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(15.0);
    let sent = run.sent();
    let console = run.console("network.dereth.tank");
    // The scripted spell table carries no component formulas, so a cast goes out with the target
    // selected rather than named (`cast <spell>`); the console says on whom.
    let at = |s: &str| sent.iter().position(|x| x == s);
    let imperil = at("cast 23");
    let bolt = at("cast 27");
    assert!(
        imperil.is_some() && bolt.is_some() && imperil < bolt,
        "the debuff, then the bolt: {sent:?} (console {console:#?})"
    );
    assert!(
        console
            .iter()
            .any(|l| l.ends_with("Imperil Other I on Drudge Prowler")),
        "{console:#?}"
    );
    assert!(
        !sent.iter().any(|s| s.contains(&format!("{RAT:#x}"))),
        "the rat is left alone: {sent:?}"
    );
    let first_target = console
        .iter()
        .find(|l| l.contains("target "))
        .cloned()
        .unwrap_or_default();
    assert!(first_target.contains("Drudge Prowler"), "{console:#?}");
    note_asserted("plugins.samples.the-tank-fights-by-its-monster-list-with-debuffs-and-spells");
}

/// The Tank sent to hunt somewhere far travels there by a journey (here through a portal), says
/// so in its log, and runs its loop where it arrived; a route's far waypoint is reached the same way.
/// Told to hunt somewhere else while it runs, it travels there at its next step.
fn the_tank_travels_to_its_hunting_place_and_hunts_there() {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    use dereth_testkit::scripted_travel::ScriptedPortal;
    const SKULKER: u32 = 0x8000_0091;
    const WAND: u32 = 0x8000_0093;
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    let place = |ns: f64, ew: f64| {
        dereth_plugin_host::places::from_coords(ns, ew, 0.0).expect("on the map")
    };
    run.scripted_portals(
        &[ScriptedPortal {
            name: "Portal to the Hills".into(),
            class: 100,
            at: place(42.2, 33.85),
            to: place(40.0, 30.0),
            source: dereth_navigation::EdgeSource::Hint,
            refuses: false,
        }],
        Vec::new(),
    );
    run.scripted_world(
        "Tester",
        vec![
            ScriptedObject {
                id: SKULKER,
                name: "Drudge Skulker".into(),
                obj_type: item_type::CREATURE,
                bitfield: bitfield::ATTACKABLE,
                place: Some((40.0, 30.0002)),
                ..ScriptedObject::default()
            },
            ScriptedObject {
                id: WAND,
                name: "Wand".into(),
                obj_type: item_type::CASTER,
                container: Some(SCRIPTED_PLAYER),
                locations: Some(0x0100_0000),
                ..ScriptedObject::default()
            },
        ],
    );
    for line in [
        "/tank set EnableNav false",
        "/tank set Weapon Wand",
        "/tank hunt 40.0N 30.0E",
    ] {
        run.type_line(line);
    }
    run.advance(20.0);
    let console = run.console("network.dereth.tank");
    let at = |needle: &str| console.iter().position(|l| l.contains(needle));
    let planned = at("journey: walk, portal Portal to the Hills");
    let arrived = at("arrived ");
    let hunting = at("hunting at 40.0N 30.0E");
    let target = at("target Drudge Skulker");
    assert!(
        planned.is_some() && planned < arrived && arrived < hunting && hunting < target,
        "planned, arrived, hunting, then a target: {console:#?}"
    );
    assert!(
        run.moves()
            .iter()
            .any(|m| m == "travel portal Portal to the Hills"),
        "{:?}",
        run.moves()
    );
    let (ns, ew, _) = run.player_place().expect("a place");
    assert!(
        (ns - 40.0).abs() < 0.01 && (ew - 30.0).abs() < 0.01,
        "at {ns}, {ew}"
    );
    // Told to hunt somewhere else while it runs: it travels there at its next step.
    run.type_line("/tank hunt 40.1N 30.0E");
    run.advance(10.0);
    assert!(
        run.console("network.dereth.tank")
            .iter()
            .any(|l| l.contains("travelling to 40.1N 30.0E")),
        "{:#?}",
        run.console("network.dereth.tank")
    );
    note_asserted("plugins.samples.the-tank-travels-to-its-hunting-place-and-hunts-there");
}

/// The Tank keeps its buffs up: with nothing to fight it takes up its caster and enters magic
/// stance, and casts on itself the attribute and protection buffs it knows, each once when its
/// enchantment shows, and none it does not know.
fn the_tank_keeps_its_buffs_up() {
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: 0x8000_00B0,
            name: "Wand".into(),
            obj_type: dereth_rules::weenie::item_type::CASTER,
            container: Some(SCRIPTED_PLAYER),
            locations: Some(0x0100_0000),
            ..ScriptedObject::default()
        }],
    );
    run.casts_land(true);
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank start");
    run.advance(3.0);
    let sent = run.sent();
    let casts: Vec<&String> = sent.iter().filter(|s| s.starts_with("cast ")).collect();
    // The scripted character knows Strength Self I, Armor Self I and Blade Protection Self I among
    // the defaults (each cast on itself, 0x50000001);
    // Heal Self is not a buff, and the "Other" spells are not cast on itself.
    assert_eq!(
        casts,
        [
            "cast 2087 0x50000001",
            "cast 1133 0x50000001",
            "cast 2215 0x50000001"
        ],
        "{sent:?} (console {:#?})",
        run.console("network.dereth.tank")
    );
    // Each showed on the character: none is cast again.
    run.advance(60.0);
    let strength = run
        .sent()
        .iter()
        .filter(|s| s.as_str() == "cast 2087 0x50000001")
        .count();
    assert_eq!(strength, 1, "{:?}", run.sent());
    note_asserted("plugins.samples.the-tank-keeps-its-buffs-up");
}

/// The Tank's item buffs are confirmed by appraisal: a buff on the caster or the armour worn is done
/// only once the item's appraisal lists its enchantment. A fizzle casts it again at once; a cast that
/// ends well with nothing in the appraisal casts it again; once it shows, the next item's buff.
/// Where the weapon buffs are auras, the caster's is cast on the character and confirmed there.
fn the_tank_confirms_an_item_buff_by_the_items_appraisal() {
    use dereth_rules::weenie::item_type;
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    const WAND: u32 = 0x8000_00B0;
    const ARMOR: u32 = 0x8000_00C0;
    let start = |spells: &[(u32, &str)], failures: Vec<u32>| {
        let mut run = PluginRun::new()
            .with_item_spells(spells)
            .with_cast_failures(failures);
        run.host().set_world_policy(
            dereth_plugin_host::policy_doc::parse(
                "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
            )
            .expect("a policy"),
        );
        run.load(read_package(&samples().join("tank")));
        let worn = |id: u32, name: &str, obj_type: u32, locations: u32| ScriptedObject {
            id,
            name: name.into(),
            obj_type,
            // Gear a spell may be cast on, as the server describes it.
            bitfield: dereth_rules::weenie::bitfield::ATTACKABLE,
            container: Some(SCRIPTED_PLAYER),
            locations: Some(locations),
            worn: true,
            ..ScriptedObject::default()
        };
        run.scripted_world(
            "Tester",
            vec![
                // The wand in the pack: the Tank takes it up for magic stance, then holds it.
                ScriptedObject {
                    worn: false,
                    ..worn(WAND, "Wand", item_type::CASTER, 0x0100_0000)
                },
                worn(ARMOR, "Breastplate", item_type::ARMOR, 0x0000_0200),
            ],
        );
        // Only the item buffs: no self buff family the character knows.
        run.type_line("/tank set EnableNav false");
        run.type_line("/tank set BuffSpells Nothing");
        run.type_line("/tank set BuffItems true");
        run.type_line("/tank start");
        run
    };
    let mut run = start(
        &[(49, "Defender I"), (51, "Impenetrability I")],
        vec![0x0402],
    );
    let casts = |run: &PluginRun| -> Vec<String> {
        run.sent()
            .iter()
            .filter(|s| s.starts_with("cast "))
            .cloned()
            .collect()
    };
    let first_buff = format!("cast 51 {ARMOR:#x}");
    let next_buff = format!("cast 49 {WAND:#x}");
    // A fizzle, then casts that end well with nothing on the breastplate's appraisal:
    // Impenetrability each time.
    run.advance(6.0);
    let first = casts(&run);
    assert!(
        first.len() >= 3 && first.iter().all(|c| *c == first_buff),
        "{first:?} (console {:#?})",
        run.console("network.dereth.tank")
    );
    assert!(
        run.sent()
            .iter()
            .any(|s| *s == format!("appraise {ARMOR:#x}")),
        "the breastplate is appraised after a cast: {:?}",
        run.sent()
    );
    let console = run.console("network.dereth.tank");
    assert!(
        console
            .iter()
            .any(|l| l.contains("Impenetrability I on Breastplate: fizzled; casting it again")),
        "{console:#?}"
    );
    assert!(
        console
            .iter()
            .any(|l| l
                .contains("Impenetrability I on Breastplate: no effect showed; casting it again")),
        "{console:#?}"
    );
    // Now casts land: Impenetrability shows in the breastplate's appraisal, then the wand's
    // Defender is cast, once.
    run.casts_land(true);
    run.advance(12.0);
    let all = casts(&run);
    let tries = all.iter().filter(|c| **c == first_buff).count();
    let after: Vec<&String> = all.iter().skip_while(|c| **c == first_buff).collect();
    assert_eq!(
        after,
        [&next_buff],
        "{all:?} (console {:#?})",
        run.console("network.dereth.tank")
    );
    let console = run.console("network.dereth.tank");
    assert!(
        console.iter().any(|l| l.contains(&format!(
            "Impenetrability I on Breastplate confirmed in its appraisal after {tries} casts"
        ))),
        "{console:#?}"
    );
    assert!(
        console
            .iter()
            .any(|l| l.ends_with("Defender I on Wand confirmed in its appraisal")),
        "{console:#?}"
    );
    // Both confirmed: neither is cast again.
    run.advance(60.0);
    assert_eq!(casts(&run).len(), all.len(), "{:?}", casts(&run));

    // Where the caster's buff is an aura, it is cast on the character, for a character carrying a
    // caster, and is done once it shows among the character's enchantments.
    let mut run = start(&[(1599, "Aura of Defender Self I")], vec![0x0402]);
    run.casts_land(true);
    run.advance(8.0);
    assert_eq!(
        casts(&run),
        ["cast 1599 0x50000001", "cast 1599 0x50000001"],
        "(console {:#?})",
        run.console("network.dereth.tank")
    );
    assert!(
        run.console("network.dereth.tank")
            .iter()
            .any(|l| l.ends_with("Aura of Defender Self I confirmed after 2 casts")),
        "{:#?}",
        run.console("network.dereth.tank")
    );
    note_asserted("plugins.samples.the-tank-confirms-an-item-buff-by-the-items-appraisal");
}

/// The Tank's buffing is strict: a buff is done only once its effect shows on the character. Fizzles
/// and a cast that ends well with nothing to show cast the same spell again, never the next buff;
/// a refusal casting again cannot mend (a component missing) skips it, said once; and a spell that
/// fails again and again pauses buffing, said, rather than moving on.
fn the_tank_casts_a_buff_again_until_its_effect_shows() {
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    let start = |failures: Vec<u32>, land: bool| {
        let mut run = PluginRun::new().with_cast_failures(failures);
        run.host().set_world_policy(
            dereth_plugin_host::policy_doc::parse(
                "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
            )
            .expect("a policy"),
        );
        run.load(read_package(&samples().join("tank")));
        run.scripted_world(
            "Tester",
            vec![ScriptedObject {
                id: 0x8000_00B0,
                name: "Wand".into(),
                obj_type: dereth_rules::weenie::item_type::CASTER,
                container: Some(SCRIPTED_PLAYER),
                locations: Some(0x0100_0000),
                ..ScriptedObject::default()
            }],
        );
        run.casts_land(land);
        run.type_line("/tank set EnableNav false");
        run.type_line("/tank start");
        run
    };
    let casts = |run: &PluginRun| -> Vec<String> {
        run.sent()
            .iter()
            .filter(|s| s.starts_with("cast "))
            .cloned()
            .collect()
    };
    const STRENGTH: &str = "cast 2087 0x50000001";

    // Three fizzles, then casts that end well but show nothing: the strength buff every time.
    let mut run = start(vec![0x0402, 0x0402, 0x0402], false);
    run.advance(14.0);
    let first = casts(&run);
    assert!(
        first.len() >= 5 && first.iter().all(|c| c == STRENGTH),
        "the same spell until its effect shows: {first:?} (console {:#?})",
        run.console("network.dereth.tank")
    );
    let console = run.console("network.dereth.tank");
    assert_eq!(
        console
            .iter()
            .filter(|l| l.contains("fizzled; casting it again"))
            .count(),
        3,
        "{console:#?}"
    );
    assert!(
        console
            .iter()
            .any(|l| l.contains("no effect showed; casting it again")),
        "{console:#?}"
    );
    // Now it shows: the step is done, said with how many casts it took, and the next buffs follow.
    run.casts_land(true);
    run.advance(8.0);
    let all = casts(&run);
    let strength = all.iter().filter(|c| c.as_str() == STRENGTH).count();
    let after: Vec<&String> = all.iter().skip_while(|c| c.as_str() == STRENGTH).collect();
    assert_eq!(
        after,
        ["cast 1133 0x50000001", "cast 2215 0x50000001"],
        "once strength shows, the next buffs, each once: {all:?} (console {:#?})",
        run.console("network.dereth.tank")
    );
    let console = run.console("network.dereth.tank");
    assert!(
        console.iter().any(|l| l.contains(&format!(
            "Might of the Lugians confirmed after {strength} casts"
        ))),
        "{console:#?}"
    );

    // A missing component is not mended by casting again: skipped, said once, the next cast.
    let mut run = start(vec![0x0400], true);
    run.advance(4.0);
    assert_eq!(
        casts(&run),
        [STRENGTH, "cast 1133 0x50000001", "cast 2215 0x50000001"]
    );
    let console = run.console("network.dereth.tank");
    assert_eq!(
        console
            .iter()
            .filter(|l| l.contains("Might of the Lugians skipped: a component missing"))
            .count(),
        1,
        "{console:#?}"
    );

    // Fifteen fizzles in a row: buffing pauses, said, and no other buff is cast meanwhile.
    let mut run = start(vec![0x0402; 15], true);
    run.advance(45.0);
    assert!(
        casts(&run).iter().all(|c| c == STRENGTH),
        "{:?}",
        casts(&run)
    );
    let console = run.console("network.dereth.tank");
    assert!(
        console
            .iter()
            .any(|l| l.contains("failed 15 times in a row") && l.contains("buffing paused")),
        "{console:#?}"
    );
    note_asserted("plugins.samples.the-tank-casts-a-buff-again-until-its-effect-shows");
}

/// The Tank buffs as VTank does: each buff at the highest level its buffed skill casts reliably
/// (the spell's difficulty and SpellDiffExcessThreshold-Buff more), climbing to the higher level once
/// the skill reaches it; with too little mana for the buff it casts Stamina to Mana first.
fn the_tank_buffs_at_the_level_its_skill_reaches_and_climbs_as_it_rises() {
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1
[automation]
default = \"allow\"
",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: 0x8000_00B0,
            name: "Wand".into(),
            obj_type: dereth_rules::weenie::item_type::CASTER,
            container: Some(SCRIPTED_PLAYER),
            locations: Some(0x0100_0000),
            ..ScriptedObject::default()
        }],
    );
    // Might of the Lugians (2087, level 7) takes 300 and 5 more; Strength Self I (1) takes 1.
    run.set_skill("Creature Enchantment", 300);
    run.set_skill("Life Magic", 300);
    run.casts_land(true);
    run.set_vitals((100, 100), (100, 100), (8, 100));
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank start");
    run.advance(1.0);
    let casts = |run: &PluginRun| -> Vec<String> {
        run.sent()
            .iter()
            .filter(|s| s.starts_with("cast "))
            .cloned()
            .collect()
    };
    let first = casts(&run);
    assert_eq!(
        first.first().map(String::as_str),
        Some("cast 1676 0x50000001"),
        "too little mana: Stamina to Mana first ({first:?}, console {:#?})",
        run.console("network.dereth.tank")
    );
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.advance(3.0);
    let all = casts(&run);
    assert!(
        all.contains(&"cast 1 0x50000001".to_owned())
            && !all.contains(&"cast 2087 0x50000001".to_owned()),
        "at 300 the strength buff is level 1, not 7: {all:?}"
    );
    // A mastery lands: the skill reaches the level 7 spell, and the Tank climbs to it.
    run.set_skill("Creature Enchantment", 305);
    run.advance(5.0);
    let all = casts(&run);
    assert!(
        all.contains(&"cast 2087 0x50000001".to_owned()),
        "at 305 it climbs to level 7: {all:?} (console {:#?})",
        run.console("network.dereth.tank")
    );
    note_asserted(
        "plugins.samples.the-tank-buffs-at-the-level-its-skill-reaches-and-climbs-as-it-rises",
    );
}

/// The Tank gets its vitals back by VTank's lists, in peace stance: low health takes the healing
/// kit; low mana with nothing about takes the mana potion (its vital read from the appraisal, here
/// from its name), not the stamina one; and a worn item under the refill mark is refilled from the
/// charged mana stone, used on the character.
fn the_tank_recharges_by_vtanks_lists_and_refills_worn_mana() {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    const KIT: u32 = 0x8000_00A0;
    const MANA_POTION: u32 = 0x8000_00A1;
    const STAMINA_POTION: u32 = 0x8000_00A2;
    const STONE: u32 = 0x8000_00A3;
    const ROBE: u32 = 0x8000_00A4;
    let mut run = PluginRun::new();
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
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
                bitfield: bitfield::HEALER,
                ..held(KIT, "Healing Kit", item_type::MISC)
            },
            held(MANA_POTION, "Mana Potion", item_type::FOOD),
            held(STAMINA_POTION, "Stamina Elixir", item_type::FOOD),
            ScriptedObject {
                ints: vec![(107, 4000), (108, 4000)],
                ..held(STONE, "Mana Stone", item_type::MANASTONE)
            },
            ScriptedObject {
                container: None,
                worn: true,
                ints: vec![(107, 100), (108, 1000)],
                ..held(ROBE, "Robe", item_type::CLOTHING)
            },
        ],
    );
    // Health 40%: under Recharge-Norm-HitP (50), the kit first in peace stance.
    run.set_vitals((40, 100), (100, 100), (100, 100));
    for line in [
        "/tank set EnableNav false",
        "/tank set EnableBuffing false",
        "/tank start",
    ] {
        run.type_line(line);
    }
    run.advance(3.0);
    // Health back; mana 10% with nothing about: under Recharge-NoTarg-Mana (60), the mana potion.
    run.set_vitals((100, 100), (100, 100), (10, 100));
    run.advance(3.0);
    // Vitals full: the robe at 10% of its mana is under the refill mark (25%), so the charged
    // stone is used on the character.
    run.set_vitals((100, 100), (100, 100), (100, 100));
    run.advance(3.0);
    let sent = run.sent();
    // An item used on the character itself goes out as a plain use.
    let first = |id: u32| sent.iter().position(|s| *s == format!("use {id:#x}"));
    let (kit, potion, stone) = (first(KIT), first(MANA_POTION), first(STONE));
    assert!(
        kit.is_some() && potion.is_some() && stone.is_some() && kit < potion && potion < stone,
        "the kit, then the mana potion, then the stone: {sent:?} (console {:#?})",
        run.console("network.dereth.tank")
    );
    assert_eq!(
        first(STAMINA_POTION),
        None,
        "not the stamina potion: {sent:?}"
    );
    note_asserted("plugins.samples.the-tank-recharges-by-vtanks-lists-and-refills-worn-mana");
}

/// The Tank in a world that allows combat only with a click, without auto.combat: its own
/// /tank start covers the first 30 s; after that the fight is paused, said once with what would
/// allow it, and no error repeats.
fn the_tank_pauses_a_domain_it_may_not_automate_and_says_why_once() {
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::ScriptedObject;
    let mut run = PluginRun::with_config(|c| {
        c.policy.automation.insert(
            dereth_plugin_api::AutoDomain::Combat,
            dereth_plugin_api::DomainRule::InteractiveOnly,
        );
    });
    run.load(read_package(&samples().join("tank")));
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: 0x8000_00C0,
            name: "Drudge Skulker".into(),
            obj_type: item_type::CREATURE,
            bitfield: bitfield::ATTACKABLE,
            place: Some((42.2, 33.8001)),
            ..ScriptedObject::default()
        }],
    );
    run.type_line("/tank set EnableNav false");
    run.type_line("/tank set EnableBuffing false");
    run.type_line("/tank start");
    run.advance(45.0);
    let console = run.console("network.dereth.tank");
    let paused: Vec<&String> = console
        .iter()
        .filter(|l| l.contains("combat paused"))
        .collect();
    assert_eq!(paused.len(), 1, "{console:#?}");
    assert!(
        paused[0].contains("this world allows combat only with a click of yours"),
        "says why: {}",
        paused[0]
    );
    assert!(
        !console.iter().any(|l| l.contains("error")),
        "no error: {console:#?}"
    );
    assert!(
        console.iter().any(|l| l.contains("unattended, these wait")),
        "said at the start: {console:#?}"
    );
    let bar = run.bar();
    assert!(
        bar.iter()
            .any(|l| l.starts_with("network.dereth.tank	paused	")),
        "the plugin bar shows it paused: {bar:?}"
    );
    run.type_line("/tank stop");
    run.advance(1.0);
    let bar = run.bar();
    assert!(
        bar.iter()
            .any(|l| l.starts_with("network.dereth.tank	idle	")),
        "and idle once stopped: {bar:?}"
    );
    note_asserted("plugins.samples.the-tank-pauses-a-domain-it-may-not-automate-and-says-why-once");
}

/// The Tank's window takes the item selected in the game for a slot at a click: a wand for the
/// Wand, arrows for the Ammo; an item that does not fit is refused with why.
fn the_tank_takes_the_selected_item_for_a_slot() {
    use dereth_rules::weenie::item_type;
    use dereth_testkit::plugins::{ScriptedObject, SCRIPTED_PLAYER};
    let mut run = PluginRun::new();
    run.load(read_package(&samples().join("tank")));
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
            held(0x8000_00D0, "Fine Wand", item_type::CASTER),
            held(0x8000_00D1, "Deadly Arrow", item_type::MISSILE_WEAPON),
        ],
    );
    run.select(0x8000_00D0);
    run.click("network.dereth.tank", "setup.use:Wand");
    run.click("network.dereth.tank", "setup.use:Ammo");
    run.select(0x8000_00D1);
    run.click("network.dereth.tank", "setup.use:Ammo");
    run.type_line("/tank settings");
    // Forty lines a frame: the rest in the next ones.
    run.advance(0.5);
    let console = run.console("network.dereth.tank");
    let has = |s: &str| console.iter().any(|l| l.contains(s));
    assert!(has("Wand: Fine Wand"), "{console:#?}");
    assert!(
        has("Fine Wand is not arrows, bolts or darts"),
        "{console:#?}"
    );
    assert!(has("Ammo: Deadly Arrow"), "{console:#?}");
    let printed = run.printed().join("\n");
    assert!(
        printed.contains("CasterWeapon")
            && printed.contains("Fine Wand")
            && printed.contains("Deadly Arrow"),
        "{printed}"
    );
    note_asserted("plugins.samples.the-tank-takes-the-selected-item-for-a-slot");
}

/// The Tank makes a route in the game as VTank's Route tab makes one (a point where the character
/// stands, a jump, the selected portal), saves it as a VTank route that reads back, and walks it:
/// it jumps at the jump waypoint and uses the portal, going on once through.
fn the_tank_makes_a_route_in_the_game_and_walks_it_jumping_and_through_its_portal() {
    use dereth_plugin_host::PluginFiles;
    use dereth_rules::weenie::item_type;
    use dereth_testkit::plugins::ScriptedObject;
    const PORTAL: u32 = 0x8000_0090;
    let files = SharedFiles::default();
    let mut run = PluginRun::new().with_files(Box::new(files.clone()));
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: PORTAL,
            name: "Portal to Rithwic".into(),
            obj_type: item_type::PORTAL,
            place: Some((42.2, 33.84)),
            ..ScriptedObject::default()
        }],
    );
    run.type_line("/tank route new once");
    run.type_line("/tank route add");
    run.place_player(42.2, 33.82);
    run.type_line("/tank route jump 90 false 500");
    run.select(PORTAL);
    run.type_line("/tank route add");
    run.type_line("/tank route save hop");
    run.advance(0.5);
    let printed = run.printed();
    let said = |s: &str| printed.iter().any(|l| l.contains(s));
    assert!(
        said("Route: waypoint 3: portal Portal to Rithwic")
            && said("Route: saved routes/hop.nav (3 waypoints)"),
        "{printed:#?}"
    );
    let text = files
        .clone()
        .read("network.dereth.tank", "routes/hop.nav")
        .expect("the route was saved");
    let route = dereth_plugin_host::navfile::parse(&String::from_utf8_lossy(&text))
        .expect("the saved route reads as a VTank route");
    let points = route.get("points").as_list().expect("points").to_vec();
    let kinds: Vec<_> = points
        .iter()
        .map(|p| p.get("kind").as_str().unwrap_or("?").to_owned())
        .collect();
    assert_eq!(route.get("kind").as_str(), Some("once"));
    assert_eq!(kinds, ["point", "jump", "portal"]);
    assert_eq!(points[1].get("heading").as_f64(), Some(90.0));
    assert_eq!(points[1].get("ms").as_f64(), Some(500.0));
    assert_eq!(points[2].get("name").as_str(), Some("Portal to Rithwic"));

    run.place_player(42.2, 33.8);
    run.type_line("/tank route hop.nav");
    run.type_line("/tank start");
    let used = format!("use {PORTAL:#x}");
    for _ in 0..60 {
        if run.sent().contains(&used) {
            break;
        }
        run.advance(0.5);
    }
    assert!(
        run.sent().contains(&used),
        "the portal was used: {:?} (console {:#?})",
        run.sent(),
        run.console("network.dereth.tank")
    );
    let moves = run.moves();
    assert!(
        moves.contains(&"hold jump".to_owned()) && moves.contains(&"leap 0.5 s up".to_owned()),
        "the jump waypoint jumped: {moves:?}"
    );
    run.teleport(42.25, 33.9);
    run.advance(3.0);
    let console = run.console("network.dereth.tank");
    let logged = |s: &str| console.iter().any(|l| l.contains(s));
    assert!(
        logged("route: jumped at waypoint 2 (heading 90, 500 ms)")
            && logged("route: through Portal to Rithwic")
            && logged("route: finished"),
        "{console:#?}"
    );
    note_asserted(
        "plugins.samples.the-tank-makes-a-route-in-the-game-and-walks-it-jumping-and-through-its-portal",
    );
}

/// The Tank answers VTank's route and jump commands as a meta or the player types them (a jump
/// waypoint added, a jump with a sidestep, the route saved and reversed).
fn the_tank_answers_vtanks_route_and_jump_commands() {
    use dereth_plugin_host::PluginFiles;
    let files = SharedFiles::default();
    let mut run = PluginRun::new().with_files(Box::new(files.clone()));
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_world("Tester", Vec::new());
    run.type_line("/tank route new linear");
    run.type_line("/tank vt addnavpt 42.2N, 33.81E");
    run.type_line("/tank vt addnavjump 90 true 300");
    run.type_line("/tank vt nav save vt");
    run.advance(0.5);
    let text = files
        .clone()
        .read("network.dereth.tank", "routes/vt.nav")
        .expect("the route was saved");
    let route = dereth_plugin_host::navfile::parse(&String::from_utf8_lossy(&text))
        .expect("it reads as a VTank route");
    let points = route.get("points").as_list().expect("points").to_vec();
    assert_eq!(route.get("kind").as_str(), Some("linear"));
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].get("position").get("ew").as_f64(), Some(33.81));
    assert_eq!(points[1].get("kind").as_str(), Some("jump"));
    assert_eq!(points[1].get("shift").as_bool(), Some(true));
    assert_eq!(points[1].get("ms").as_f64(), Some(300.0));
    run.type_line("/tank vt reverseroute true");
    run.type_line("/tank route points");
    run.type_line("/tank vt jump 180 false 200 strafeleft");
    run.advance(2.0);
    let printed = run.printed();
    assert!(
        printed
            .iter()
            .any(|l| l == "[Tank] Route: linear (run reversed), 2 waypoints: point, jump"),
        "{printed:#?}"
    );
    let moves = run.moves();
    let has = |m: &str| moves.iter().any(|x| x == m);
    assert!(
        has("face 180") && has("hold strafe_left") && has("leap 0.2 s strafe_left"),
        "{moves:?}"
    );
    note_asserted("plugins.samples.the-tank-answers-vtanks-route-and-jump-commands");
}

/// The Tank reads a VTank settings profile from its data folder into its settings and monster
/// list (a row's damage type at VTank's default, 8, read as auto, and one whose number VTank does
/// not publish as auto too), says which of the profile's settings it does not have, takes its route
/// from the data folder, and saves its own settings as a profile that reads back the same, a row's
/// damage type its own.
fn the_tank_reads_and_writes_vtank_settings_profiles() {
    use dereth_plugin_host::PluginFiles;
    let usd = [
        "2",
        "Settings",
        "2",
        "Setting",
        "Value",
        "y",
        "n",
        "3", //
        "s",
        "AttackDistance",
        "d",
        "0.05", //
        "s",
        "EnableNav",
        "b",
        "False", //
        "s",
        "WhoYouGonnaCall",
        "i",
        "3", //
        "MyMonsters",
        "5",
        "MonsterName",
        "AttackPriority",
        "DamageType",
        "Attack",
        "Imperil", //
        "y",
        "n",
        "n",
        "n",
        "n",
        "2", //
        "s",
        "<DEFAULT>",
        "i",
        "2",
        "i",
        "16",
        "b",
        "True",
        "b",
        "False", //
        "s",
        "Drudge Skulker",
        "i",
        "4",
        "i",
        "8",
        "b",
        "True",
        "b",
        "True",
        "",
    ]
    .join("\r\n");
    let files = SharedFiles::default();
    let mut put = files.clone();
    put.write("network.dereth.tank", "my.usd", usd.as_bytes())
        .expect("in memory");
    let route = std::fs::read(samples().join("tank/routes/holtburg-loop.nav")).expect("a route");
    put.write("network.dereth.tank", "routes/mine.nav", &route)
        .expect("in memory");
    let mut run = PluginRun::new().with_files(Box::new(files.clone()));
    run.load(read_package(&samples().join("tank")));
    run.scripted_world("Tester", Vec::new());
    run.type_line("/tank import my.usd");
    run.type_line("/tank route mine.nav");
    run.type_line("/tank monsters");
    run.type_line("/tank monster damage fire Drudge Skulker");
    run.type_line("/tank export saved.usd");
    run.advance(0.5);
    let printed = run.printed();
    let said = |s: &str| printed.iter().any(|l| l.contains(s));
    assert!(
        said("2 settings and 2 monster rows read; 0 combat items, 0 consumables, 0 buffs added, 0 left out; 1 settings this macro does not have (WhoYouGonnaCall)"),
        "{printed:#?}"
    );
    assert!(
        said("Drudge Skulker: priority 4, attack, damage auto, debuffs imperil"),
        "{printed:#?}"
    );
    assert!(
        said("<DEFAULT>: priority 2, attack, damage auto"),
        "{printed:#?}"
    );
    assert!(
        run.console("network.dereth.tank")
            .iter()
            .any(|l| l.contains("route mine.nav: circular, 4 waypoints")),
        "{:#?}",
        run.console("network.dereth.tank")
    );
    let saved = put
        .read("network.dereth.tank", "saved.usd")
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .expect("the profile was saved");
    for want in ["AttackDistance", "0.05", "EnableNav", "Drudge Skulker"] {
        assert!(saved.contains(want), "{want} in {saved}");
    }
    // What was saved reads back the same.
    let mut again = PluginRun::new().with_files(Box::new(files));
    again.load(read_package(&samples().join("tank")));
    again.scripted_world("Tester", Vec::new());
    again.type_line("/tank import saved.usd");
    again.type_line("/tank monsters");
    again.advance(0.5);
    let printed = again.printed();
    assert!(
        printed
            .iter()
            .any(|l| l.contains("Drudge Skulker: priority 4, attack, damage fire, debuffs imperil")),
        "{printed:#?}"
    );
    note_asserted("plugins.samples.the-tank-reads-and-writes-vtank-settings-profiles");
}

/// The Tank runs a VTank meta on top of itself: the meta's "set option" turns combat off (so the
/// monster beside the character is not fought), the VTank command it types loads a route the
/// macro then walks, and its next state sets another option.
fn the_tank_is_driven_by_a_vtank_meta() {
    use dereth_plugin_host::PluginFiles;
    use dereth_rules::weenie::{bitfield, item_type};
    use dereth_testkit::plugins::ScriptedObject;
    const MONSTER: u32 = 0x8000_0080;
    // A meta in the file's own layout: rules of (condition, action, state), each cell a type tag
    // and its value; a k/v table is named fields, a K/V table a list of typed entries.
    let kv = |pairs: &[(&str, &str)]| {
        let mut l = vec!["TABLE", "2", "k", "v", "n", "n"];
        let n = pairs.len().to_string();
        let mut out: Vec<String> = l.drain(..).map(str::to_owned).collect();
        out.push(n);
        for (k, v) in pairs {
            out.extend(["s", k, "s", v].map(str::to_owned));
        }
        out
    };
    let mut met: Vec<String> = [
        "1", "CondAct", "5", "CType", "AType", "CData", "AData", "State", "n", "n", "n", "n", "n",
        "2",
    ]
    .map(str::to_owned)
    .to_vec();
    // Default: always -> set EnableCombat false; type /vt nav load; go to Walk.
    met.extend(["i", "1", "i", "3", "i", "0"].map(str::to_owned));
    met.extend(["TABLE", "2", "K", "V", "n", "n", "3"].map(str::to_owned));
    met.extend(["i", "12"].map(str::to_owned));
    met.extend(kv(&[("o", "EnableCombat"), ("v", "false")]));
    met.extend(["i", "2", "s", "/vt nav load holtburg-loop.nav"].map(str::to_owned));
    met.extend(["i", "1", "s", "Walk"].map(str::to_owned));
    met.extend(["s", "Default"].map(str::to_owned));
    // Walk: always -> set EnableLooting false.
    met.extend(["i", "1", "i", "12", "i", "0"].map(str::to_owned));
    met.extend(kv(&[("o", "EnableLooting"), ("v", "false")]));
    met.extend(["s", "Walk"].map(str::to_owned));
    let text = met.join("\r\n") + "\r\n";
    let files = SharedFiles::default();
    files
        .clone()
        .write("network.dereth.tank", "metas/test.met", text.as_bytes())
        .expect("in memory");
    let mut run = PluginRun::new().with_files(Box::new(files));
    run.host().set_world_policy(
        dereth_plugin_host::policy_doc::parse(
            "policy_version = 1\n[automation]\ndefault = \"allow\"\n",
        )
        .expect("a policy"),
    );
    run.load(read_package(&samples().join("tank")));
    run.scripted_world(
        "Tester",
        vec![ScriptedObject {
            id: MONSTER,
            name: "Drudge Skulker".into(),
            obj_type: item_type::CREATURE,
            bitfield: bitfield::ATTACKABLE,
            place: Some((42.2, 33.8001)),
            ..ScriptedObject::default()
        }],
    );
    run.type_line("/tank meta test.met");
    run.type_line("/tank start");
    run.advance(5.0);
    let console = run.console("network.dereth.tank");
    let said = |s: &str| console.iter().any(|l| l.contains(s));
    assert!(said("meta test.met: 2 states"), "{console:#?}");
    assert!(said("meta: enablecombat = false"), "{console:#?}");
    assert!(
        said("route holtburg-loop.nav: circular, 4 waypoints"),
        "{console:#?}"
    );
    assert!(said("meta: Default -> Walk"), "{console:#?}");
    assert!(said("meta: enablelooting = false"), "{console:#?}");
    assert!(said("route: starting at waypoint"), "{console:#?}");
    assert!(
        !run.sent().iter().any(|s| s.contains("attack")),
        "combat is off: {:?}",
        run.sent()
    );
    note_asserted("plugins.samples.the-tank-is-driven-by-a-vtank-meta");
}

// The `#[test]` beside each, which runs it and checks its declaration.

/// A life stone on the ground, created once and then sent again with the same instance while the
/// client holds it, as a server does when the player comes back after it forgot the stone: a
/// plugin reads it as loose in the world each time, with no container, wielder or slot, finds it
/// by that, and hears no change to any of them.
fn an_object_sent_again_while_held_is_still_loose_in_the_world() {
    use dereth_client_model::RecordingSink;
    use dereth_primitives::{ObjectId, ServerTime};
    use dereth_protocol::objects::ObjectCreatePayload;
    use dereth_protocol::types::{physicsdesc, PositionWire};

    const STONE: u32 = 0x7000_0301;
    const MAIN: &str = r#"
on("world.object_changed", function(e)
	print("changed", table.concat(e.changed, ","))
end)
commands.add("check", "is the stone loose in the world", function()
	local loose = game.world:find(function(o) return o.container == nil and o.wielder == nil end)
	local found = false
	for _, o in ipairs(loose) do
		found = found or o.id == 0x70000301
	end
	local o = game.world:get(0x70000301)
	print("stone", tostring(o.container), tostring(o.wielder), tostring(o.slot), found,
		#game.world:find({ container = 0 }), #game.world:find({ wielder = 0 }))
end)
"#;
    let stone = || {
        let mut p = ObjectCreatePayload {
            id: ObjectId(STONE),
            ..ObjectCreatePayload::default()
        };
        p.wdesc.name = "Life Stone".into();
        p.physicsdesc.bitfield |= physicsdesc::flags::POSITION;
        p.physicsdesc.position = Some(PositionWire {
            objcell_id: 0xA9B4_0021,
            frame: dereth_protocol::types::Frame::default(),
        });
        p.physicsdesc.timestamps.instance = 1;
        p
    };
    let mut run = PluginRun::new();
    run.load(Package {
        origin: "stone".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.stone\"\nname = \"Stone\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), MAIN.as_bytes().to_vec()),
        ]
        .into(),
    });
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    let mut sink = RecordingSink::default();
    run.world_mut()
        .create_or_merge(&stone(), ServerTime(1.0), &mut sink)
        .expect("the stone is created");
    run.advance(0.5);
    run.type_line("/check");
    run.advance(0.5);
    assert!(
        run.world_mut()
            .create_or_merge(&stone(), ServerTime(30.0), &mut sink)
            .is_err(),
        "the second create merges into the stone the client holds"
    );
    run.advance(0.5);
    run.type_line("/check");
    run.advance(0.5);
    assert_eq!(
        run.console("test.stone"),
        [
            "stone\tnil\tnil\tnil\ttrue\t0\t0",
            "stone\tnil\tnil\tnil\ttrue\t0\t0"
        ],
        "the stone, created and then sent again"
    );
    note_asserted("plugins.objects.an-object-sent-again-while-held-is-still-loose-in-the-world");
}

fn a_plugin_reads_the_characters_fellowship_titles_augmentations_bars_and_options() {
    use dereth_protocol::social::{
        CharacterTitlesMessage, Fellow, Fellowship, FellowshipFullUpdate, FellowshipLocks,
    };
    let main = r#"
on("character.fellowship", function(e)
	print("fellowship", e.change, e.name, #e.members)
end)
commands.add("show", "the character", function()
	local f = game.player.fellowship
	local fellow = f.members[2]
	print("members", #f.members, f.name, f.leader == game.player.id, f.share_xp)
	print("fellow", fellow.name, fellow.level, fellow.health.current, fellow.health.max, fellow.mana.max)
	print("fellow health", game.world:get(fellow.id) == nil)
	local t = game.player.titles
	print("titles", t.current, #t.list)
	local a = game.player.augmentations
	print("augmentations", a.increased_carrying_capacity, a.bonus_xp, a.innate_strength, a.resistance_slash,
		a.stat, a.innate_family, a.resistance_family, a.luminance_all_skills, a.luminance_surge_effect_rating)
	local bars = game.player.spell_bars
	print("bars", #bars, #bars[1], bars[1][1], bars[2][1])
	local o = game.player.options
	print("options", type(o.auto_repeat_attack), o.view_combat_target ~= nil)
	print("attributes", #game.player.attributes, game.player.attributes[1].name)
	print("allegiance", game.player.allegiance, #game.player.quests)
end)
"#;
    let package = Package {
        origin: "character".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.character\"\nname = \"Character\"\nversion = \"1.0.0\"\napi = \"0.6\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    };
    let mut run = PluginRun::new();
    run.load(package);
    run.scripted_world("Tester", Vec::new());
    run.advance(0.5);
    let me = dereth_testkit::plugins::SCRIPTED_PLAYER;
    let fellow = |name: &str, level: u32, health: u32| Fellow {
        name: name.into(),
        level,
        max_health: 100,
        max_stamina: 120,
        max_mana: 80,
        current_health: health,
        current_stamina: 120,
        current_mana: 80,
        ..Fellow::default()
    };
    run.server_says(&[
        dereth_testkit::plugins::ui_event(&FellowshipFullUpdate(Fellowship {
            members: dereth_protocol::archive::PackedHash {
                table_size: 16,
                entries: vec![
                    (me, fellow("Tester", 10, 100)),
                    (0x5000_0099, fellow("Friend", 12, 40)),
                ],
            },
            name: "Hunters".into(),
            leader: dereth_primitives::ObjectId(me),
            share_xp: 1,
            even_xp_split: 0,
            open_fellow: 1,
            locked: 0,
            fellows_departed: dereth_protocol::archive::PackedHash::default(),
            locks: FellowshipLocks::default(),
        })),
        dereth_testkit::plugins::ui_event(&CharacterTitlesMessage {
            version: 1,
            display_title: 7,
            titles: vec![7, 12, 30],
        }),
    ]);
    {
        use dereth_client_model::{StatKey, StatType, StatValue};
        let w = run.world_mut();
        if let Some(q) = w.player_qualities_mut() {
            q.set(StatKey::new(StatType::Int, 230), StatValue::Int(1));
            q.set(StatKey::new(StatType::Int, 234), StatValue::Int(3));
            // The gem's own property and the server's family counts are no augmentation the
            // character holds, and the game's panel lists none of them.
            // As the panel's luminance list: 365 is on it, 337 isn't.
            for (property, value) in [
                (215, 6),
                (217, 2),
                (239, 1),
                (218, 2),
                (240, 1),
                (365, 2),
                (337, 1),
            ] {
                q.set(StatKey::new(StatType::Int, property), StatValue::Int(value));
            }
        }
        w.player_system.spell_tabs = vec![vec![1, 2], vec![1133], Vec::new()];
    }
    run.type_line("/show");
    run.advance(0.5);
    assert_eq!(
        run.console("test.character"),
        [
            "fellowship\tjoined\tHunters\t2",
            "members\t2\tHunters\ttrue\ttrue",
            "fellow\tFriend\t12\t40\t100\t80",
            "fellow health\ttrue",
            "titles\t7\t3",
            "augmentations\t1\t3\t2\t1\tnil\tnil\tnil\t2\tnil",
            "bars\t8\t2\t1\t1133",
            "options\tboolean\ttrue",
            "attributes\t6\tstrength",
            "allegiance\tnil\t0",
        ]
    );
    note_asserted(
        "plugins.character.a-plugin-reads-the-characters-fellowship-titles-augmentations-bars-and-options",
    );
}

fn a_plugin_calls_a_service_another_plugin_offers() {
    let package = |id: &str, main: &str| Package {
        origin: id.into(),
        files: [
            (
                "plugin.toml".to_owned(),
                format!("id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\napi = \"0.6\"\n")
                    .into_bytes(),
            ),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    };
    let provider = r#"
services.offer("double", function(args, call)
	return { twice = args.n * 2, from = call.from }
end)
services.offer("fail", function() error("no can do") end)
services.offer("private", function() return 1 end, { allow = { "test.nobody" } })
"#;
    let caller = r#"
commands.add("go", "call the services", function()
	task.spawn(function()
		local list = services.list()
		print("listed", #list)
		local r = await(services.call("test.provider", "double", { n = 21 }))
		print("double", r.twice, r.from)
		print("fail", pawait(services.call("test.provider", "fail")))
		print("private", pawait(services.call("test.provider", "private")))
		print("missing", pawait(services.call("test.provider", "nothing")))
		print("nobody", pawait(services.call("test.gone", "double")))
		print("tank state", pawait(services.call("network.dereth.tank", "set_meta_state", { state = "Hunt" })))
		print("tank setting", await(services.call("network.dereth.tank", "get_setting", "EnableMeta")))
		print("tank running", await(services.call("network.dereth.tank", "running")))
		local snapshot = await(services.call("network.dereth.tank", "snapshot"))
		print("tank snapshot", snapshot.character, snapshot.running)
	end)
end)
"#;
    let mut run = PluginRun::new();
    run.load(package("test.provider", provider));
    run.load(package("test.caller", caller));
    run.load(read_package(&samples().join("tank")));
    run.scripted_world("Tester", Vec::new());
    run.advance(1.0);
    run.type_line("/go");
    run.advance(2.0);
    let console = run.console("test.caller");
    // The Tank's refusal names the line of its main.lua that raised it, wherever that line is.
    let tank_main =
        std::fs::read_to_string(samples().join("tank/main.lua")).expect("the Tank's main.lua");
    let refusal_line = tank_main
        .lines()
        .position(|l| l.contains("\"no meta is loaded\""))
        .expect("the Tank refuses a state with no meta loaded")
        + 1;
    assert_eq!(
        console,
        [
            "listed\t9".to_owned(),
            "double\t42\ttest.caller".to_owned(),
            "fail\tfalse\ttest.provider: main.lua:5: no can do".to_owned(),
            "private\tfalse\tnot_allowed".to_owned(),
            "missing\tfalse\tno_service".to_owned(),
            "nobody\tfalse\tno_plugin".to_owned(),
            format!(
                "tank state\tfalse\tnetwork.dereth.tank: main.lua:{refusal_line}: no meta is loaded"
            ),
            "tank setting\ttrue".to_owned(),
            "tank running\tfalse".to_owned(),
            "tank snapshot\tTester\tfalse".to_owned(),
        ],
        "{console:?}"
    );
    note_asserted("plugins.services.a-plugin-calls-a-service-another-plugin-offers");
}

fn a_file_the_player_picks_reaches_the_plugin_and_nothing_else_does() {
    let package = |id: &str, main: &str| Package {
        origin: id.into(),
        files: [
            (
                "plugin.toml".to_owned(),
                format!("id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\napi = \"0.6\"\n")
                    .into_bytes(),
            ),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    };
    use dereth_plugin_host::MemoryFiles;
    let main = r#"
commands.add("pick", "ask for a meta", function()
	task.spawn(function()
		local ok, f = pawait(files.import({ prompt = "a meta to run", extensions = { "met" } }))
		print("first", ok, ok and f.name or f, ok and #f.text or "")
		print("second", pawait(files.import({ prompt = "again" })))
	end)
end)
"#;
    let mut files = MemoryFiles::default();
    for (path, text) in [
        ("import/a.met", "abc"),
        ("import/b.nav", "xyz"),
        ("import/c.met", "12345"),
    ] {
        files.files.insert(
            ("dereth.plugins".into(), path.into()),
            text.as_bytes().to_vec(),
        );
    }
    let mut run = PluginRun::new().with_files(Box::new(files));
    run.load(package("test.picker", main));
    run.scripted_world("Tester", Vec::new());
    run.type_line("/pick");
    run.advance(0.5);
    let asked = run.host().question().expect("the client asks the player");
    assert_eq!(
        asked.picks,
        ["a.met", "c.met"],
        "the files the request takes"
    );
    run.answer(true, Some("c.met"));
    run.advance(0.5);
    run.answer(false, None);
    run.advance(0.5);
    assert_eq!(
        run.console("test.picker"),
        ["first\ttrue\tc.met\t5", "second\tfalse\trefused"]
    );
    assert_eq!(run.host().question(), None, "the question goes");
    note_asserted("plugins.files.a-file-the-player-picks-reaches-the-plugin-and-nothing-else-does");
}

fn a_plugin_hides_and_moves_the_games_panels_and_lets_go_when_it_unloads() {
    let package = |id: &str, main: &str| Package {
        origin: id.into(),
        files: [
            (
                "plugin.toml".to_owned(),
                format!("id = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\napi = \"0.6\"\n")
                    .into_bytes(),
            ),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into(),
    };
    let main = r#"
commands.add("arrange", "move the panels", function()
	retail_ui.hide("radar")
	retail_ui.move("chat", 10, 400)
	retail_ui.set("toolbar", { hidden = false, x = 200, y = 0 })
	retail_ui.reset("toolbar")
	print("bad", pcall(retail_ui.hide, "minimap"))
end)
"#;
    // The conformance host draws no game panels; this run offers them.
    let mut run = PluginRun::with_config(|c| {
        c.capabilities
            .push(dereth_plugin_api::HostCapability::RetailUi);
    });
    run.load(package("test.arranger", main));
    run.scripted_world("Tester", Vec::new());
    run.type_line("/arrange");
    run.advance(0.2);
    assert_eq!(
        run.retail_ui(),
        [
            "chat test.arranger hidden=- at=10,400",
            "radar test.arranger hidden=true at=-",
        ]
    );
    let bad = run.console("test.arranger");
    assert!(
        bad.len() == 1 && bad[0].starts_with("bad\tfalse"),
        "{bad:?}"
    );
    run.unload("test.arranger");
    assert!(run.retail_ui().is_empty(), "{:?}", run.retail_ui());
    note_asserted(
        "plugins.ui.a-plugin-hides-and-moves-the-games-panels-and-lets-go-when-it-unloads",
    );
}

/// Every other run gives an entry far longer than the host's own budget: a handler that works for
/// many of the host's budgets runs to its end, and the plugin is not faulted for it.
#[test]
fn a_run_lets_an_entry_run_far_past_the_hosts_own_budget() {
    let mut run = PluginRun::new();
    run.load(Package {
        origin: "long".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.long\"\nname = \"Long\"\nversion = \"1.0.0\"\napi = \"0.4\"\ncontexts = [\"pregame\", \"world\"]\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                b"task.after(100, function()\n\tlocal n = 0\n\tfor j = 1, 2000000 do n = n + j end\n\tprint(\"done\", n)\nend)\n"
                    .to_vec(),
            ),
        ]
        .into(),
    });
    run.advance(0.5);
    assert_eq!(run.console("test.long"), ["done\t2000001000000"]);
    assert_eq!(run.status("test.long"), "running");
}

/// The generated WIT is WIT: a WIT parser reads each game's package, with the records of its
/// events' data, and Dereth's with those of the operations' results.
#[test]
fn the_generated_wit_reads_as_wit_with_a_record_for_each_events_data() {
    use dereth_plugin_api::{schema, Game};
    for game in Game::ALL {
        let mut resolve = wit_parser::Resolve::default();
        let package = resolve
            .push_str(format!("{}.wit", game.name()), &schema::wit(game))
            .unwrap_or_else(|e| panic!("{}'s WIT does not read: {e:?}", game.title()));
        let events = resolve.packages[package]
            .interfaces
            .get("events")
            .copied()
            .unwrap_or_else(|| panic!("{}'s events", game.title()));
        let types = &resolve.interfaces[events].types;
        let names: &[&str] = match game {
            Game::Dereth => &[
                "chat-line",
                "ui-immediate-input",
                "nav-journey-leg",
                "place",
                "message",
            ],
            Game::Auberean => &[
                "chat-line",
                "notice-store",
                "store",
                "examination-line",
                "text-ref",
            ],
        };
        for name in names {
            assert!(types.contains_key(*name), "{}: {name}", game.title());
        }
        let results = resolve.packages[package].interfaces.get("results").copied();
        assert_eq!(
            results.is_some(),
            game.declares_results(),
            "{}",
            game.title()
        );
        if let Some(results) = results {
            let types = &resolve.interfaces[results].types;
            for name in ["vendor-info", "vendor-row", "spell", "inventory-items"] {
                assert!(types.contains_key(name), "{name}");
            }
        }
    }
}

fn core(case: &str, id: &'static str) {
    assert_case("core", case);
    note_asserted(id);
}

fn the_audit_names_each_loaded_plugin_and_the_permissions_its_manifest_names() {
    let dir = dereth_testkit::conformance::case("core", "chat-filter").dir;
    let mut run = PluginRun::new();
    run.load(read_package(&dir));
    let hook = PluginHook {
        host: run.into_host(),
    };
    let list = audit_reply(
        &ui_event(&AdminQueryPluginList { context: 7 }),
        Some(&hook as &dyn FrameHook),
    );
    let one = audit_reply(
        &ui_event(&AdminQueryPlugin {
            context: 8,
            plugin_name: "conformance.chatfilter".into(),
        }),
        Some(&hook as &dyn FrameHook),
    );
    let listed = matches!(&list, Some(AuditReply::List(r)) if r.context == 7 && r.plugin_list == "conformance.chatfilter 0.1.0");
    let described = matches!(&one, Some(AuditReply::One(r))
        if r.context == 8 && r.success == 1
            && r.name == "Conformance: chat-filter 0.1.0 (conformance.chatfilter)"
            && r.email == "permissions: chat.filter");
    assert!(listed && described, "list {list:?}, one {one:?}");
    note_asserted(
        "plugins.audit.the-audit-names-each-loaded-plugin-and-the-permissions-its-manifest-names",
    );
}

fn a_plugin_hears_each_line_and_prints_its_own_locally() {
    core(
        "chat-lines",
        "plugins.chat.a-plugin-hears-each-line-and-prints-its-own-locally",
    );
}

fn a_plugin_hides_incoming_lines() {
    core("chat-filter", "plugins.chat.a-plugin-hides-incoming-lines");
}

fn a_plugins_own_line_is_never_taken_for_a_command() {
    core(
        "chat-send",
        "plugins.chat.a-plugins-own-line-is-never-taken-for-a-command",
    );
}

fn a_claimed_command_reaches_its_plugin_and_the_clients_own_win() {
    core(
        "commands",
        "plugins.commands.a-claimed-command-reaches-its-plugin-and-the-clients-own-win",
    );
}

fn state_changes_arrive_in_the_order_the_client_applied_them() {
    core(
        "events-order",
        "plugins.events.state-changes-arrive-in-the-order-the-client-applied-them",
    );
}

fn a_plugin_reads_the_character_animating_through_a_stance_change() {
    core(
        "animating",
        "plugins.player.the-character-reads-animating-while-a-motion-it-was-given-plays",
    );
}

fn a_failing_or_runaway_plugin_is_suspended() {
    assert_case("core", "faults");
    core(
        "budget",
        "plugins.faults.a-failing-or-runaway-plugin-is-suspended-and-the-client-carries-on",
    );
}

fn a_plugin_that_needs_what_the_host_lacks_is_refused() {
    assert_case("core", "optional-unknown");
    core(
        "refused",
        "plugins.load.a-plugin-that-needs-what-the-host-lacks-is-refused-with-the-reason",
    );
}

fn a_one_x_host_runs_a_zero_x_plugin_as_one_for_one_zero() {
    core(
        "api-zero-as-one",
        "plugins.load.a-one-x-host-runs-a-plugin-for-any-zero-x-as-one-for-one-zero",
    );
}

fn a_manifest_naming_an_x_capability_is_refused() {
    core(
        "x-capability",
        "plugins.load.a-manifest-naming-an-x-capability-is-refused",
    );
}

fn a_plugin_for_a_newer_contract_is_refused_for_its_version_first() {
    core(
        "api-too-new",
        "plugins.load.a-plugin-for-a-newer-contract-is-refused-for-its-version-first",
    );
}

fn from_one_zero_a_plugin_meets_only_the_contract_it_declares() {
    assert_case("core", "api-gate-draft");
    core(
        "api-gate",
        "plugins.host.from-one-zero-a-plugin-meets-only-the-contract-it-declares",
    );
}

fn a_plugin_reaches_nothing_but_its_package_and_the_host() {
    core(
        "sandbox",
        "plugins.sandbox.a-plugin-reaches-nothing-but-its-package-and-the-host",
    );
}

fn the_character_store_opens_at_login_and_keeps_plain_values() {
    core(
        "store",
        "plugins.store.the-character-store-opens-at-login-and-keeps-plain-values",
    );
}

fn timers_and_sleeping_tasks_run_on_the_frame_clock() {
    assert_case("core", "budget-left");
    assert_case("core", "budget-left-compiled");
    core(
        "timers",
        "plugins.tasks.timers-and-sleeping-tasks-run-on-the-frame-clock",
    );
}

fn a_declared_window_takes_clicks_and_changes() {
    core(
        "ui-window",
        "plugins.ui.a-declared-window-takes-clicks-and-changes",
    );
}

fn a_click_loots_a_corpse_one_awaited_request_at_a_time() {
    core(
        "loot-by-hand",
        "plugins.actions.a-click-loots-a-corpse-one-awaited-request-at-a-time",
    );
}

fn a_plugin_closes_the_container_it_opened_and_clears_the_selection() {
    core(
        "close-and-clear",
        "plugins.actions.a-plugin-closes-the-container-it-opened-and-clears-the-selection",
    );
}

fn a_trade_and_a_salvage_end_at_the_servers_word() {
    core(
        "trade-and-salvage",
        "plugins.actions.a-trade-and-a-salvage-end-at-the-servers-word",
    );
}

/// Each capability the host says it has lets a plugin hear every event it brings; the case's table
/// of them is the plugin API's ([`HostCapability::events`]).
fn every_capability_a_host_names_is_backed() {
    use dereth_plugin_api::HostCapability;
    let main = std::fs::read_to_string(
        dereth_testkit::conformance::case("core", "capabilities-backed")
            .dir
            .join("main.lua"),
    )
    .expect("the case's plugin");
    let mut rows = 0;
    for c in HostCapability::ALL
        .iter()
        .filter(|c| !c.events().is_empty())
    {
        let quoted: Vec<String> = c.events().iter().map(|e| format!("\"{e}\"")).collect();
        let row = format!("[\"{}\"] = {{ {} }},", c.name(), quoted.join(", "));
        assert!(main.contains(&row), "the case's table lacks {row}");
        rows += 1;
    }
    assert_eq!(
        main.matches("] = {").count(),
        rows,
        "the case's table has a row of its own"
    );
    core(
        "capabilities-backed",
        "plugins.host.every-capability-a-host-names-is-backed",
    );
}

fn a_plugin_reads_a_vendors_terms_and_hears_its_list_change() {
    core(
        "vendor-terms",
        "plugins.actions.a-plugin-reads-a-vendors-terms-and-hears-its-list-change",
    );
}

fn an_item_used_on_a_target_sends_one_use_with_target_and_a_wielded_caster_stays_in_hand() {
    core(
        "use-on",
        "plugins.actions.an-item-used-on-a-target-sends-one-use-with-target-and-a-wielded-caster-stays-in-hand",
    );
}

fn an_appraisal_settles_its_promise_with_what_it_told() {
    core(
        "appraise",
        "plugins.actions.an-appraisal-settles-its-promise-with-what-it-told",
    );
}

fn without_a_gesture_an_action_needs_its_domain_and_the_worlds_leave() {
    core(
        "gestures",
        "plugins.actions.without-a-gesture-an-action-needs-its-domain-and-the-worlds-leave",
    );
}

fn a_plugin_works_the_camera_only_when_its_manifest_names_ui_camera() {
    assert_case("overlay", "camera-unnamed");
    assert_case("overlay", "camera");
    note_asserted("plugins.ui.a-plugin-works-the-camera-only-when-its-manifest-names-ui-camera");
}

fn the_players_pick_in_the_world_tells_the_object_and_leaves_the_selection() {
    assert_case("overlay", "world-pick");
    note_asserted(
        "plugins.events.the-players-pick-in-the-world-tells-the-object-and-leaves-the-selection",
    );
}

fn an_item_moved_into_a_container_goes_to_the_place_its_slot_names_counting_from_one() {
    core(
        "move-slot",
        "plugins.actions.an-item-moved-into-a-container-goes-to-the-place-its-slot-names-counting-from-one",
    );
}

fn a_give_to_an_object_the_world_does_not_hold_is_refused_and_the_item_stays() {
    core(
        "give-absent",
        "plugins.actions.a-give-to-an-object-the-world-does-not-hold-is-refused-and-the-item-stays",
    );
}

fn a_plugin_changes_the_shortcut_bar_only_after_the_players_gesture() {
    core(
        "shortcuts",
        "plugins.actions.a-plugin-changes-the-shortcut-bar-only-after-the-players-gesture",
    );
}

fn a_plugin_reads_the_shortcut_bar_hears_it_change_and_uses_a_slot_without_a_gesture() {
    core(
        "toolbar",
        "plugins.actions.a-plugin-reads-the-shortcut-bar-hears-it-change-and-uses-a-slot-without-a-gesture",
    );
}

fn a_plugin_gives_a_key_the_player_pressed_to_an_action_taking_it_from_whatever_had_it() {
    core(
        "bindings",
        "plugins.bindings.a-plugin-gives-a-key-the-player-pressed-to-an-action-taking-it-from-whatever-had-it",
    );
}

fn a_key_given_to_a_plugins_command_runs_it_as_a_gesture_and_comes_off_what_had_it() {
    core(
        "command-keys",
        "plugins.bindings.a-key-given-to-a-plugins-command-runs-it-as-a-gesture-and-comes-off-what-had-it",
    );
}

fn a_skill_is_trained_only_after_the_players_gesture_at_its_price_in_credits() {
    core(
        "train-skill",
        "plugins.actions.a-skill-is-trained-only-after-the-players-gesture-at-its-price-in-credits",
    );
}

fn the_global_world_and_character_stores_keep_values_within_their_quota() {
    core(
        "store-scopes",
        "plugins.store.the-global-world-and-character-stores-keep-values-within-their-quota",
    );
}

fn tabs_a_number_and_a_choice_take_the_players_changes() {
    assert_case("ui", "controls");
    note_asserted("plugins.ui.tabs-a-number-and-a-choice-take-the-players-changes");
}

fn the_plugin_bar_shows_each_plugin_and_toggles_its_main_window() {
    assert_case("ui", "bar");
    note_asserted("plugins.ui.the-plugin-bar-shows-each-plugin-and-toggles-its-main-window");
}

fn a_plugin_opens_and_closes_the_games_pages_after_the_players_gesture() {
    assert_case("ui", "retail-pages");
    note_asserted("plugins.ui.a-plugin-opens-and-closes-the-games-pages-after-the-players-gesture");
}

fn a_plugin_opens_and_closes_the_fellowship_page() {
    assert_case("ui", "fellowship-page");
    note_asserted("plugins.ui.a-plugin-opens-and-closes-the-fellowship-page");
}

fn a_resizable_window_takes_the_players_size_within_its_bounds() {
    assert_case("ui", "resize");
    note_asserted("plugins.ui.a-resizable-window-takes-the-players-size-within-its-bounds");
}

fn a_window_with_a_minimize_button_rolls_up_and_back() {
    assert_case("ui", "minimize");
    note_asserted("plugins.ui.a-window-with-a-minimize-button-rolls-up-and-back");
}

fn a_node_stretches_across_its_container_unless_it_keeps_its_own_size() {
    assert_case("ui", "layout-stretch");
    note_asserted("plugins.ui.a-node-stretches-across-its-container-unless-it-keeps-its-own-size");
}

fn growing_nodes_share_the_room_left_in_proportion_within_their_bounds() {
    assert_case("ui", "layout-grow");
    assert_case("ui", "layout-bounds");
    note_asserted("plugins.ui.growing-nodes-share-the-room-left-in-proportion-within-their-bounds");
}

fn a_nodes_own_width_bounds_win_over_its_least_width() {
    assert_case("ui", "layout-width-floor");
    note_asserted("plugins.ui.a-nodes-own-width-bounds-win-over-its-least-width");
}

fn a_button_or_toggle_shows_a_game_icon_and_a_toggle_its_state() {
    assert_case("ui", "icon-controls");
    note_asserted("plugins.ui.a-button-or-toggle-shows-a-game-icon-and-a-toggle-its-state");
}

fn a_canvas_that_fits_takes_the_room_left_and_draws_as_large_as_fits() {
    assert_case("ui", "canvas-fit");
    note_asserted("plugins.ui.a-canvas-that-fits-takes-the-room-left-and-draws-as-large-as-fits");
}

fn a_canvas_that_takes_the_pointer_hears_the_wheel_and_a_drag() {
    assert_case("ui", "canvas-pointer");
    note_asserted("plugins.ui.a-canvas-that-takes-the-pointer-hears-the-wheel-and-a-drag");
}

fn where_nothing_says_the_last_list_or_text_box_grows() {
    assert_case("ui", "layout-auto");
    note_asserted("plugins.ui.where-nothing-says-the-last-list-or-text-box-grows");
}

fn a_lists_columns_are_fixed_or_share_its_width() {
    assert_case("ui", "layout-columns");
    note_asserted("plugins.ui.a-lists-columns-are-fixed-or-share-its-width");
}

fn a_window_shorter_than_its_nodes_scrolls_through_them() {
    assert_case("ui", "layout-scroll");
    note_asserted("plugins.ui.a-window-shorter-than-its-nodes-scrolls-through-them");
}

fn with_tabs_only_the_pages_content_scrolls() {
    assert_case("ui", "layout-tabs-scroll");
    note_asserted("plugins.ui.with-tabs-only-the-pages-content-scrolls");
}

fn while_the_huds_are_unlocked_a_huds_controls_take_no_input() {
    assert_case("ui", "hud-unlock");
    note_asserted("plugins.ui.while-the-huds-are-unlocked-a-huds-controls-take-no-input");
}

fn the_spell_book_is_read_whole_or_a_page_at_a_time() {
    core(
        "spell-book",
        "plugins.game.the-spell-book-is-read-whole-or-a-page-at-a-time",
    );
}

fn a_spell_is_found_by_its_name_known_ones_first() {
    core(
        "spell-find",
        "plugins.game.a-spell-is-found-by-its-name-known-ones-first",
    );
}

/// The spec's mini-control example runs: its strip shows each switch with the icon of the spell it
/// names, found by name (a known spell's, where one name is several spells), and a command turns a
/// switch.
#[test]
fn the_mini_control_example_shows_each_switch_with_its_spells_icon() {
    let dir =
        dereth_testkit::conformance::workspace_root().join("docs/plugins/examples/mini-control");
    let mut run = PluginRun::new().with_spells(
        &[
            (4930, "Flame Bolt I", 1),
            (982, "Sprint Self I", 4),
            (581, "Item Enchantment Mastery Self I", 3),
        ],
        false,
    );
    run.load(read_package(&dir));
    run.scripted_world("Tester", Vec::new());
    run.type_line("/mini 3");
    run.advance(0.5);
    assert_eq!(
        run.status("example.mini-control"),
        "running",
        "{:?}",
        run.console("example.mini-control")
    );
    let ui = run.ui_dump();
    for (node, spell, on) in [
        ("fight", 27, true),
        ("buff", 1, true),
        ("heal", 15, true),
        ("move", 982, true),
        ("loot", 581, false),
    ] {
        let line = ui
            .lines()
            .find(|l| l.contains(&format!("toggle #{node} ")))
            .unwrap_or_else(|| panic!("no {node} in {ui}"));
        assert!(
            line.contains(&format!("icon={}", 0x0600_0000_u32 | spell)),
            "{line}"
        );
        assert!(line.contains(&format!("value={on}")), "{line}");
    }
}

fn a_hud_is_kept_with_its_anchor_and_changes_like_a_window() {
    assert_case("ui", "hud");
    note_asserted("plugins.ui.a-hud-is-kept-with-its-anchor-and-changes-like-a-window");
}

fn markers_are_kept_with_what_they_mark_and_go_when_removed_or_due() {
    assert_case("overlay", "markers");
    note_asserted(
        "plugins.overlay.markers-are-kept-with-what-they-mark-and-go-when-removed-or-due",
    );
}

fn an_image_shows_a_png_from_the_package_or_one_fetched() {
    assert_case("ui", "image");
    note_asserted("plugins.ui.an-image-shows-a-png-from-the-package-or-one-fetched");
}

fn requests_reach_only_the_listed_domains_over_https() {
    assert_case("core", "net");
    assert_case("core", "net-unnamed");
    note_asserted("plugins.net.requests-reach-only-the-listed-domains-over-https");
}

fn a_published_policy_sets_each_domains_rule_and_denies_the_rest() {
    assert_case("core", "policy");
    note_asserted("plugins.policy.a-published-policy-sets-each-domains-rule-and-denies-the-rest");
}

fn a_move_turns_toward_the_place_runs_and_stops_within_range() {
    assert_case("nav", "move-to");
    note_asserted("plugins.nav.a-move-turns-toward-the-place-runs-and-stops-within-range");
}

fn movement_without_a_gesture_needs_its_domain_and_the_worlds_leave() {
    assert_case("nav", "automated");
    note_asserted("plugins.nav.movement-without-a-gesture-needs-its-domain-and-the-worlds-leave");
}

fn a_follow_holds_within_range_until_stopped() {
    assert_case("nav", "follow");
    note_asserted("plugins.nav.a-follow-holds-within-range-until-stopped");
}

fn a_held_motion_presses_a_movement_control_for_the_time_asked() {
    assert_case("nav", "motion");
    note_asserted("plugins.nav.a-held-motion-presses-a-movement-control-for-the-time-asked");
}

fn two_controls_held_together_move_the_character_on_a_diagonal() {
    assert_case("nav", "diagonal");
    note_asserted("plugins.nav.two-controls-held-together-move-the-character-on-a-diagonal");
}

fn a_jump_faces_its_heading_charges_for_the_time_asked_and_leaps_the_way_held() {
    assert_case("nav", "jump");
    note_asserted(
        "plugins.nav.a-jump-faces-its-heading-charges-for-the-time-asked-and-leaps-the-way-held",
    );
}

fn a_path_move_runs_through_its_points_with_the_forward_key() {
    assert_case("nav", "move-along");
    note_asserted("plugins.nav.a-path-move-runs-through-its-points-with-the-forward-key");
}

fn a_move_along_through_packed_places_runs_them_as_the_places_listed() {
    assert_case("nav", "move-along-packed");
    note_asserted("plugins.nav.a-move-along-through-packed-places-runs-them-as-the-places-listed");
}

fn a_move_chained_on_arrival_keeps_the_run_lock() {
    assert_case("nav", "move-chain");
    note_asserted("plugins.nav.a-move-chained-on-arrival-keeps-the-run-lock");
}

fn a_vtank_route_is_walked_point_by_point() {
    assert_case("nav", "route");
    note_asserted("plugins.nav.a-vtank-route-is-walked-point-by-point");
}

fn a_journey_reaches_a_dungeon_through_the_portal_that_leads_there() {
    assert_case("nav", "journey");
    note_asserted("plugins.nav.a-journey-reaches-a-dungeon-through-the-portal-that-leads-there");
}

fn a_refused_portal_is_learned_and_the_journey_planned_again() {
    assert_case("nav", "journey-refused");
    note_asserted("plugins.nav.a-refused-portal-is-learned-and-the-journey-planned-again");
}

fn a_journey_a_creature_stops_says_which_creature() {
    assert_case("nav", "journey-creature");
    note_asserted("plugins.nav.a-journey-creatures-stop-says-which-and-does-not-go-back-and-forth");
}

fn a_journey_a_door_stops_says_which_door_and_goes_through_once_it_is_opened() {
    assert_case("nav", "journey-door");
    note_asserted(
        "plugins.nav.a-journey-a-door-stops-says-which-door-and-goes-through-once-it-is-opened",
    );
}

fn a_plan_answers_the_journey_without_moving() {
    assert_case("nav", "journey-plan");
    note_asserted("plugins.nav.a-plan-answers-the-journey-without-moving");
}

fn a_search_finds_the_nearest_names_each_word_begins_and_goes_on_from_the_last() {
    assert_case("nav", "search");
    note_asserted(
        "plugins.nav.a-search-finds-the-nearest-names-each-word-begins-and-goes-on-from-the-last",
    );
}

fn a_list_of_known_places_that_narrows_nothing_answers_a_page_nearest_first() {
    assert_case("nav", "known-places-paged");
    note_asserted(
        "plugins.nav.a-list-of-known-places-that-narrows-nothing-answers-a-page-nearest-first",
    );
}

fn a_walking_route_goes_round_walls_and_through_doors_and_a_line_of_sight_stops_at_them() {
    assert_case("nav", "path");
    note_asserted(
        "plugins.nav.a-walking-route-goes-round-walls-and-through-doors-and-a-line-of-sight-stops-at-them",
    );
}

fn a_journey_needs_its_domain_and_ends_when_stopped_or_interrupted() {
    assert_case("nav", "journey-automated");
    assert_case("nav", "journey-stop");
    note_asserted("plugins.nav.a-journey-needs-its-domain-and-ends-when-stopped-or-interrupted");
}

fn a_journey_is_drawn_until_the_plugin_hides_it() {
    assert_case("overlay", "journey");
    assert_case("overlay", "journey-hidden");
    note_asserted("plugins.overlay.a-journey-is-drawn-until-the-plugin-hides-it");
}

fn a_plugin_is_active_only_in_the_parts_of_the_session_it_names() {
    assert_case("pregame", "contexts");
    note_asserted("plugins.pregame.a-plugin-is-active-only-in-the-parts-of-the-session-it-names");
}

fn a_plugin_picks_a_character_and_retries_a_refused_entry() {
    assert_case("pregame", "auto-login");
    note_asserted("plugins.pregame.a-plugin-picks-a-character-and-retries-a-refused-entry");
}

/// Asked of the server at each want a plugin says, at most once a second, and again in each new
/// session; stopped with the last plugin's.
fn a_plugin_keeps_its_fellows_vitals_live_until_none_wants_them() {
    assert_case("core", "fellowship-watch");
    assert_case("pregame", "fellowship-watch-again");
    note_asserted("plugins.actions.a-plugin-keeps-its-fellows-vitals-live-until-none-wants-them");
}

fn a_plugin_tells_an_object_something_by_its_id() {
    core(
        "tell-by-id",
        "plugins.chat.a-plugin-tells-an-object-something-by-its-id",
    );
}

fn a_plugins_log_out_can_leave_a_notice_on_the_character_screen() {
    assert_case("pregame", "logout-notice");
    note_asserted("plugins.pregame.a-plugins-log-out-can-leave-a-notice-on-the-character-screen");
}

fn a_world_that_denies_session_control_refuses_a_plugins_entry() {
    assert_case("pregame", "denied");
    note_asserted("plugins.pregame.a-world-that-denies-session-control-refuses-a-plugins-entry");
}

/// A world that publishes no policy allows every kind of automation, with a gesture or without,
/// and session control too: a plugin hears so, and a published policy that names none denies them.
fn a_plugin_that_names_no_permission_may_do_what_each_covers() {
    core(
        "unasked",
        "plugins.permissions.a-plugin-that-names-no-permission-may-do-what-each-covers",
    );
}

/// Two clients on one bus, each with the peers case loaded: a message the leader sends reaches
/// the follower's copy with the leader's character, and not the leader's own; a third client
/// beyond a world's cap of one is not heard.
fn a_plugin_hears_its_copies_in_the_other_clients() {
    use dereth_plugin_host::LocalBus;
    let dir = dereth_testkit::conformance::case("peers", "echo").dir;
    let bus = LocalBus::new();
    let client = |name: &str, cap: Option<u32>| {
        let mut run = PluginRun::new().with_peers(Box::new(bus.endpoint()));
        if let Some(c) = cap {
            let mut p = dereth_plugin_api::WorldPolicy::unpublished();
            p.peers_local = Some(c);
            run.host().set_world_policy(p);
        }
        run.load(read_package(&dir));
        run.scripted_world(name, Vec::new());
        run
    };
    let mut leader = client("Leader", None);
    let mut follower = client("Follower", Some(1));
    let mut third = client("Third", None);
    leader.type_line("/hello");
    third.type_line("/hello");
    for run in [&mut leader, &mut follower, &mut third] {
        run.advance(0.2);
    }
    let heard = follower.console("conformance.peers");
    assert_eq!(
        heard,
        ["heard\tLeader\tgreet\t1\tLeader"],
        "the follower hears the leader, and not the third client beyond its world's cap of one"
    );
    assert_eq!(
        leader.console("conformance.peers"),
        ["heard\tThird\tgreet\t1\tThird"],
        "the leader hears the third client, never itself"
    );
    // The case's name, for the census of cases: "echo".
    note_asserted("plugins.peers.a-plugin-hears-its-copies-in-the-other-clients");
}

fn a_plugin_fights_through_the_combat_controls() {
    assert_case("automation", "combat");
    note_asserted("plugins.automation.a-plugin-fights-through-the-combat-controls");
}

fn a_player_killers_automation_stops_where_the_world_says() {
    assert_case("automation", "pk");
    note_asserted("plugins.automation.a-player-killers-automation-stops-where-the-world-says");
}

fn read_parity_limits_a_search_to_the_radar_and_the_pack() {
    assert_case("automation", "parity");
    note_asserted("plugins.automation.read-parity-limits-a-search-to-the-radar-and-the-pack");
}

fn a_meta_runs_its_states_rules_on_a_timer() {
    assert_case("automation", "meta");
    note_asserted("plugins.automation.a-meta-runs-its-states-rules-on-a-timer");
}

fn portal_space_and_death_are_heard_in_order() {
    assert_case("automation", "portal-death");
    note_asserted("plugins.automation.portal-space-and-death-are-heard-in-order");
}

fn a_watchdog_moves_a_still_meta_on() {
    assert_case("automation", "watchdog");
    note_asserted("plugins.automation.a-watchdog-moves-a-still-meta-on");
}

fn expressions_evaluate_in_vtanks_language() {
    assert_case("automation", "expressions");
    note_asserted("plugins.automation.expressions-evaluate-in-vtanks-language");
}

fn a_vtank_meta_file_imports_and_runs_in_vtanks_order() {
    assert_case("automation", "met-import");
    assert_case("automation", "meta-once");
    note_asserted("plugins.automation.a-vtank-meta-file-imports-and-runs-in-vtanks-order");
}

fn a_vtank_meta_file_read_as_data_writes_back_as_vtank_writes_it() {
    assert_case("automation", "met-write");
    note_asserted(
        "plugins.automation.a-vtank-meta-file-read-as-data-writes-back-as-vtank-writes-it",
    );
}

fn stopping_and_letting_go_are_always_allowed() {
    assert_case("automation", "let-go");
    note_asserted("plugins.automation.stopping-and-letting-go-are-always-allowed");
}

fn stopping_an_attack_cancels_it_and_fails_its_promise() {
    assert_case("automation", "combat-stop");
    note_asserted("plugins.automation.stopping-an-attack-cancels-it-and-fails-its-promise");
}

fn the_players_own_movement_ends_a_plugins_movement_and_comes_first() {
    assert_case("nav", "player-first");
    assert_case("nav", "player-yield");
    note_asserted("plugins.nav.the-players-own-movement-ends-a-plugins-movement-and-comes-first");
}

fn a_plugins_movement_gives_way_when_the_server_takes_control() {
    assert_case("nav", "server-control");
    note_asserted("plugins.nav.a-plugins-movement-gives-way-when-the-server-takes-control");
}

fn an_unloaded_or_suspended_plugin_lets_go_of_the_character() {
    assert_case("nav", "released");
    assert_case("nav", "suspended");
    assert_case("automation", "attack-released");
    note_asserted("plugins.nav.an-unloaded-or-suspended-plugin-lets-go-of-the-character");
}

fn an_attack_settles_on_what_the_server_does_with_it() {
    assert_case("automation", "attack-outcomes");
    note_asserted("plugins.automation.an-attack-settles-on-what-the-server-does-with-it");
}

fn an_attacks_swing_goes_only_at_its_target() {
    assert_case("automation", "attack-target");
    note_asserted("plugins.automation.an-attacks-swing-goes-only-at-its-target");
}

fn a_plugin_crafts_by_the_worlds_recipe_answer_and_answers_its_own_craft_question() {
    assert_case("automation", "craft");
    note_asserted("plugins.automation.a-plugin-crafts-by-the-worlds-recipe-answer-and-answers-its-own-craft-question");
}

fn a_plugin_answers_the_question_after_its_own_give_or_use() {
    assert_case("automation", "confirm");
    note_asserted("plugins.automation.a-plugin-answers-the-question-after-its-own-give-or-use");
}

fn a_plugin_may_answer_a_question_put_to_the_character() {
    assert_case("automation", "answers");
    note_asserted("plugins.automation.a-plugin-may-answer-a-question-put-to-the-character");
}

fn answering_a_question_put_to_the_character_is_a_social_action() {
    assert_case("automation", "answers-gated");
    note_asserted(
        "plugins.automation.answering-a-question-put-to-the-character-is-a-social-action",
    );
}

fn a_heal_is_its_own_domain_and_a_debuff_is_cast_once_per_target() {
    assert_case("automation", "heal-debuff");
    note_asserted(
        "plugins.automation.a-heal-is-its-own-domain-and-a-debuff-is-cast-once-per-target",
    );
}

fn beneficial_spells_on_another_character_are_their_own_domain() {
    assert_case("automation", "support");
    note_asserted("plugins.automation.beneficial-spells-on-another-character-are-their-own-domain");
}

// The `#[test]` beside each, which runs it and checks its declaration.

fn a_record_still_being_read_answers_nil_and_pending_until_the_host_has_it() {
    assert_case("core", "data-pending");
    note_asserted(
        "plugins.game.a-record-still-being-read-answers-nil-and-pending-until-the-host-has-it",
    );
}

fn a_typed_line_is_read_as_its_verb_and_its_trimmed_arguments() {
    assert_case("core", "command-line");
    note_asserted("plugins.commands.a-typed-line-is-read-as-its-verb-and-its-trimmed-arguments");
}

fn a_plugin_listens_only_for_the_events_and_messages_the_api_names() {
    assert_case("core", "event-names");
    note_asserted("plugins.events.a-plugin-listens-only-for-the-events-and-messages-the-api-names");
}

fn an_error_names_the_entry_file_by_its_path_and_a_module_by_its_name() {
    assert_case("core", "chunk-names");
    note_asserted(
        "plugins.faults.an-error-names-the-entry-file-by-its-path-and-a-module-by-its-name",
    );
}

fn a_plugins_vm_has_luaus_libraries_and_its_console_cuts_a_long_line() {
    assert_case("core", "console-and-libraries");
    note_asserted(
        "plugins.sandbox.a-plugins-vm-has-luaus-libraries-and-its-console-cuts-a-long-line",
    );
}

fn a_tables_keys_cross_as_text_and_the_character_store_waits_for_login() {
    assert_case("core", "store-keys");
    note_asserted(
        "plugins.store.a-tables-keys-cross-as-text-and-the-character-store-waits-for-login",
    );
}

fn timers_due_together_fire_in_the_order_they_were_started() {
    assert_case("core", "timer-order");
    note_asserted("plugins.tasks.timers-due-together-fire-in-the-order-they-were-started");
}

fn a_window_as_text_escapes_its_json_and_a_missing_node_is_named() {
    assert_case("ui", "tree-text");
    note_asserted("plugins.ui.a-window-as-text-escapes-its-json-and-a-missing-node-is-named");
}

fn a_plugin_reads_each_message_decoded_and_can_send_none() {
    core(
        "messages",
        "plugins.messages.a-plugin-reads-each-message-decoded-and-can-send-none",
    );
}

fn a_plugin_hears_objects_change_and_move_and_finds_them_by_their_properties() {
    core(
        "objects",
        "plugins.objects.a-plugin-hears-objects-change-and-move-and-finds-them-by-their-properties",
    );
}

fn utilitybelts_additions_to_the_expression_language_evaluate_as_documented() {
    assert_case("automation", "expressions-ub");
    note_asserted(
        "plugins.automation.utilitybelts-additions-to-the-expression-language-evaluate-as-documented",
    );
}

fn a_plugin_sets_a_floor_under_the_worlds_light_and_reads_the_light_drawn() {
    assert_case("overlay", "light");
    note_asserted(
        "plugins.overlay.a-plugin-sets-a-floor-under-the-worlds-light-and-reads-the-light-drawn",
    );
}

fn the_last_floor_set_under_the_worlds_light_stands_for_every_plugin() {
    assert_case("overlay", "light-last-caller");
    note_asserted(
        "plugins.overlay.the-last-floor-set-under-the-worlds-light-stands-for-every-plugin",
    );
}

fn a_floor_under_the_worlds_light_goes_when_the_plugin_that_set_it_stops() {
    assert_case("overlay", "light-reset");
    note_asserted(
        "plugins.overlay.a-floor-under-the-worlds-light-goes-when-the-plugin-that-set-it-stops",
    );
}

/// Every Core case, run on the driver's host without what needs the game drawn, as a headless
/// or a terminal client offers it: each holds, and a plugin that requires the world's light is
/// refused (played past the runner, which would leave it out as not offered).
fn a_host_that_draws_nothing_passes_every_core_case() {
    use dereth_testkit::conformance::{case, cases, run_drawing_nothing, DerethFixture};
    let mut failed = Vec::new();
    let all = cases("core");
    for c in &all {
        let run = run_drawing_nothing(c);
        if !run.passed() {
            failed.push(format!("{}: {:?}", run.case, run.verdict));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(all.len() > 40, "only {} core cases", all.len());
    assert_eq!(
        run_drawing_nothing(&case("overlay", "light")).verdict,
        dereth_testkit::conformance::Verdict::Skip("not offered: world.light".to_owned())
    );
    let lit = dereth_plugin_conformance::run_case(
        &mut DerethFixture::drawing_nothing(),
        &case("overlay", "light").case,
    )
    .outcome
    .expect("run to its end");
    assert!(
        lit.status == "absent" && lit.console.is_empty(),
        "a plugin requiring world.light ran on a host that draws nothing: {lit:?}"
    );
    note_asserted("plugins.host.a-host-that-draws-nothing-passes-every-core-case");
}

fn a_plugin_draws_a_kept_path_in_the_world() {
    assert_case("overlay", "path");
    assert_case("overlay", "journey-own-path");
    assert_case("overlay", "path-replaced");
    note_asserted("plugins.overlay.a-plugin-draws-a-kept-path-in-the-world");
}

fn places_given_packed_draw_the_same_marks_as_the_places_listed() {
    assert_case("overlay", "points-packed");
    assert_case("overlay", "path-packed");
    note_asserted("plugins.overlay.places-given-packed-draw-the-same-marks-as-the-places-listed");
}

fn a_plugin_draws_lines_rings_squares_text_and_nametags_in_the_world() {
    assert_case("overlay", "shapes");
    note_asserted(
        "plugins.overlay.a-plugin-draws-lines-rings-squares-text-and-nametags-in-the-world",
    );
}

fn a_plugins_batch_of_world_drawing_replaces_the_one_before() {
    assert_case("overlay", "batch");
    note_asserted("plugins.overlay.a-plugins-batch-of-world-drawing-replaces-the-one-before");
}

fn a_canvas_and_a_chart_draw_what_a_plugin_gives_them() {
    assert_case("ui", "canvas");
    note_asserted("plugins.ui.a-canvas-and-a-chart-draw-what-a-plugin-gives-them");
}

fn text_inputs_sliders_rich_list_cells_tooltips_and_toasts_work_as_declared() {
    assert_case("ui", "inputs");
    note_asserted(
        "plugins.ui.text-inputs-sliders-rich-list-cells-tooltips-and-toasts-work-as-declared",
    );
}

fn a_hotkey_runs_its_plugins_command_as_a_gesture() {
    assert_case("ui", "hotkeys");
    note_asserted("plugins.ui.a-hotkey-runs-its-plugins-command-as-a-gesture");
}

fn a_mark_may_stay_on_top_of_what_stands_in_front_and_nametags_keep_to_the_nearest() {
    assert_case("overlay", "depth");
    note_asserted(
        "plugins.overlay.a-mark-may-stay-on-top-of-what-stands-in-front-and-nametags-keep-to-the-nearest",
    );
}

/// The spec's case, and on a host that tells no presses on its map: there a plugin's listening
/// for them is refused, and a press reaches no one.
fn a_press_on_the_map_is_heard_where_it_falls() {
    use dereth_client_contract::panels::map::{MapButton, MapClick};
    assert_case("overlay", "map-click");
    let mut run = PluginRun::with_config(|c| {
        c.capabilities
            .retain(|c| *c != dereth_plugin_api::HostCapability::MapClicks);
    });
    run.load(Package {
        origin: "deaf".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.deaf\"\nname = \"Deaf\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                b"print(pcall(on, 'map.clicked', function() print('heard') end))\n".to_vec(),
            ),
        ]
        .into(),
    });
    run.scripted_world("Tester", Vec::new());
    run.map_click(&MapClick {
        ns: 42.3,
        ew: 33.8,
        button: MapButton::Left,
        ctrl: false,
        shift: false,
        alt: false,
    });
    let said = run.console("test.deaf");
    assert!(
        said.len() == 1 && said[0].starts_with("false") && said[0].contains("map.clicks"),
        "the listening is refused, and the press heard by no one: {said:?}"
    );
    note_asserted("plugins.overlay.a-press-on-the-map-is-heard-where-it-falls");
}

/// The cases about an entry's time budget run at the host's own budget, timed as each entry runs:
/// the runaway plugin is stopped by it until it is suspended, in a small part of the time one
/// unhurried entry may take (an unhurried run of the case takes three of those).
#[test]
fn a_budget_case_stops_its_runaway_plugin_at_the_hosts_own_budget() {
    use dereth_testkit::conformance::{cases, profiles, Budget, BUDGET_CASES};
    use dereth_testkit::plugins::UNHURRIED_BUDGET_MS;
    assert!(!BUDGET_CASES.is_empty());
    let marked: Vec<String> = profiles()
        .iter()
        .flat_map(|p| cases(p))
        .filter(|c| c.header.budget == Budget::Host)
        .map(|c| c.id())
        .collect();
    assert_eq!(
        marked, BUDGET_CASES,
        "the cases whose header says budget = \"host\""
    );
    for c in BUDGET_CASES {
        let (profile, name) = c.split_once('/').expect("a budget case is profile/case");
        let started = std::time::Instant::now();
        let out = assert_case(profile, name);
        let took = started.elapsed();
        assert_eq!(out.status, "suspended", "{c}");
        assert!(
            took.as_secs_f64() * 1000.0 < UNHURRIED_BUDGET_MS,
            "{c} took {took:?}: its entries ran unhurried"
        );
    }
}

/// Behaviour: plugins.faults.a-failing-or-runaway-plugin-is-suspended-and-the-client-carries-on
/// A host takes an entry's time from the plugin's share of the frames after it, 64 of them at most,
/// and the plugin waits them out. `core/budget` gives a host the frames to stop its plugin three
/// times all the same, here on a machine that takes an hour over every entry.
#[test]
fn the_budget_case_leaves_the_slowest_machine_the_frames_to_suspend_its_plugin() {
    use dereth_plugin_api::engine::{Limits, VmClock};
    use dereth_plugin_host::{MemoryStorage, PluginHost, StaticSource};
    use std::time::Duration;

    /// An hour passes from each reading to the next.
    #[derive(Debug, Default)]
    struct AnHourAReading(std::cell::Cell<u32>);
    impl VmClock for AnHourAReading {
        fn now(&self) -> Duration {
            self.0.set(self.0.get() + 1);
            Duration::from_secs(3600) * self.0.get()
        }
    }

    let case = dereth_testkit::conformance::case("core", "budget");
    let mut config = dereth_testkit::plugins::conformance_config();
    config.limits.call_budget_ms = Limits::default().call_budget_ms;
    let mut run = PluginRun::on_host(
        PluginHost::new(
            config,
            Box::new(dereth_plugin_lua::LuauEngine::dereth()),
            Box::new(StaticSource::default()),
            Box::new(MemoryStorage::default()),
        )
        .with_vm_clock(Box::new(AnHourAReading::default())),
    );
    run.load(read_package(&case.dir));
    run.advance_to(case.seconds);
    let plugins = run.host().plugins();
    assert_eq!(plugins.len(), 1);
    assert_eq!(
        plugins[0].status,
        "suspended",
        "within the case's {} seconds: {:?}",
        case.seconds,
        run.host().console("conformance.budget")
    );
}

/// Behaviour: plugins.conformance.this-clients-driver-passes-every-profile-it-claims-through-the-runner
/// The whole suite through the conformance runner, with the driver as its fixture in the runner's
/// own process: every profile the driver claims passes, none incomplete, and its report backs its
/// claims (`dereth/testkit/conformance-claims.toml`), so a case added to the suite counts at once.
#[test]
fn the_driver_passes_every_profile_it_claims_through_the_runner() {
    use dereth_testkit::conformance::{claims, suite, DerethFixture};
    let claims = claims();
    let options = dereth_plugin_conformance::Options {
        profiles: Some(claims.profiles.clone()),
        ..dereth_plugin_conformance::Options::default()
    };
    let report =
        dereth_plugin_conformance::run_suite(&mut DerethFixture::new(), &suite(), &options)
            .expect("the suite runs");
    let unbacked = claims.problems(&report);
    assert!(
        report.passes() && unbacked.is_empty(),
        "{}\n{}",
        report.summary(),
        unbacked.join("\n")
    );
    assert!(
        report.cases.len() > 180,
        "only {} cases",
        report.cases.len()
    );
}

/// A host that draws nothing cannot offer the game's own panels a case asks its host for, nor can
/// the driver set up a host key it does not know: the case is left out for what the fixture lacks,
/// naming the key as a case's needs name it; the host that draws runs it.
#[test]
fn a_host_key_the_driver_cannot_set_up_leaves_the_case_out_for_it() {
    use dereth_plugin_conformance::{select, Fixture as _};
    use dereth_testkit::conformance::{case, run, run_drawing_nothing, DerethFixture, Verdict};
    for name in ["retail-pages", "fellowship-page"] {
        let c = case("ui", name);
        assert_eq!(
            run_drawing_nothing(&c).verdict,
            Verdict::Lacks("host.retail_ui".to_owned()),
            "{name}"
        );
        assert!(run(&c).passed(), "{name}");
    }
    let mut weather = case("core", "timers").case;
    weather
        .host
        .insert("weather".to_owned(), serde_json::Value::Bool(true));
    weather
        .header
        .as_mut()
        .expect("a header")
        .needs
        .push("host.weather".to_owned());
    let host = DerethFixture::new().describe().expect("described");
    assert_eq!(
        select(&weather, &host),
        Some(Verdict::Lacks("host.weather".to_owned()))
    );
    // Asked anyway, the fixture says what it lacks rather than guessing at the key.
    assert_eq!(
        dereth_plugin_conformance::run_case(&mut DerethFixture::new(), &weather).verdict,
        Verdict::Lacks("host.weather".to_owned())
    );
}

/// The compiled test plugins' `plugin.wasm`s were built from their sources: the source hash the
/// author's tool wrote into each is the hash of its crate's files as they are. Rebuild one with
/// `cargo run -p dereth-plugin -- build <its source> <its package>`: the compiled XP Meter's
/// `dereth/testkit/tests/fixtures/compiled-plugin/source` into `.../compiled-plugin/package`, the
/// conformance case's `dereth/testkit/tests/fixtures/budget-left-compiled/source` into
/// `docs/plugins/conformance/core/budget-left-compiled`.
#[test]
fn the_compiled_test_plugins_module_is_built_from_its_sources() {
    let root = dereth_testkit::conformance::workspace_root();
    assert_built_from(
        &compiled_fixture().join("source"),
        &compiled_fixture().join("package/plugin.wasm"),
    );
    assert_built_from(
        &root.join("dereth/testkit/tests/fixtures/budget-left-compiled/source"),
        &dereth_testkit::conformance::case("core", "budget-left-compiled")
            .dir
            .join("plugin.wasm"),
    );
}

/// The module at `module` claims the hash of the crate at `krate` as it is.
fn assert_built_from(krate: &std::path::Path, module: &std::path::Path) {
    use dereth_plugin_host::source;
    let wasm = std::fs::read(module).expect("the module");
    // The component's own sections: an id, a LEB128 size and the payload; a custom one (id 0)
    // starts with its LEB128-sized name.
    let leb = |b: &[u8], at: &mut usize| -> usize {
        let (mut n, mut shift) = (0usize, 0);
        loop {
            let byte = b[*at];
            *at += 1;
            n |= usize::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return n;
            }
            shift += 7;
        }
    };
    let mut at = 8;
    let mut claimed = None;
    while at < wasm.len() {
        let id = wasm[at];
        at += 1;
        let size = leb(&wasm, &mut at);
        let end = at + size;
        if id == 0 {
            let mut p = at;
            let n = leb(&wasm, &mut p);
            if &wasm[p..p + n] == source::SOURCE_SECTION.as_bytes() {
                claimed = Some(String::from_utf8_lossy(&wasm[p + n..end]).into_owned());
            }
        }
        at = end;
    }
    let mut files = std::collections::BTreeMap::new();
    let mut stack = vec![std::path::PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for e in std::fs::read_dir(krate.join(&rel)).expect("the crate") {
            let e = e.expect("an entry");
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || (rel.as_os_str().is_empty() && name == "target") {
                continue;
            }
            let path = rel.join(&name);
            if e.file_type().expect("a type").is_dir() {
                stack.push(path);
            } else {
                let key = path
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                files.insert(key, std::fs::read(krate.join(&path)).expect("a file"));
            }
        }
    }
    assert_eq!(
        claimed.as_deref(),
        Some(source::hex(&source::source_hash(&files)).as_str()),
        "{} is not built from {} as it is",
        module.display(),
        krate.display()
    );
}

/// The conformance folders hold exactly the cases these scenarios run: a case nobody runs is a
/// claim nobody checks.
#[test]
fn every_case_is_run_by_a_scenario() {
    let source = concat!(
        include_str!("plugins.rs"),
        include_str!("plugins/audio.rs"),
        include_str!("plugins/immediate.rs"),
        include_str!("plugins/queries.rs"),
        include_str!("plugins/quests.rs"),
        include_str!("plugins/ubscript.rs"),
    );
    for profile in dereth_testkit::conformance::profiles() {
        for c in dereth_testkit::conformance::cases(&profile) {
            assert!(
                source.contains(&format!("\"{}\"", c.name)),
                "no scenario runs the {profile} case {}",
                c.name
            );
        }
    }
}

/// Each Lua function of the host's Lua layer, by the name a plugin calls it (`draw.batch`), with
/// the operations and actions it reaches: the names quoted where it calls the host.
fn lua_layer_calls() -> Vec<(String, Vec<String>)> {
    let root = dereth_testkit::conformance::workspace_root().join("core/plugin-lua/src");
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for file in ["base.lua", "dereth.lua"] {
        let text = std::fs::read_to_string(root.join(file)).expect("the Lua layer");
        // The table being read (`game`), and the table in it (`game.world`): a function of the
        // inner one is named by both, and its `__index` is the inner table itself, as a plugin
        // reads it (`game.player.name`).
        let (mut table, mut inner, mut function) = (None::<String>, None::<String>, None::<String>);
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("api.") {
                let (path, value) = rest.split_once(" = ").unwrap_or((rest, ""));
                inner = None;
                if value.starts_with("function") {
                    function = Some(path.to_owned());
                } else {
                    table = Some(path.to_owned());
                    function = None;
                }
            } else if line == "}" || line == "})" {
                table = None;
                inner = None;
                function = None;
            } else if let (Some(t), Some((key, value))) = (
                &table,
                line.strip_prefix('\t').and_then(|l| l.split_once(" = ")),
            ) {
                if let Some(key) = key.strip_prefix('\t') {
                    if let (Some(i), false) = (&inner, key.starts_with('\t')) {
                        if value.starts_with("function") && !key.contains(' ') {
                            function = Some(if key == "__index" {
                                format!("{t}.{i}")
                            } else {
                                format!("{t}.{i}.{key}")
                            });
                        }
                    }
                } else if value.starts_with("function") && !key.contains(' ') {
                    function = Some(format!("{t}.{key}"));
                    inner = None;
                } else if value.ends_with('{') && !key.contains(' ') {
                    inner = Some(key.to_owned());
                    function = None;
                } else {
                    inner = None;
                }
            }
            let Some(f) = &function else { continue };
            if !(line.contains("hostcall(") || line.contains("request(")) {
                continue;
            }
            let names = line
                .split('"')
                .skip(1)
                .step_by(2)
                .filter(|n| n.contains('.'))
                .map(str::to_owned);
            match out.iter_mut().find(|(n, _)| n == f) {
                Some((_, calls)) => calls.extend(names),
                None => out.push((f.clone(), names.collect())),
            }
        }
    }
    out
}

/// Whether `text` names `name` as a whole: neither side touches another letter, digit, `_` or `.`.
fn names(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
    text.match_indices(name).any(|(i, _)| {
        !text[..i].chars().next_back().is_some_and(word)
            && !text[i + name.len()..].chars().next().is_some_and(word)
    })
}

/// Every item a plugin reaches by name, of what kind, and the API version that added it:
/// each operation and the Lua function that is it one to one, each event, capability and dated
/// action, and each Lua function of the host's Lua layer, dated by the newest item it calls.
pub(crate) fn dated_items() -> Vec<(String, &'static str, dereth_plugin_api::ApiVersion)> {
    use dereth_plugin_api::{schema, ApiVersion, Game, HostCapability};
    let mut dated: Vec<(String, &'static str, ApiVersion)> = Vec::new();
    for op in schema::OPS {
        dated.push((op.name.to_owned(), "operation", op.since));
        if let Some(lua) = op.lua {
            dated.push((lua.to_owned(), "lua", op.since));
        }
    }
    for e in Game::Dereth.events() {
        dated.push((e.name.to_owned(), "event", e.since));
    }
    for c in HostCapability::ALL {
        dated.push((c.name().to_owned(), "capability", c.since()));
    }
    for (a, v) in schema::ACTIONS {
        dated.push(((*a).to_owned(), "action", *v));
    }
    for (function, calls) in lua_layer_calls() {
        let since = calls
            .iter()
            .filter_map(|c| dated.iter().find(|(n, ..)| n == c).map(|(.., v)| *v))
            .max();
        if let Some(v) = since {
            dated.push((function, "lua", v));
        }
    }
    dated
}

/// No case declares an older API version than the newest operation, action, event or
/// capability it uses (by its own name, or through the Lua function that reaches it), in its
/// plugin's manifest or as the version its header says it pins since: authors copy the cases, and
/// a version that understates what a plugin uses lets an older host load it, only for it to fail
/// mid-run.
#[test]
fn no_case_declares_an_older_api_than_the_newest_item_it_uses() {
    use dereth_plugin_api::ApiVersion;
    let mut dated: Vec<(String, ApiVersion)> = dated_items()
        .into_iter()
        .map(|(name, _, v)| (name, v))
        .collect();
    dated.retain(|(_, v)| *v > ApiVersion::FIRST_RELEASED);
    let mut wrong = Vec::new();
    for profile in dereth_testkit::conformance::profiles() {
        for c in dereth_testkit::conformance::cases(&profile) {
            let Ok(manifest) = std::fs::read_to_string(c.dir.join("plugin.toml")) else {
                continue;
            };
            let Some(api) = manifest
                .lines()
                .find_map(|l| l.strip_prefix("api = "))
                .and_then(|v| ApiVersion::parse(v.trim_matches('"')))
            else {
                continue;
            };
            let mut text = manifest.clone();
            for f in std::fs::read_dir(&c.dir).expect("the case").flatten() {
                if f.path().extension().is_some_and(|e| e == "lua") {
                    text.push_str(&std::fs::read_to_string(f.path()).expect("its Lua"));
                }
            }
            let newest = dated
                .iter()
                .filter(|(n, _)| names(&text, n))
                .max_by_key(|(_, v)| *v);
            if let Some((name, v)) = newest.filter(|(_, v)| *v > api) {
                wrong.push(format!(
                    "{profile}/{}: api {api}, but uses {name} ({v})",
                    c.name
                ));
            }
            let since = c.header.since;
            if let Some((name, v)) = newest.filter(|(_, v)| *v > since) {
                wrong.push(format!(
                    "{profile}/{}: since {since}, but uses {name} ({v})",
                    c.name
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn a_motion_with_no_time_is_held_until_the_plugin_lets_it_go() {
    assert_case("nav", "motion-held");
    note_asserted("plugins.nav.a-motion-with-no-time-is-held-until-the-plugin-lets-it-go");
}

fn a_turn_while_running_keeps_the_plugins_run_lock() {
    assert_case("nav", "face-running");
    note_asserted("plugins.nav.a-turn-while-running-keeps-the-plugins-run-lock");
}

fn a_turn_at_once_sets_the_heading_on_the_spot() {
    assert_case("nav", "face-at-once");
    note_asserted("plugins.nav.a-turn-at-once-sets-the-heading-on-the-spot");
}

fn a_turn_beside_a_held_control_keeps_it_held() {
    assert_case("nav", "face-held");
    note_asserted("plugins.nav.a-turn-beside-a-held-control-keeps-it-held");
}

fn a_move_turns_as_it_runs_and_stops_to_turn_only_when_sharp() {
    assert_case("nav", "move-steer");
    note_asserted("plugins.nav.a-move-turns-as-it-runs-and-stops-to-turn-only-when-sharp");
}

/// The spec's event tables (`docs/plugins/events.md`, between its markers) are what the API's
/// schema generates: every event the host delivers, each with its data. `DERETH_TEST_GOLDEN=1`
/// rewrites them.
#[test]
fn the_specs_event_tables_are_what_the_schema_generates() {
    const START: &str = "<!-- generated from the plugin API's schema: do not edit -->\n";
    const END: &str = "<!-- end of the generated tables -->";
    let path = dereth_testkit::conformance::workspace_root().join("docs/plugins/events.md");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let (head, rest) = text
        .split_once(START)
        .expect("the start of the generated tables");
    let (_, tail) = rest
        .split_once(END)
        .expect("the end of the generated tables");
    let want = format!(
        "{head}{START}\n{}\n{END}{tail}",
        dereth_plugin_api::schema::events::spec_tables(dereth_plugin_api::Game::Dereth)
    );
    if dereth_testkit::golden::rewriting() {
        std::fs::write(&path, &want).expect("written");
        return;
    }
    assert!(
        text == want,
        "docs/plugins/events.md's tables are not what the schema generates; DERETH_TEST_GOLDEN=1 rewrites them"
    );
}

/// The equipment slots the API names (`game.slots`) are the game's own location bits, and a Lua
/// plugin reads them by name and cannot change them.
#[test]
fn the_equipment_slots_the_api_names_are_the_games_location_bits() {
    use dereth_plugin_api::slots::slot;
    use dereth_rules::slots::loc;
    for (name, bits) in [
        ("head_wear", loc::HEAD_WEAR),
        ("chest_wear", loc::CHEST_WEAR),
        ("foot_wear", loc::FOOT_WEAR),
        ("chest_armor", loc::CHEST_ARMOR),
        ("lower_leg_armor", loc::LOWER_LEG_ARMOR),
        ("neck_wear", loc::NECK_WEAR),
        ("wrist_wear_left", loc::WRIST_WEAR_LEFT),
        ("finger_wear_right", loc::FINGER_WEAR_RIGHT),
        ("melee_weapon", loc::MELEE_WEAPON),
        ("shield", loc::SHIELD),
        ("missile_weapon", loc::MISSILE_WEAPON),
        ("missile_ammo", loc::MISSILE_AMMO),
        ("held", loc::HELD),
        ("two_handed", loc::TWO_HANDED),
        ("trinket", loc::TRINKET_ONE),
        ("cloak", loc::CLOAK),
        ("sigil_three", loc::SIGIL_THREE),
        ("armor", loc::ARMOR),
        ("clothing", loc::CLOTHING),
        ("wearable", loc::WEARABLE),
        ("weapon", loc::WEAPON),
    ] {
        assert_eq!(slot(name), Some(bits), "{name}");
    }
    let mut run = PluginRun::new();
    run.load(Package {
        origin: "slots".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.slots\"\nname = \"Slots\"\nversion = \"1.0.0\"\napi = \"0.17\"\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                b"print(game.slots.missile_ammo == 8388608)\n\
                  print(pcall(function() game.slots.missile_ammo = 1 end))\n\
                  print(game.slots.missile_ammo)\n"
                    .to_vec(),
            ),
        ]
        .into(),
    });
    let lines = run.console("test.slots");
    assert_eq!(lines.first().map(String::as_str), Some("true"), "{lines:?}");
    assert!(
        lines.get(1).is_some_and(|l| l.starts_with("false")),
        "{lines:?}"
    );
    assert_eq!(
        lines.get(2).map(String::as_str),
        Some("8388608"),
        "{lines:?}"
    );
}

/// The compiled-plugin interface (WIT), the Luau definitions and the frames of plugins in their
/// own process (JSON Schema) in the spec are what the API's schema generates, and each Lua function
/// the schema names is a function of the Lua API. `DERETH_TEST_GOLDEN=1` rewrites the three files.
#[test]
fn the_wit_interface_the_luau_definitions_and_the_frames_schema_are_what_the_schema_generates() {
    use dereth_plugin_api::{schema, Game};
    let root = dereth_testkit::conformance::workspace_root();
    for (file, text) in [
        (
            "docs/plugins/wit/dereth-plugin.wit",
            schema::wit(Game::Dereth),
        ),
        (
            "docs/plugins/dereth.d.luau",
            schema::luau_definitions(Game::Dereth),
        ),
        (
            "docs/plugins/remote/frames.schema.json",
            dereth_plugin_remote::schema::frames(Game::Dereth),
        ),
    ] {
        let path = root.join(file);
        if dereth_testkit::golden::rewriting() {
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
            std::fs::write(&path, &text).expect("written");
            continue;
        }
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            on_disk == text,
            "{file} is not what the schema generates; DERETH_TEST_GOLDEN=1 rewrites it"
        );
    }
    let mut main: String = schema::OPS
        .iter()
        .filter_map(|o| o.lua)
        .map(|l| format!("assert(type({l}) == \"function\", \"{l}\")\n"))
        .collect();
    main.push_str("print(\"all there\")\n");
    let package = Package {
        origin: "schema".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.schema\"\nname = \"Schema\"\nversion = \"1.0.0\"\napi = \"0.4\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into(),
    };
    let mut run = PluginRun::new();
    run.load(package);
    run.frame();
    assert_eq!(run.console("test.schema"), ["all there"]);
}

/// The spec's plugin reference (`docs/plugins/reference/`) is what the plugin interface's code
/// generates: the host operations, the permissions, the host capabilities, the UI node kinds and
/// the host's limits. `DERETH_TEST_GOLDEN=1` rewrites the pages.
#[test]
fn the_plugin_reference_is_what_the_code_generates() {
    use dereth_testkit::plugin_reference::{pages, REFERENCE_DIR};
    let dir = dereth_testkit::conformance::workspace_root().join(REFERENCE_DIR);
    for (file, text) in pages() {
        let path = dir.join(file);
        if dereth_testkit::golden::rewriting() {
            std::fs::create_dir_all(&dir).expect("the folder");
            std::fs::write(&path, &text).expect("written");
            continue;
        }
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            on_disk == text,
            "{REFERENCE_DIR}/{file} is not what the code generates; DERETH_TEST_GOLDEN=1 rewrites it"
        );
    }
}

fn a_plugin_reads_how_far_the_host_backs_each_capability() {
    use dereth_plugin_api::{Backing, HostCapability};
    let mut run = PluginRun::with_config(|c| {
        c.backing.insert(HostCapability::UiWindow, Backing::Kept);
        c.backing.insert(
            HostCapability::OverlayWorld,
            Backing::KeptParts(vec!["shape".into()]),
        );
    });
    run.load(Package {
        origin: "test".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.backing\"\nname = \"Backing\"\nversion = \"1.0.0\"\napi = \"0.8\"\n"
                    .to_vec(),
            ),
            (
                "main.lua".to_owned(),
                br#"
local c = host.capabilities
print(c["core"], c["ui.window"], c["overlay.world"].kept[1], c["net.http"], c["retail_ui"])
"#
                .to_vec(),
            ),
        ]
        .into(),
    });
    run.frame();
    assert_eq!(
        run.console("test.backing"),
        ["full\tkept\tshape\tfull\tnil"]
    );
    note_asserted("plugins.host.a-plugin-reads-how-far-the-host-backs-each-capability");
}

/// Behaviour: plugins.objects.a-plugin-hears-objects-change-and-move-and-finds-them-by-their-properties
#[test]
fn the_inventory_filter_finds_equipment_and_side_pack_items_and_excludes_loose_copies() {
    use dereth_rules::weenie::item_type;
    use dereth_testkit::plugins::ScriptedObject;
    const MAIN: &str = r#"
commands.add("owned", "show the weapons held and loose", function()
    for _, held in ipairs({ true, false }) do
        local ids = {}
        for _, o in ipairs(game.world:find({ inventory = held, class = "MeleeWeapon" })) do
            table.insert(ids, string.format("%x", o.id))
        end
        print(table.concat(ids, ","))
    end
end)
"#;
    let mut run = PluginRun::new();
    run.load(Package {
        origin: "inventory".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.owned\"\nname = \"Inventory\"\nversion = \"1.0.0\"\napi = \"0.7\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), MAIN.as_bytes().to_vec()),
        ]
        .into(),
    });
    let sword = |id| tank::held(id, "Sword", item_type::MELEE_WEAPON);
    run.scripted_world(
        "Tester",
        vec![
            tank::held(0x8000_0010, "Bag", item_type::CONTAINER),
            ScriptedObject {
                worn: true,
                locations: Some(0x0010_0000),
                ..sword(0x8000_0011)
            },
            ScriptedObject {
                container: Some(0x8000_0010),
                ..sword(0x8000_0012)
            },
            ScriptedObject {
                container: None,
                place: Some((42.2, 33.8)),
                ..sword(0x8000_0013)
            },
        ],
    );
    run.advance(0.5);
    run.type_line("/owned");
    assert_eq!(run.console("test.owned"), ["80000011,80000012", "80000013"]);
}

/// Behaviour: vitae.penalty.takes-the-skill-down-leaves-the-row-plain-and-spares-the-attributes
#[test]
fn a_plugin_and_its_loot_rules_see_buffs_and_vitae_without_a_skill_update() {
    use dereth_protocol::types::qualities::{Enchantment, Skill, StatMod};
    use dereth_rules::enchant::ench_type;
    let mut run = PluginRun::new().with_trainable_skills(&[(1, "Axe", 2)]);
    run.load(Package {
        origin: "skills".into(),
        files: [
            ("plugin.toml".to_owned(), b"id = \"test.skills\"\nname = \"Skills\"\nversion = \"1.0.0\"\napi = \"0.17\"\n".to_vec()),
            ("main.lua".to_owned(), br#"
local profile = require("dereth.loot").load("UTL\n1\n2\nAxe 120\n\n0;3;1000\n6\n120\n1\nAxe 95\n\n0;1;1000\n5\n95\n1\n")
task.every(100, function()
    local s = game.player.skills[1]
    if not s then return end
    local hit = profile:classify(game.player.id)
    print(string.format("%d/%d %s", s.current, s.base, hit and hit.action or "pass"))
end)
"#.to_vec()),
        ].into(),
    });
    run.scripted_world("Tester", Vec::new());
    run.world_mut().player_qualities_mut().unwrap().set_skill(
        1,
        Skill {
            sac: 2,
            init_level: 100,
            ..Skill::default()
        },
    );
    run.set_skill("Axe", 100);
    let read = |run: &mut PluginRun| {
        run.advance(0.3);
        run.printed()
            .pop()
            .expect("skill and loot decision")
            .trim_start_matches("[Skills] ")
            .to_owned()
    };
    assert_eq!(read(&mut run), "100/100 keep");
    let mastery = Enchantment {
        id: 100,
        duration: 1800.0,
        smod: StatMod {
            kind: ench_type::SKILL | ench_type::ADDITIVE,
            key: 1,
            value: 35.0,
        },
        ..Enchantment::default()
    };
    assert!(run
        .world_mut()
        .update_player_enchantment(&mastery, dereth_primitives::LocalTime(0.3)));
    assert_eq!(read(&mut run), "135/100 sell");
    run.world_mut().remove_player_enchantment(100);
    assert_eq!(read(&mut run), "100/100 keep");
    let penalty = Enchantment {
        id: 666,
        duration: -1.0,
        smod: StatMod {
            kind: ench_type::VITAE | ench_type::MULTIPLICATIVE,
            key: 0,
            value: 0.9,
        },
        ..Enchantment::default()
    };
    assert!(run
        .world_mut()
        .update_player_enchantment(&penalty, dereth_primitives::LocalTime(1.0)));
    assert_eq!(read(&mut run), "90/100 pass");
    run.world_mut().remove_player_enchantment(666);
    assert_eq!(read(&mut run), "100/100 keep");
}
