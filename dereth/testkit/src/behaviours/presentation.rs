//! Presentation -- the window, its size and display preferences, screenshots and shutdown.
//!
//! One file per subject, so that two changes adding rows at the same time do not edit the same
//! file. [`ROWS`] is in id order; the registry's own test asserts that, and that no id and no
//! evidence handle is repeated anywhere in it.

// `behaviour!` is `#[macro_export]`ed by `mod.rs` above this module's declaration, so it is in
// textual scope here and needs no import.
use super::{Behaviour, Evidence, Tier, RETAIL, THIS_CLIENT, TOOLING};

/// This subject's rows, in id order.
pub static ROWS: &[Behaviour] = &[
    behaviour! {
        id: "presentation.brightness.it-changes-the-games-own-picture-and-not-the-display",
        says: "The brightness setting is part of the game's own picture: a captured frame is \
               darker at the lowest setting and brighter at a high one than at the middle, by \
               about the factor the original's display curve used, because the curve is \
               applied as the picture is drawn rather than left to the display.",
        since: THIS_CLIENT,
        divergence: "CD-009",
        evidence: Evidence::Private("AC-EVID-GAMMA-IN-PICTURE"),
        station: "dereth-client::gpu::rendering::render_preferences::a_brighter_profile_draws_a_brighter_frame",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.clock.a-time-sync-puts-the-date-and-sky-on-the-shards-clock",
        says: "A single time sync from the shard moves the date shown on the map from this \
               session's own starting date onto the shard's calendar date.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-F71-CLOCK"),
        station: "dereth-client::gpu::presentation::world_clock_sync::one_time_sync_datagram_puts_the_map_s_date_on_the_shard_s_clock",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.crash.a-run-ended-by-a-lost-device-keeps-its-log-with-the-reason",
        says: "A run that ends because the graphics device was lost ends its crash log with an \
               exit record giving an error code and what the device said of why, and leaves the \
               log there; only a run that ends cleanly with no panic removes its log.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-DEVICE-LOST-CRASH-LOG"),
        station: "dereth-desktop::lib::crashlog::tests::a_run_ended_by_a_lost_device_keeps_its_log_with_the_reason",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.crash.every-run-keeps-a-log-that-records-a-panic",
        says: "Every run of the client opens a log of its own in the crash-logs folder of the \
               client's settings folder with a record of its start, and a run that panics adds the \
               panic and a backtrace to it before it dies and leaves it there.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-CRASH-LOG"),
        station: "dereth-client::cpu::presentation::crash_log::a_run_that_panics_leaves_the_panic_in_its_crash_log",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.device-lost.the-player-is-told-and-the-run-ends-in-an-error",
        says: "When the graphics device is lost (the driver removed or reset it, or the card \
               stopped responding) the client stops drawing and shows one error box saying the \
               graphics device was lost and the game has to close, with what the device said of \
               why under it; when it is closed the run ends with an error that gives the reason. \
               Any other failure to draw a frame ends the run as before, with no such box.",
        since: THIS_CLIENT,
        divergence: "CD-device-lost-ends-the-run",
        evidence: Evidence::Private("AC-EVID-DEVICE-LOST-ENDS-THE-RUN"),
        station: "dereth-client-runtime::lib::app::tests::a_lost_device_ends_the_run_with_the_box_and_the_reason",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.era.a-component-drags-from-the-create-spell-grid-onto-the-formula",
        says: "On the Create Spell page a carried component is picked up from the grid and \
               dragged onto the formula, where it is laid at the formula's end. While a \
               component (from the grid or the pack) is over the formula, the item slot's drag \
               hint shows on the place it would be laid, accepting while the formula has room and \
               refusing when it is full; it comes down when the drag leaves or drops. An empty \
               grid slot picks nothing up.",
        since: THIS_CLIENT,
        divergence: "CD-016",
        evidence: Evidence::Private("AC-EVID-R2-RESEARCH-DRAG"),
        station: "dereth-ui-screens::dat::panels::create_spell_tab::a_component_dragged_from_the_grid_onto_the_formula_shows_the_drag_hint_and_is_laid",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.era.a-double-click-on-a-player-does-nothing-without-trade",
        says: "On a world without secure trade, double-clicking another player asks for nothing, and Classic's hint does not offer it.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-DOUBLE-CLICK-TRADE"),
        station: "dereth-client-model::cpu::inventory::era_rules::a_double_click_on_a_player_asks_for_no_trade_without_trade",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.a-drop-on-a-player-gives-without-trade",
        says: "On a world without secure trade, an item dropped on another player is given to them, whatever the character saved for Drag Item to Player Opens Trade; the saved value is kept for a world with trade.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-DROP-GIVES"),
        station: "dereth-client-model::cpu::inventory::era_rules::a_drop_on_a_player_gives_without_trade_whatever_the_saved_option_says",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.a-fellowship-always-shares-without-the-founders-choice",
        says: "On a world without the founder's choice, a new fellowship asks to share experience whatever the character saved, and no interface shows the box for it.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-FELLOWSHIP-SHARE"),
        station: "dereth-client-model::cpu::inventory::era_rules::a_world_without_fellowship_options_asks_to_share_whatever_was_saved",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.a-launch-creation-bonus-is-experience",
        says: "On a Launch world a skill trained at creation shows 5 ranks and a specialized one 10, both from free experience: the next rank costs that rank's price on the curve, not the first rank's.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-CREATION-BONUS"),
        station: "dereth-client-model::lib::advancement::tests::the_creation_bonus_as_experience_prices_the_next_rank_from_where_it_stands",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.a-picture-a-world-took-away-is-still-drawn-by-the-interface",
        says: "Over a world whose overlay deletes pictures from the installed files, as one of an \
               earlier month does, the interface draws a deleted picture its screens name from \
               the installed file. A picture the overlay replaces or adds is the overlay's. The \
               id tables by which the screens find their layouts and words keep the world's \
               entries and get the installed file's for the keys they lack, and a deleted \
               property of an option comes back too, so the chat options keep their labels in \
               a month from before them. Nothing else comes back, and the world's own store \
               still has none of them. Without an overlay the interface reads the world's \
               files as before.",
        since: THIS_CLIENT,
        divergence: "CD-interface-pictures-beneath-a-world",
        evidence: Evidence::Private("AC-EVID-LATER-SPELLS"),
        station: "dereth-dat::cpu::container::overlay_layers::the_interface_reads_the_worlds_pictures_and_the_installed_ones_the_world_deleted",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.a-spell-learned-on-the-create-spell-page-brings-up-the-spells-tab",
        says: "A spell learned while the retail interface's magic window is open on its Create \
               Spell page brings up the Spells tab, where the spellbook selects the new spell, as \
               the research-era client showed its spellbook page on every spell learned. On \
               another tab a spell learned moves no tab.",
        since: THIS_CLIENT,
        divergence: "CD-016",
        evidence: Evidence::Private("AC-EVID-OCT05-RESEARCH-LEARNED"),
        station: "dereth-ui-screens::dat::panels::create_spell_tab::a_spell_learned_while_the_create_spell_page_is_open_brings_up_the_spells_tab",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.era.a-surface-follows-its-own-system",
        says: "Each window, page, tab or slot that belongs to a system of the world follows that system's own flag and no other, and a world whose era is not known has them all.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-SURFACES"),
        station: "dereth-client-contract::lib::era::tests::each_surface_follows_its_own_system_and_an_unknown_world_has_everything",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.a-weapon-stays-out-of-the-shield-slot-without-dual-wield",
        says: "On a world without dual wield, a weapon dropped on the shield's slot is refused with nothing sent and nothing said, and the slot does not light for it; shields still go there.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-DUAL-WIELD"),
        station: "dereth-client-model::cpu::inventory::era_rules::only_a_world_with_dual_wield_takes_a_weapon_in_the_shields_slot",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.a-world-without-spell-tabs-draws-one-bar",
        says: "On a world without the spellcasting panel's tabs, Classic's favorites bar is one bar: no tab, no strip over it and no empty row where they would be.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-CLASSIC-ONE-BAR"),
        station: "dereth-classic-ui::lib::panels::game::shortcuts::tab_tests::a_world_without_spell_tabs_draws_one_bar_and_no_tab_art",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.aetheria-slots-follow-character-unlocks",
        says: "On a world with aetheria, its three equipment slots are visible only for the corresponding low three player unlock bits; missing or higher-only bits hide them.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-AETHERIA-SLOT-UNLOCKS"),
        station: "dereth-client-contract::lib::era::tests::aetheria_slots_use_only_the_three_unlock_bits",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.allegiance-chat-follows-the-world",
        says: "On a world without the allegiance chat room, @a, @guild and @gu, all of @allegiance chat, its option row and key, and the talk focus are gone. Kicking and gagging in the room also need the officers, and @speaker follows the allegiance's messages. The tells and broadcasts stay.",
        since: THIS_CLIENT,
        divergence: "CD-era-action-availability",
        evidence: Evidence::Private("AC-EVID-ERA-UI-ALLEGIANCE-CHAT"),
        station: "dereth-client-model::lib::cmd::world_commands::tests::the_allegiance_chat_commands_and_their_help_follow_the_world",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.bought-augmentations-show-with-augmentations",
        says: "A world with augmentations to buy keeps the bought lines on the character sheet though it has neither luminance nor the innate augmentations; the luminance heading and ratings stay with luminance.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-AUGMENTATIONS"),
        station: "dereth-presentation::lib::character::tests::a_world_with_only_bought_augmentations_keeps_their_lines",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.classic-creation-shows-only-the-offered-heritages",
        says: "The Classic interface's heritage page lists only the heritages the world offers,                in the world's order, and a character begun there is one of them; a world that                names none lists every heritage its files define.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-HERITAGES-CLASSIC"),
        station: "dereth-classic-ui::lib::panels::pregame::tests::creation_shows_only_the_heritages_the_world_offers",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.commands-follow-the-world-profile",
        says: "Commands for what the world announces it lacks (the Marketplace and PK arena recalls, PK Lite, @die, housing, @corpse, corpse permits, @log, the later allegiance commands) answer locally and send nothing, and help leaves them out. Where @lifestone is no recall it asks whether to kill the character, sends only on a Yes, and help says so. Navigation offers only the recalls the world has.",
        since: THIS_CLIENT,
        divergence: "CD-era-action-availability",
        evidence: Evidence::Private("AC-EVID-ERA-ACTION-AVAILABILITY"),
        station: "dereth-client-runtime::lib::interaction::tests::launch_commands_are_refused_locally_and_later_eras_keep_their_actions",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.creation-offers-the-worlds-heritages",
        says: "Character creation offers the heritages the world's server lists, whatever its                era; a server that lists none leaves them to the world's systems: Aluvian,                Gharu'ndim and Sho at Launch and in February 2005, New Dereth's five peoples on                New Dereth, every heritage the files define at the end of retail or on a world                whose era is not known.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-HERITAGES"),
        station: "dereth-client-contract::lib::era::tests::creation_offers_the_servers_heritages_else_its_eras",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.endurance-information-follows-the-world-profile",
        says: "A world announced without the Endurance benefits shows no Endurance bonuses on the character sheet, and its Endurance command answers that it is unavailable. The announcement decides, not the era's name, and a change refreshes the sheet without a character change.",
        since: THIS_CLIENT,
        divergence: "CD-era-endurance-information",
        evidence: Evidence::Private("AC-EVID-ERA-ENDURANCE-INFORMATION"),
        station: "dereth-client-runtime::lib::interaction::tests::endurance_help_never_advertises_later_benefits_on_launch",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.every-interface-refuses-what-the-world-lacks",
        says: "Without a system, each interface refuses its windows in one place, so no key, button, gamepad menu or notice from the server opens them, and closes one left open; the page saying the world has none is gone, and each interface gives the same answer for every system.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-REFUSAL"),
        station: "dereth-client-shell::era_surfaces::every_interface_gives_a_surface_the_same_answer_for_every_world",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.fellowship-options-follow-the-world",
        says: "Share Loot, Auto-Accept and the Open button follow their own systems in every interface: boxes, rows and keys go, a plugin's Open sends nothing, and a saved value stands untouched for a world that has the system.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-FELLOWSHIP-OPTIONS"),
        station: "dereth-client-model::cpu::inventory::era_rules::a_hidden_auto_accept_survives_ignoring_invitations",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.house-commands-follow-their-months",
        says: "The house commands follow the months they came in, as on the server: a world with houses refuses the mansion recall and the list of houses for sale until it has them and leaves them out of help, while @house recall and the rest of @house stay with the houses.",
        since: THIS_CLIENT,
        divergence: "CD-era-action-availability",
        evidence: Evidence::Private("AC-EVID-ERA-UI-HOUSE-RECALLS"),
        station: "dereth-client-model::lib::cmd::world_commands::tests::the_house_commands_follow_the_months_they_came_in",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.key-rows-and-option-keys-follow-the-world",
        says: "A key for a system the world lacks is left off every interface's key page, and a key bound to an option the world leaves out changes nothing; the binding and the saved value are kept for a world with the system. With one bar of favorites the tab keys have nowhere to go.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-KEYS"),
        station: "dereth-input::lib::presentation::era_tests::a_key_row_follows_the_system_of_its_action",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.option-rows-follow-the-worlds-systems",
        says: "A Character Options row for a system the world lacks is left out: salvaging several materials, the chess rank, corpse permissions, sharing fellowship experience and both trade rows. The value it holds is kept for a world with the system.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-OPTION-ROWS"),
        station: "dereth-client-contract::lib::options::sheet::tests::an_option_row_follows_the_system_it_belongs_to",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.retail-creation-shows-only-the-offered-heritages",
        says: "The retail interface's heritage page has a button for each heritage the world                offers and none for the others, and Random rolls only among them; a world that                offers every heritage its files define shows all thirteen.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-HERITAGES-RETAIL"),
        station: "dereth-ui-screens::dat::login::chargen_heritage_buttons::the_heritage_page_shows_only_the_heritages_the_world_offers",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.era.shared-facts-follow-the-world-profile",
        says: "Both interfaces and owned snapshots share default world systems, independent magic capabilities and favorite-tab counts, valid quest-page fallback, augmentation gating and complete fellowship caption variants. Interface artwork and transient table loading do not change those facts; hidden favorite banks retain their contents.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-SHARED-WORLD-PRESENTATION-FACTS"),
        station: "dereth-client-contract::lib::era::tests::profile_facts_ignore_container_format_and_skill_loading",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.the-panel-buttons-close-up-over-a-system-the-world-lacks",
        says: "When the world has no system for one of the toolbar's panel buttons (no journal on \
               an Infiltration world), the button is hidden and the row's other buttons spread \
               evenly from its first place to the end of its last, over the bar's black and gold \
               strip stretched behind the whole row, so no hole is left; on an end-of-retail world \
               every button is back in its own place and the strip its own size.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-UI-UNIFY-BUTTON-ROW"),
        station: "dereth-ui-screens::dat::panels::era_panels::on_an_infiltration_world_the_panel_buttons_close_up_over_the_missing_journal_button",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.era.the-retail-interface-draws-its-own-art-over-an-older-world",
        says: "Over the February 2005 world the modern interface's screens are read from the \
               end-of-retail files: where both sets of files hold a picture under the same id, \
               the interface draws the end-of-retail one (its panel frames, buttons, bars and \
               colours), and the world's own store still answers with the older one, which is \
               where the pictures the world names (item, spell, skill and component icons) are \
               drawn from.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-UI-UNIFY-CHROME"),
        station: "dereth-dat::dat::container::interface_files::the_interface_files_beside_an_older_world_answer_with_the_later_pictures",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.era.the-retail-magic-window-has-a-create-spell-tab-with-spell-research",
        says: "On a world with spell research the modern interface's magic window has a third \
               tab, Create Spell, sharing the tab strip with Spells and Components; on one \
               without it there is no such tab (a window left open on it moves to the Spells \
               tab). Its page lays carried components into a formula of up to eight, by a double \
               click on one or by dragging one from the pack onto the formula; a double click \
               on a laid component takes it out, Test sends the components in the order laid, \
               and Clear empties the formula.",
        since: THIS_CLIENT,
        divergence: "CD-016",
        evidence: Evidence::Private("AC-EVID-ERA-UI-RETAIL-RESEARCH"),
        station: "dereth-ui-screens::dat::panels::create_spell_tab::the_create_spell_tab_is_absent_without_spell_research_and_shares_the_strip_with_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.era.the-screens-leave-out-what-the-worlds-era-lacks",
        says: "On a world whose era has no contract tracker the quest page shows no Contracts \
               tab, and on one with no titles the character page no Titles tab (a page left open \
               on such a tab moves to its next tab, and the page's other tabs share its strip, \
               growing over the gap); an era with no cloaks or trinkets has no \
               cloak or trinket slot on the paper doll, and one with no luminance no luminance \
               section on the character sheet; one with neither journal nor contracts has no quest button, and its \
               quest page never opens; a world the server announces without trade, tinkering, \
               housing or chess never opens the secure-trade, salvage, house purchase or chess \
               window and has no House tab on the map page; on an end-of-retail world all are \
               there.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-2005-PANELS"),
        station: "dereth-ui-screens::dat::panels::era_panels::an_infiltration_world_has_no_contracts_tab_and_the_quest_page_leaves_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.era.the-worlds-systems-are-read-from-the-shared-bitfield",
        says: "Given --era-features as the shared bitfield (a table version and its bits in \
               hex), the client takes every system its own table and that version's both name, \
               on or off as the bit says; a newer table's further bits are skipped, and a \
               malformed bitfield or a version 0 is refused.",
        since: THIS_CLIENT,
        divergence: "CD-034",
        evidence: Evidence::Private("AC-EVID-ERA-FEATURE-BITS"),
        station: "dereth-client-runtime::lib::config::tests::the_era_features_switch_takes_the_bitfield",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.trade-note-prices-follow-the-world",
        says: "Where trade notes know their issuer, the vendor window and the client's purchase refusal price a note at 1.1 times its value, and at 0.8 when selling it, the least any vendor pays; elsewhere a note is 1.15 and its face value, whatever the vendor's rates.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-NOTE-PRICES"),
        station: "dereth-rules::lib::vendor::tests::trade_notes_price_by_the_worlds_rule",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.era.unspent-skill-credits-warn-where-they-are-lost",
        says: "Where skill credits left at character creation are lost, all three creation screens warn before the character is made, in the words of the world's own client; a world that keeps them does not ask.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-UI-CREDITS"),
        station: "dereth-client-contract::lib::era::tests::only_a_world_without_the_carry_over_warns_of_lost_skill_credits",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.frame.a-frame-with-no-physics-tick-draws-what-the-last-drew",
        says: "A frame on which physics did not tick draws exactly what the frame before it drew: \
               the running player's body and the camera hold still between ticks at every frame \
               rate tried.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-F38-FRAME"),
        station: "dereth-client::gpu::presentation::frame_independence::a_frame_that_did_not_tick_draws_exactly_what_the_frame_before_it_drew",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.growth.leave-return-churn-returns-every-container-to-baseline",
        says: "Walking away from a landblock and back fifteen times, with its objects leaving and \
               returning, leaves every one of the client's object and scene tables at the size it \
               started at.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P54A-GROWTH"),
        station: "dereth-client::gpu::presentation::long_session_growth::nine_landblock_round_trips_return_every_container_to_baseline",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.headless.a-one-frame-capture-is-byte-identical-across-runs",
        says: "Running the client without a window and saving the one frame it draws gives exactly \
               the same image, byte for byte, on each of three runs.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-HEADLESS-CAPTURE-HEADLESS"),
        station: "dereth-client::gpu::presentation::headless_capture_determinism::the_headless_capture_is_byte_identical_across_three_runs",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.headless.a-recorded-session-drives-the-real-app-to-character-select-and-into-the-world",
        says: "The client with no window can be driven by a script from a recorded session: naming \
               a character from the recording takes it into the world as that character, a \
               scripted walk reaches the movement controls, and a snapshot shows the player the \
               shard described.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-MAIN-HEADLESS"),
        station: "dereth-headless::dat::presentation::headless_replay_run::a_named_character_reaches_the_world_and_a_walk_reaches_the_movement_route",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.headless.the-world-before-throne-of-destiny-draws-under-todays-screens",
        says: "Given the older world's data files (those of February 2005) beside the \
               end-of-retail ones, the client draws the world as it was then (its landscape, \
               buildings and scenery) under the end-of-retail screens.",
        since: THIS_CLIENT,
        divergence: "CD-010",
        evidence: Evidence::Private("AC-EVID-ERA-2005-CAPTURE"),
        station: "dereth-client::gpu::presentation::pre_tod_capture::the_february_2005_holtburg_draws_under_todays_screens",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.interface.a-switch-back-to-the-retail-interface-shows-the-screen-the-game-is-at",
        says: "Switched back to from the classic interface, the modern interface comes up on the \
               screen the game is at: the gameplay screen in the world, the character screen at \
               character selection, the disconnected screen after a disconnect. It does not \
               replay the opening screens, and a character list that arrived while the classic \
               interface was shown does not send a player in the world back to character \
               selection.",
        since: THIS_CLIENT,
        divergence: "CD-015",
        evidence: Evidence::Private("AC-EVID-R2-SWITCH-BACK"),
        station: "dereth-client::gpu::presentation::shell::a_retail_interface_shown_again_comes_up_on_the_screen_the_game_is_at",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.interface.a-switch-follows-the-choice-and-a-refused-one-goes-back",
        says: "The interface follows the Interface option on the next frame; a choice of the \
               classic interface that cannot be shown goes back to the retail one, and the chat \
               lines of the last while are kept for the interface switched to.",
        since: THIS_CLIENT,
        divergence: "CD-015",
        evidence: Evidence::Private("AC-EVID-ERA-UI-SWITCH"),
        station: "dereth-client-shell::lib::classic_face::tests::a_refused_classic_choice_goes_back_to_the_modern_interface",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.interface.a-switch-mid-press-leaves-no-press-behind",
        says: "An interface switched away from while a mouse button is held keeps nothing of that \
               press: the press ends there as one dragged off its element does, with no click, and \
               when the player comes back one click opens a panel and the next closes it, however \
               many times the interfaces were switched.",
        since: THIS_CLIENT,
        divergence: "CD-015",
        evidence: Evidence::Private("AC-EVID-SWITCH-MID-PRESS"),
        station: "dereth-client-shell::lib::front_end::interface_switch_tests::one_click_opens_a_panel_after_switching_away_mid_press_three_times",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.intro-movie.every-frame-decodes-at-the-movies-rate-and-it-never-loops",
        says: "Every frame of the opening movie decodes to a full opaque 640 by 480 picture, and \
               after the last frame the movie is over and stays over rather than starting again.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-VIDEO-DECODE-INTRO-MOVIE"),
        station: "dereth-audio::dat::presentation::intro_movie::every_frame_decodes_and_the_movie_never_loops",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.long-session.a-static-emitters-event-queue-stays-bounded",
        says: "Over a long session the scripted objects baked into Holtburg never build up a \
               backlog of unhandled events: every sound their scripts raise is taken in the same \
               step, and the scripts keep firing.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1163-LONG-SESSION"),
        station: "dereth-client::gpu::presentation::static_event_queue_growth::a_landblock_statics_event_queue_stays_bounded_over_a_long_session",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.long-session.object-mesh-slots-stay-bounded",
        says: "A full replay of a long solo play session runs to its last message without ever \
               running out of graphics slots, and the slots held by object meshes stay within a \
               fixed bound at the peak and at the end.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-O511-LONG-SESSION"),
        station: "dereth-client::gpu::presentation::long_session_mesh_eviction::a_full_long_solo_play_replay_completes_and_its_peak_occupancy_is_bounded",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.other-worlds.a-click-goes-through-them-to-what-is-behind",
        says: "A click on the world goes through a player of another world to what the player \
               sees behind, so one standing in a creature never takes the click meant for the \
               creature. It goes through to nothing behind a wall, the ground or a shut door. A \
               click that meets nothing else in sight selects the player of another world, and \
               one on their body is theirs when it merely passes close to something else. A \
               creature or anything else in front of one takes the click as it always did. The \
               selection keys are not changed.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-CLICK-THROUGH"),
        station: "dereth-client-runtime::lib::pick_geometry::tests::a_click_goes_through_a_player_of_another_world_to_the_object_behind_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.other-worlds.a-name-keeps-its-address-with-the-world-set-apart",
        says: "A player of another world's name keeps its whole address, Name@world, wherever \
               this client draws the name itself: over the body and in the target bar under \
               Horizon, and on the toolbar's selection under the modern interface. The world \
               half is drawn dimmer, just after the name, and the two stand together where the \
               name would; anyone else's name is drawn as it always was.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-NAME"),
        station: "dereth-horizon::cpu::hud::nameplates::a_player_of_another_world_s_name_draws_its_world_dimmer_after_the_name",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.other-worlds.a-thing-dropped-on-one-goes-to-no-player-behind",
        says: "An item dragged from the pack onto a player of another world is never given or \
               sold to what stands behind them, a player, a creature or a vendor: it is dropped on \
               the player of another world, and the world refuses it. It goes through to anything \
               else in sight behind, as a click does.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-DROP"),
        station: "dereth-client-runtime::lib::pick::tests::a_thing_dropped_on_a_player_of_another_world_goes_to_nothing_behind_that_would_take_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.other-worlds.choosing-hidden-says-in-the-chat-that-they-still-see-and-hear-the-player",
        says: "Changing Players of Other Worlds to Hidden puts one line in the chat, the same in \
               every interface: players of other worlds are hidden on this screen, can still see \
               and hear the player, and @dn phase off stops that. Starting with the choice \
               Hidden says nothing, nor does making the same choice again.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-HIDDEN-LINE"),
        station: "dereth-client-runtime::lib::app::tests::other_worlds::a_change_to_hidden_is_told_in_the_chat_once_and_never_at_start",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.other-worlds.examining-one-shows-a-page-of-its-own",
        says: "Examining a player of another world, or something one holds, opens a page of \
               this client's own in each of its interfaces (modern, classic and Horizon), \
               whatever the world's appraisal would have opened: titled with the character's \
               name, the line that the player is on another world under it, the player's \
               figure where that interface's examine window shows one (its holder's, for what \
               one holds; the classic window shows the face its world shares, or the player's \
               icon when it shares none), and rows of a label and a value: its world, then \
               its level, race, gender and title, each only when its world shares it. It has \
               no attribute cells, no footnote and no value or burden. Anything else examined \
               keeps each interface's pages, laid out for whatever size the player gave the \
               window.",
        since: THIS_CLIENT,
        divergence: "CD-other-world-examine-page",
        evidence: Evidence::Private("AC-EVID-EXAMINE-PAGE-TITLE"),
        station: "dereth-ui-screens::lib::panels::examination::tests::a_player_of_another_world_is_examined_on_a_page_of_its_own",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.other-worlds.faded-draws-them-see-through-never-more-solid-than-the-world-made-them",
        says: "While Players of Other Worlds is Faded, every player of another world is drawn \
               half see-through on every part, or as see-through as its world made it if that \
               is more, and no fade it plays draws it more solid than that. Nothing else in the \
               world changes, and choosing Solid gives back what its world made it, solid where \
               it made it nothing, as does the world describing it anew as something else.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-FADED"),
        station: "dereth-client-runtime::lib::world_objects::tests::faded_draws_a_player_of_another_world_half_see_through_and_solid_gives_back_the_world_s",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.other-worlds.hidden-leaves-them-out-of-the-picture-the-radar-and-selection",
        says: "While Players of Other Worlds is Hidden, a player of another world is not drawn, \
               shows no particles and makes no sound, is off the radar, has no name over it, \
               cannot be clicked or reached by the selection keys, and is let go of if it was \
               selected; what it says still reaches the chat, heard as far as it would be \
               anyway. To a plugin it is gone: no search finds it, no mark or tag is drawn over \
               it and nothing it does is told. Choosing Solid shows it again where it stands, to \
               the player and to plugins.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-HIDDEN"),
        station: "dereth-client-runtime::lib::world_objects::tests::hidden_keeps_a_player_of_another_world_out_of_the_picture_the_radar_and_selection",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.other-worlds.one-is-told-by-its-id-its-player-flag-and-its-address-together",
        says: "An object is a player of another world when the world describes it as a player, \
               under one of the network's stand-in ids, with an address, Name@world, for a name: \
               all three, whichever description is the newest. A server may number its own \
               monsters, corpses and missiles in the same ids, and those are drawn, heard, \
               clicked, examined and shown on the radar as any others are, whatever Players of \
               Other Worlds says.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-TOLD"),
        station: "dereth-client-model::lib::other_worlds::tests::a_monster_under_a_stand_in_id_is_not_a_player_of_another_world_and_is_never_hidden",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.other-worlds.the-option-is-on-every-interface-s-page-solid-at-first",
        says: "Every interface's Client Options page has a Players of Other Worlds drop-down \
               under Display, Solid, Faded or Hidden, Solid at first and after Defaults. A \
               change applies at once and the profile keeps it.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-OPTION"),
        station: "dereth-client-contract::lib::options::other_worlds::tests::every_interface_s_page_has_the_option_under_display_solid_at_first",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.other-worlds.the-pad-chooses-one-only-where-nothing-else-is",
        says: "Under Horizon, a gamepad's use button with nothing selected passes over a player \
               of another world for anything else in front of the player, however far off, and \
               chooses one only where nothing else is. An item readied to be used on something \
               goes the same way.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-PAD"),
        station: "dereth-horizon::cpu::hud::pad_mode::a_player_of_another_world_is_chosen_only_where_nothing_else_is_in_front",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.other-worlds.what-they-hold-is-drawn-and-chosen-as-they-are",
        says: "What a player of another world holds, a wand, a weapon or a shield, is drawn in \
               its hand as anything held is drawn, and Players of Other Worlds treats it as it \
               treats its holder: faded with it and hidden with it. A click on it is one on its \
               holder. What holds an object decides this, not the object's id, and what a person \
               or creature of this world holds is drawn and clicked as it always was.",
        since: THIS_CLIENT,
        divergence: "CD-players-of-other-worlds",
        evidence: Evidence::Private("AC-EVID-OTHER-WORLDS-HELD"),
        station: "dereth-client-runtime::lib::world_objects::tests::what_a_player_of_another_world_holds_is_drawn_faded_and_hidden_with_its_holder",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.performance.a-key-or-the-option-shows-the-panel-over-any-interface",
        says: "The Performance Panel option, or a key the player binds to the panel (none is \
               bound at first), shows a panel over the game on any screen and in either \
               interface, with the frame rate, the mean and longest frame time and the time each \
               part of the frame takes; the key pressed again hides it.",
        since: THIS_CLIENT,
        divergence: "CD-018",
        evidence: Evidence::Private("AC-EVID-UI-UNIFY-PERF-PANEL"),
        station: "dereth-client::dat::ui::performance_panel_key::the_performance_panel_has_no_key_until_one_is_bound_and_then_fires_on_every_screen",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.preferences.the-selected-profile-is-loaded-and-saved-to",
        says: "A preferences profile named on the command line supplies the startup settings and \
               is where settings are saved; its resolution takes effect on entering the world, \
               while the screens before that stay at 800 by 600.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-PREFERENCES-SELECTED"),
        station: "dereth-client::gpu::presentation::selected_preferences_profile::the_selected_profile_reaches_the_gameplay_presentation",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.resolution.a-choice-in-the-dropdown-resizes-at-once-and-a-yes-keeps-it",
        says: "Choosing a resolution in the options drop-down resizes the display at once; a \
               confirmation box follows a moment later, and answering yes keeps the new size.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P182-RESOLUTION"),
        station: "dereth-client::gpu::presentation::resolution_dropdown::wired::physical_resolution_change_applies_before_the_delayed_confirmation_and_yes_keeps_it",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.resolution.every-screen-but-gameplay-is-forced-to-eight-hundred-by-six-hundred",
        says: "Every screen before entering the world is shown at 800 by 600: entering the world \
               switches to the player's chosen resolution, and logging out to character selection \
               goes back to 800 by 600 while the chosen size stays saved.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P183-RESOLUTION"),
        station: "dereth-client::gpu::presentation::screens_at_resolution::wired::logging_out_at_an_enlarged_resolution_returns_to_800x600",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.resolution.shared-transaction",
        says: "A screen-size test keeps its host request and acceptance deadline across interface changes. Only the current prompt may answer it; a queued resize is not success, and a refused or expired test restores only the screen size.",
        since: THIS_CLIENT,
        divergence: "CD-015",
        evidence: Evidence::Private("AC-EVID-RESOLUTION-TRANSACTION"),
        station: "dereth-client-runtime::lib::resolution::tests::host_results_and_prompt_answers_have_independent_lifetimes",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.screenshot.a-window-picture-is-the-frame-just-presented",
        says: "A picture taken of a window, by the screenshot key or a run's scripted capture, is \
               the frame the window has just shown, on every graphics device that can read a \
               window back.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-WINDOW-CAPTURE-PRESENTED"),
        station: "dereth-client::gpu::presentation::window_capture::a_window_picture_is_the_frame_just_presented_on_every_device_that_reads_one_back",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.screenshot.the-shipped-key-writes-the-next-free-file-beside-preferences",
        says: "The screenshot key saves a picture named ScreenShot with the first free five-digit \
               number into the folder that holds the preferences file, and posts one message \
               saying so.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1144-SCREENSHOT"),
        station: "dereth-client::gpu::presentation::screenshot_file::the_screenshot_lands_beside_the_preferences_file_as_screenshot00000",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.settings.a-headless-run-leaves-the-players-settings-alone-unless-given-a-file",
        says: "A run with no window reads nothing from the player's settings folder and writes \
               nothing to it: the preferences and the key map are byte for byte what they were \
               afterwards. Naming a preferences file on the command line, with either spelling of \
               the switch, asks for that file, which the run then reads and writes on exit, and \
               so does naming the settings folder in DERETH_SETTINGS_DIR.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-HEADLESS-SETTINGS"),
        station: "dereth-client::gpu::presentation::headless_settings::a_headless_run_leaves_the_players_preferences_and_key_map_untouched",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.settings.an-interface-shown-again-shows-the-store-as-it-is",
        says: "Switching interfaces, the interface that comes back shows every option as the \
               other one left it, its own interface choice among them, and greys the manual \
               degrade bias by whether adaptive degrade is on now.",
        since: THIS_CLIENT,
        divergence: "CD-015",
        evidence: Evidence::Private("AC-EVID-UI-OPTIONS-R3-SWITCH"),
        station: "dereth-ui-screens::dat::panels::options_preference_store::a_page_read_again_shows_the_stored_values_and_greys_by_them",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.settings.both-interfaces-edit-one-store",
        says: "The classic interface's Client page opens on the same preferences the retail \
               interface's Client Options page edits, and what it applies the retail page \
               shows: the volumes, the sound switches, brightness, the camera's stiffness, \
               graphics performance, automatic degrading, the texture sizes, the detail \
               textures, the window's size and full screen. A settings file the classic \
               interface kept in its own folder is carried into the shared preferences once, \
               each setting the player had moved, and removed.",
        since: THIS_CLIENT,
        divergence: "CD-015",
        evidence: Evidence::Private("AC-EVID-UI-UNIFY-ONE-STORE"),
        station: "dereth-classic-ui::lib::settings_host::tests::the_page_opens_on_the_shared_store_and_commits_to_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.settings.the-client-keeps-its-files-in-a-folder-of-its-own",
        says: "The client keeps its preferences, key maps and other files in a folder named for \
               this client rather than for the original game: Dereth's client folder in the \
               roaming application data on Windows, and in each other platform's own place for \
               settings.",
        since: THIS_CLIENT,
        divergence: "CD-007",
        evidence: Evidence::Private("AC-EVID-CONFIG-SETTINGS-DIR"),
        station: "dereth-desktop::lib::folders::tests::the_settings_directory_follows_the_platform_convention",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.settings.the-default-key-map-is-named-for-this-client",
        says: "A player who has not named a key map file gets one called dereth.keymap in the \
               settings folder, whatever the program file is called; a key map the player named \
               is used by that name.",
        since: THIS_CLIENT,
        divergence: "CD-007",
        evidence: Evidence::Private("AC-EVID-KEYMAP-DEFAULT-NAME"),
        station: "dereth-client-shell::lib::input::tests::the_keymap_file_hangs_off_the_preferences_files_directory",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.shell.the-opening-mode-transitions-run-in-order",
        says: "Starting the client runs its opening screens in a fixed order, one switch per \
               frame: data patching, the intro, character selection and then the world, each \
               screen building without failure.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-SHELL-SHELL"),
        station: "dereth-client::gpu::presentation::shell::the_documented_opening_mode_transitions_run_in_the_documented_order",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.shutdown.the-teardown-runs-the-documented-order",
        says: "Shutting the client down tears things down in a fixed order: the network before the \
               interface, the interface before the game data, and the game data before the final \
               wait for the graphics device.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-SHUTDOWN-SHUTDOWN"),
        station: "dereth-client::gpu::presentation::shutdown::the_teardown_runs_the_documented_order",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.smooth-animation.bodies-drawn-between-keyframes-move-and-collide-as-at-them",
        says: "Drawn between their animations' keyframes, a running body and a fighting creature \
               move every frame by much less than a keyframe's step, while where they stand, the \
               animation they play and the frame it is at, the swings that reach physics and the \
               part frames they collide with are what they are when drawn at the keyframes.",
        since: THIS_CLIENT,
        divergence: "CD-039",
        evidence: Evidence::Private("AC-EVID-ANIM-SMOOTH-DRAWING-ONLY"),
        station: "dereth-client-runtime::lib::world_step::tests::drawn_between_keyframes_or_at_them_the_bodies_move_animate_fight_and_collide_alike",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.smooth-animation.only-under-horizon-with-its-box-ticked",
        says: "Bodies are drawn between keyframes only while the Horizon interface is shown with \
               its Smooth Animation box ticked; the modern and classic interfaces draw them at the \
               keyframes, as before.",
        since: THIS_CLIENT,
        divergence: "CD-039",
        evidence: Evidence::Private("AC-EVID-ANIM-SMOOTH-HORIZON-ONLY"),
        station: "dereth-client-shell::lib::front_end::horizon_switch_tests::bodies_are_drawn_between_keyframes_only_while_horizon_is_shown_with_its_box_ticked",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.smooth-movement.a-body-is-never-drawn-ahead-of-physics",
        says: "A body drawn between its physics ticks is drawn behind, on the way physics carried \
               it: never further along that way than physics has it, and never more than a few \
               ticks' travel behind.",
        since: THIS_CLIENT,
        divergence: "CD-041",
        evidence: Evidence::Private("AC-EVID-MOVE-SMOOTH-NEVER-AHEAD"),
        station: "dereth-client-runtime::lib::world_step::tests::drawn_between_ticks_a_running_body_is_never_drawn_ahead_of_where_physics_has_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.smooth-movement.a-short-server-correction-is-drawn-gliding",
        says: "A remote player the server corrects a short way, which physics walks him over a few \
               ticks, is drawn gliding there, moving every frame by no more than his running \
               step, where drawn as physics has him he steps most of the way in one tick.",
        since: THIS_CLIENT,
        divergence: "CD-041",
        evidence: Evidence::Private("AC-EVID-MOVE-SMOOTH-CORRECTION-GLIDES"),
        station: "dereth-client-runtime::lib::world_step::tests::drawn_between_ticks_a_player_the_server_corrects_a_short_way_is_drawn_gliding_there",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.smooth-movement.a-teleported-body-is-drawn-where-it-lands-at-once",
        says: "A remote player the server teleports, even a shorter way than a step, is drawn \
               where he lands on the frame he lands and is never drawn sliding back toward where \
               he was; he is drawn between his ticks again once two have passed.",
        since: THIS_CLIENT,
        divergence: "CD-041",
        evidence: Evidence::Private("AC-EVID-MOVE-SMOOTH-TELEPORT-JUMPS"),
        station: "dereth-client-runtime::lib::world_step::tests::drawn_between_ticks_a_player_the_server_teleports_is_drawn_where_he_lands_at_once",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.smooth-movement.moving-bodies-drawn-between-ticks-move-every-frame",
        says: "Drawn between their physics ticks, a remote player running and a creature running \
               after him move every frame, at 60 and at 240 frames a second, by much less than \
               the step they take on a tick, where drawn as physics has them they stand still \
               between ticks and then jump.",
        since: THIS_CLIENT,
        divergence: "CD-041",
        evidence: Evidence::Private("AC-EVID-MOVE-SMOOTH-EVERY-FRAME"),
        station: "dereth-client-runtime::lib::world_step::tests::drawn_between_ticks_a_running_player_and_a_chasing_creature_move_a_little_every_frame",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.smooth-movement.off-every-body-is-drawn-exactly-where-physics-has-it",
        says: "With Smooth Movement off, every moving object is drawn exactly where physics has \
               it, bit for bit, and its parts exactly where its animation's keyframe puts them \
               there, as the game draws them.",
        since: THIS_CLIENT,
        divergence: "CD-041",
        evidence: Evidence::Private("AC-EVID-MOVE-SMOOTH-OFF-EXACT"),
        station: "dereth-client-runtime::lib::world_step::tests::with_smooth_movement_off_every_mover_is_drawn_exactly_where_physics_has_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.smooth-movement.only-the-drawing-changes",
        says: "Drawn between their ticks or where physics has them, a running player, a creature, \
               a flying arrow and the body move, are teleported and collide alike, frame for \
               frame: where physics has each and the part frames each collides with are the same, \
               and only where each is drawn differs.",
        since: THIS_CLIENT,
        divergence: "CD-041",
        evidence: Evidence::Private("AC-EVID-MOVE-SMOOTH-DRAWING-ONLY"),
        station: "dereth-client-runtime::lib::world_step::tests::drawn_between_ticks_or_where_physics_has_them_the_movers_move_and_collide_alike",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.smooth-movement.only-under-horizon-with-its-box-ticked",
        says: "Moving bodies are drawn between their physics ticks only while the Horizon \
               interface is shown with its Smooth Movement box ticked; the modern and classic \
               interfaces draw them where physics has them, as before.",
        since: THIS_CLIENT,
        divergence: "CD-041",
        evidence: Evidence::Private("AC-EVID-MOVE-SMOOTH-HORIZON-ONLY"),
        station: "dereth-client-shell::lib::front_end::horizon_switch_tests::bodies_are_drawn_between_ticks_only_while_horizon_is_shown_with_its_box_ticked",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.smooth-movement.own-body-and-the-games-camera-drawn-between-ticks",
        says: "Drawn between its physics ticks, the player's own body turning under the game's \
               camera turns a little every frame, at 60 and at 144 frames a second, and the eye \
               drawn follows it, turning by at most a little over half what it turns in a frame \
               drawn at the ticks; with Smooth Movement off the eye drawn is the camera's own, \
               exactly.",
        since: THIS_CLIENT,
        divergence: "CD-041",
        evidence: Evidence::Private("AC-EVID-MOVE-SMOOTH-OWN-BODY"),
        station: "dereth-client-runtime::lib::world_step::tests::drawn_between_ticks_the_players_own_body_and_the_games_camera_turn_a_little_every_frame",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.startup.a-second-client-starts-while-the-first-is-running",
        says: "A second client starts, and runs its interface, while another is still running on \
               the same machine; neither refuses the other.",
        since: THIS_CLIENT,
        divergence: "CD-008",
        evidence: Evidence::Private("AC-EVID-MULTI-CLIENT"),
        station: "dereth-client-shell::lib::app::tests::a_second_client_starts_while_the_first_is_running",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.sync-to-refresh.reaches-the-swap-chain-present-interval",
        says: "With sync-to-refresh on, each finished frame waits for one display refresh before \
               it is shown; with it off, frames are shown immediately.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P182-SYNC-TO-REFRESH"),
        station: "dereth-client::gpu::presentation::sync_to_refresh::a_real_hidden_swap_chain_presents_with_the_configured_interval",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.window.a-dragged-size-lasts-the-run",
        says: "A size the player drags the window to is not saved as the resolution. Leaving full \
               screen comes back to it, and choosing the saved resolution still resizes the window \
               to that.",
        since: THIS_CLIENT,
        divergence: "CD-resizable-window",
        evidence: Evidence::Private("AC-EVID-WINDOW-DRAGGED-SIZE"),
        station: "dereth-client-runtime::lib::app::resolution_app_tests::a_dragged_size_survives_full_screen_and_the_saved_resolution_can_still_be_chosen",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.window.a-mac-window-counts-its-size-in-points",
        says: "On macOS the client's window counts its size and the pointer in points, so it \
               opens as large on a Retina screen as on any other, and the pointer lands on the \
               same place in the picture. Horizon is drawn at the window's own pixels, and the \
               other interfaces, whose pictures are a fixed size, at its points. A window counted \
               in pixels is untouched.",
        since: THIS_CLIENT,
        divergence: "CD-mac-window-goes-by-points",
        evidence: Evidence::Private("AC-EVID-WINDOW-MAC-POINTS"),
        station: "dereth-desktop::lib::platform::window::tests::a_mac_window_counts_its_size_and_the_pointer_in_points",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.window.a-resolution-change-keeps-the-windows-top-left",
        says: "Picking a new resolution changes the window's size but keeps its top-left corner \
               where it was, instead of re-centring the window.",
        since: THIS_CLIENT,
        divergence: "CD-001",
        evidence: Evidence::Private("AC-EVID-P184-WINDOW"),
        station: "dereth-client::gpu::presentation::window_position::wired::picking_a_resolution_resizes_without_moving_the_window",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.window.a-saved-size-is-cut-to-the-monitor-it-opens-on",
        says: "A saved window size is cut to what fits the monitor the window opens on, and is \
               never under the login size.",
        since: THIS_CLIENT,
        divergence: "CD-resizable-window",
        evidence: Evidence::Private("AC-EVID-WINDOW-SAVED-SIZE-FITS"),
        station: "dereth-client-runtime::lib::config::tests::a_saved_size_is_cut_to_the_monitor_it_opens_on_and_never_under_the_login_size",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.window.a-screen-held-at-the-login-size-cannot-be-dragged",
        says: "While the screen shown keeps the login size, the player cannot drag the window. In \
               the world, and at a screen drawn at the player's own size, they can.",
        since: THIS_CLIENT,
        divergence: "CD-resizable-window",
        evidence: Evidence::Private("AC-EVID-WINDOW-DRAG-HELD-SCREEN"),
        station: "dereth-client-runtime::lib::app::tests::the_window_is_held_only_on_a_screen_that_keeps_the_login_size",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.window.dragging-a-window-stops-at-the-login-size",
        says: "A window the player can drag stops at the login size, 800 by 600. A window \
               they cannot drag has no such floor.",
        since: THIS_CLIENT,
        divergence: "CD-resizable-window",
        evidence: Evidence::Private("AC-EVID-WINDOW-DRAG-FLOOR"),
        station: "dereth-desktop::lib::platform::window::tests::a_dragged_game_window_stops_at_the_login_size",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.window.leaving-full-screen-puts-the-window-back-where-it-was",
        says: "Leaving full screen puts the window back with its top-left corner where it was \
               before it went full screen, instead of centring it on the screen, moving it only \
               as far as it must to stay on the screen.",
        since: THIS_CLIENT,
        divergence: "CD-001",
        evidence: Evidence::Private("AC-EVID-WINDOW-POSITION-LEAVING-FULL-SCREEN"),
        station: "dereth-client::gpu::presentation::window_position::wired::leaving_full_screen_puts_the_window_back_where_it_was",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.window.only-a-window-the-player-sizes-keeps-its-size",
        says: "Only a window the player sizes keeps a size for the next start: a window of fixed \
               size, on any platform, writes none and reads none, nor does a tool's window.",
        since: THIS_CLIENT,
        divergence: "CD-resizable-window",
        evidence: Evidence::Private("AC-EVID-WINDOW-ONLY-PLAYER-SIZED"),
        station: "dereth-client-runtime::lib::app::resolution_app_tests::a_window_the_player_does_not_size_keeps_no_size_for_the_next_start",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.window.restored-by-its-window-menu-it-comes-to-the-front",
        says: "On Windows, a window minimized from the front and restored by its window menu's \
               Restore comes back in front of the other windows, as the active one.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-1665-RESTORE-IN-FRONT"),
        station: "dereth-desktop::lib::platform::window::tests::the_window_is_alone_on_its_thread_exactly_while_it_is_minimized",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.window.the-green-button-does-not-change-the-size-it-reopens-at",
        says: "A full screen the window system made by itself, with the green button on a Mac's \
               window, is followed by the picture and isn't the size the window reopens at.",
        since: THIS_CLIENT,
        divergence: "CD-resizable-window",
        evidence: Evidence::Private("AC-EVID-WINDOW-GREEN-BUTTON"),
        station: "dereth-client-runtime::lib::app::resolution_app_tests::a_full_screen_the_window_system_made_is_not_the_size_it_reopens_at",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "presentation.window.the-picture-is-the-windows-real-pixels-at-any-desktop-scaling",
        says: "A resolution is the window's real pixels, whatever scaling the desktop applies: \
               when the desktop resizes the window, the picture and the interface follow its \
               real size, the window does not move, and the player's resolution setting is not \
               rewritten.",
        since: THIS_CLIENT,
        divergence: "CD-004",
        evidence: Evidence::Private("AC-EVID-P188-PHYSICAL-PIXELS"),
        station: "dereth-client-shell::lib::app::tests::physical_window_resize_reaches_the_backbuffer_and_ui_without_changing_preferences",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "presentation.window.the-title-names-the-account-as-it-was-typed",
        says: "The window's title is the client's name followed by the account it logged in \
               with, spelled as the player typed it, so several clients open at once can be told \
               apart on the task bar; with no account the title is the client's name alone. \
               Given the account and password as one -a account:password, it names the account \
               alone.",
        since: THIS_CLIENT,
        divergence: "CD-006",
        evidence: Evidence::Private("AC-EVID-CONFIG-TITLE"),
        station: "dereth-client-runtime::lib::config::tests::the_window_title_carries_the_account_as_typed",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "presentation.window.the-window-opens-at-the-size-it-closed-at",
        says: "The windowed size is saved on exit as Display.WindowSize, once it differs from the \
               resolution, and the next start opens the window at it once the login size lifts. So \
               does a window opened again on a game that went on without one. A saved size below \
               the login size is not read.",
        since: THIS_CLIENT,
        divergence: "CD-resizable-window",
        evidence: Evidence::Private("AC-EVID-WINDOW-CLOSED-SIZE"),
        station: "dereth-client-runtime::lib::config::tests::the_window_size_it_closed_at_is_read_and_one_below_the_login_size_is_not",
        tier: Tier::Cpu,
    },
];
