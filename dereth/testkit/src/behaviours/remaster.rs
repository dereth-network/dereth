//! The remaster -- a second, modern drawing of the world that changes pixels only, off unless a
//! player ticks it: that it stands up and goes away in the running session, that its options are
//! read as they should be, and what it draws.
//!
//! One file per subject, so that two changes adding rows at the same time do not edit the same
//! file. [`ROWS`] is in id order; the registry's own test asserts that, and that no id and no
//! evidence handle is repeated anywhere in it.

// `behaviour!` is `#[macro_export]`ed by `mod.rs` above this module's declaration, so it is in
// textual scope here and needs no import.
use super::{Behaviour, Evidence, Tier, THIS_CLIENT};

/// This subject's rows, in id order.
pub static ROWS: &[Behaviour] = &[
    behaviour! {
        id: "remaster.art-pack.remaster-air",
        says: "While an art pack is drawn outdoors, the air over the land takes the place of the \
               fog on the opaque world: far land fades by two layers of air toward the sky behind \
               it and keeps its own dark and light. With nothing of a pack drawn, the fog stays.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-AIR"),
        station: "dereth-client::gpu::rendering::remaster_packs::an_art_packs_air_lets_far_land_keep_its_dark_and_light",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-cloud-shadows",
        says: "While an art pack is drawn outdoors under a high sun, retail's cloud picture, laid \
               over the world, shades the land under it.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-CLOUDS"),
        station: "dereth-client::gpu::rendering::remaster_packs::an_art_packs_clouds_shade_the_ground_under_them",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-draws-a-models-vertex-color-and-color-factor",
        says: "The remaster draws an art pack's model as its picture times its material's color \
               factor times its vertices' color: a neutral gray leaf whose green is in its \
               vertices or its factor is drawn green.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-PACK-COLOR"),
        station: "dereth-client::gpu::rendering::remaster_packs::a_gray_leaf_is_drawn_under_its_vertices_color_and_its_materials_factor",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-draws-far-trees-and-forest-cover",
        says: "With an art pack on, the remaster draws the trees retail's scenery places out past \
               the blocks round the viewer from the pack's far pictures, thinning toward the \
               reach, and lays the forest cover on the far ground.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-FAR-FOREST"),
        station: "dereth-client::gpu::rendering::remaster_packs::a_packs_far_pictures_stand_its_trees_past_the_blocks_round_the_viewer",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-grade",
        says: "While an art pack is drawn the frame takes a little more saturation and contrast \
               and darker corners; with no pack given it takes none of them.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-GRADE"),
        station: "dereth-client::gpu::rendering::remaster_packs::an_art_pack_brings_a_grade_and_no_pack_brings_none",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-grows-grass-on-muddy-banks",
        says: "With a pack's ground on, grass grows in patches over a muddy bank, more the farther                from the water; retail's water ground is laid as the land beside it and, well                inside the water, as the bed; the ground along the water is wet and darker.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-BANKS"),
        station: "dereth-client::gpu::rendering::remaster_packs::a_packs_grass_grows_over_a_muddy_bank_away_from_the_water",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-light",
        says: "While an art pack is drawn what stands outdoors gains on what the sun only \
               grazes, and leaves take the sky \
               from all round and some of the sun in their own shade, less the deeper they \
               lie in their crown.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-LIGHT"),
        station: "dereth-client::gpu::rendering::remaster_packs::an_art_packs_light_is_softer_on_what_the_sun_only_grazes",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-sharpens-blend-edges",
        says: "Close by, an art pack's materials meet in a sharpened edge along retail's masks, \
               the higher standing up through the lower; far off the masks' soft edge stands.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-BLEND-EDGES"),
        station: "dereth-client::gpu::rendering::remaster_packs::a_packs_materials_meet_in_a_sharper_edge_close_by",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-sky-lights-what-the-sun-misses",
        says: "While an art pack is drawn the open sky holds a share of the sun's light and \
               lights what the sun misses, so folds down a cliff do not read as dark streaks.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-SKY"),
        station: "dereth-client::gpu::rendering::remaster_packs::folds_in_a_cliff_do_not_read_as_dark_streaks",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-steep-material-keeps-its-detail",
        says: "On steep ground a pack's material and its normal are read filtered along the                pixel's long reach, so its detail shows down the fall line and does not run                together into streaks.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-CLIFFS"),
        station: "dereth-client::gpu::rendering::remaster_packs::a_steep_material_keeps_its_detail_down_the_fall_line",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.art-pack.remaster-varies-its-ground",
        says: "With a pack's ground on, its materials are laid out in the broad patches of the                retail pictures they replace and vary gently over the land, so a flat material                does not stay flat.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-GROUND"),
        station: "dereth-client::gpu::rendering::remaster_packs::a_packs_flat_material_varies_over_the_land",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.background.a-background-frame-draws-less-and-makes-nothing",
        says: "While the window is in the background the remaster draws its world at half the \
               display's size each way, without the water's mirror, the grass's motion or the \
               upscaler, and going into the background and out of it makes no texture and \
               builds no pipeline.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-BACKGROUND"),
        station: "dereth-client::gpu::rendering::remaster_background::a_background_frame_is_drawn_at_half_size_without_the_mirror_the_grass_motion_or_the_upscaler",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.background.a-background-frame-is-half-the-display-each-way",
        says: "In the background the remaster's frame is half the display each way, and never \
               larger than the player's own render size made its pictures.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-BACKGROUND-SIZE"),
        station: "dereth-remaster::lib::render::tests::a_background_frame_is_half_the_display_each_way_and_never_more_than_its_targets",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.background.the-active-window-draws-as-the-players-settings-ask-again",
        says: "Once the window is the active one again the remaster draws as the player's \
               settings ask, and the picture settles back to the one drawn before the window \
               went to the background.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-BACKGROUND-RETURN"),
        station: "dereth-client::gpu::rendering::remaster_background::back_in_the_foreground_the_frame_is_the_one_the_players_settings_draw",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.build.the-desktop-client-carries-the-remaster-and-the-browser-client-never-does",
        says: "The desktop client is built with the remaster, and the browser client never is: neither \
               its manifest nor anything it depends on for its target asks for it.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-BUILD"),
        station: "dereth-client::cpu::rendering::remaster_build::the_desktop_build_carries_the_remaster_and_the_browser_build_never_does",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.light.the-remaster-follows-the-sun-across-the-light-tick",
        says: "With the remaster on, the land follows the sun as the hour moves on, and it is \
               drawn just as it would be had every block been loaded fresh at the new hour, with \
               no block loaded again to do it.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-LIGHT-TICK"),
        station: "dereth-client::gpu::rendering::remaster_light_tick::the_remaster_follows_the_sun_across_the_light_tick_without_a_block_built_again",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.memory.targets-used-one-after-another-share-their-memory",
        says: "The remaster's targets that a frame uses one after another and that keep nothing                between frames share their memory, and its frames are those it draws with each                in memory of its own, byte for byte; no two sharing are ever used at once.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-SHARED-TARGETS"),
        station: "dereth-client::gpu::rendering::remaster_shared_targets::targets_sharing_memory_draw_the_frame_drawn_without_byte_for_byte",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.memory.tree-pictures-are-kept-packed-close-to-their-drawing",
        says: "The remaster keeps its tree pictures and their far copies as BC7 blocks, a byte                a texel where they were four, and a packed picture reads back within a level of                its drawing on average and within four at nearly every texel.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-PACKED-TREES"),
        station: "dereth-remaster::gpu::packed::a_packed_row_of_tree_pictures_reads_back_within_a_few_levels",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.options.a-live-fidelity-change-is-kept-for-the-next-world",
        says: "A remaster option changed while playing is recorded in the scene the next \
               world is built from, as the landscape options are, so a second login keeps it.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-HIFI-NEXT-WORLD"),
        station: "dereth-client-runtime::lib::app::tests::a_live_fidelity_or_landscape_change_is_kept_for_the_next_world",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.options.every-fidelity-option-is-off-by-default",
        says: "The remaster is off in a fresh profile, with the boxes of what it draws on any \
               card ticked under it, so ticking it alone draws the whole of it; tracing, the \
               upscalers and the art pack wait for the player. Ticked, it is in effect under \
               whichever interface the profile starts in.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-HIFI-PREFS-DEFAULT"),
        station: "dereth-client-runtime::lib::render_prefs::tests::the_remaster_is_off_at_first_and_takes_effect_under_every_interface",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.options.old-effects-boxes-are-ignored",
        says: "A profile naming the boxes of the experimental effects an earlier build had still loads: \
               they are not read, nothing of them is in effect, and neither is an error.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-OLD-BOXES"),
        station: "dereth-client-runtime::lib::render_prefs::tests::a_profile_naming_the_retired_effects_loads_and_they_are_ignored",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.options.the-boxes-are-on-every-interfaces-page-each-off",
        says: "Every interface's Client page ends, in a build with the remaster, with its \
               heading: its box, off by default, its own boxes as they are at first and its \
               three menus, the rest of each page as it is without them. The art pack's box is \
               there only while a pack is open, and NVIDIA's DLSS is named under the rows only \
               where the client carries its library. A build without the remaster has no such \
               heading on any page.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-HIFI-HORIZON-PAGE"),
        station: "dereth-client-contract::lib::options::sheet::tests::the_remasters_boxes_end_every_interfaces_client_page_its_own_box_off",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.options.the-fidelity-section-reaches-the-render-preferences",
        says: "The [Fidelity] options reach the render preferences from the profile and by name \
               on the live path, all off by default.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-HIFI-OPTIONS"),
        station: "dereth-client-runtime::lib::render_prefs::tests::the_render_preferences_carry_the_fidelity_section_from_the_file_and_by_name",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.options.water-reflections-are-full-or-a-quarter-and-a-quarter-at-first",
        says: "The remaster's Water reflections option offers Full and Quarter, reads and writes them by \
               name, and is a quarter until the player chooses Full.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-REFLECTIONS-OPTION"),
        station: "dereth-client-contract::lib::options::remaster::tests::the_water_reflections_are_full_or_a_quarter_and_a_quarter_at_first",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.options.water-reflections-reach-the-water",
        says: "The Water reflections option the player chose sets how large the water's mirror is \
               drawn: a quarter of it until they choose Full.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-REFLECTIONS-ROWS"),
        station: "dereth-scene::lib::world_scene::imp::remaster_rows::tests::the_water_reflections_are_a_quarter_until_the_player_chooses_full",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.startup.the-vulkan-device-is-always-ready-for-the-remaster",
        says: "The renderer the client starts on is the one named or the default whatever the remaster's \
               boxes hold, and the Vulkan device of a build with the remaster is always asked \
               for what the remaster draws with, so ticking its box later needs no restart.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-STARTUP"),
        station: "dereth-client-shell::lib::app::tests::the_start_up_device_is_never_moved_and_vulkan_is_always_ready_for_the_remaster",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.toggle.retail-look-is-byte-identical-after-rounds-of-the-box",
        says: "After rounds of the remaster's box ticked and unticked, Retail Look's frame is the                frame of a session whose box was never ticked, byte for byte, with the same counters.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-TOGGLE-BYTES"),
        station: "dereth-client::gpu::rendering::remaster_on::four_rounds_of_the_box_leave_retail_looks_frame_byte_for_byte_as_never_ticked",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.toggle.the-classic-world-makes-no-pictures-while-the-remaster-draws",
        says: "While the remaster draws the world, the classic scene decodes and uploads none of                the world's pictures, for what is loaded and for what streams in; switched off,                it makes them again, as many as before, round after round.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-HELD-PICTURES"),
        station: "dereth-client::gpu::rendering::remaster_on::the_classic_world_makes_no_pictures_while_the_remaster_draws_and_makes_them_again_after",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.toggle.the-remaster-stands-up-and-goes-away-in-the-running-session",
        says: "Ticking the remaster's box stands it up in the running session and unticking it takes it \
               off the device, round after round, and Retail Look's frame after is the one \
               drawn before any tick, byte for byte.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-TOGGLE"),
        station: "dereth-client::gpu::rendering::remaster_on::ticking_the_remaster_on_and_off_four_times_stands_it_up_and_takes_it_down_each_time",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.toggle.the-window-resizes-while-the-remaster-draws",
        says: "A window resized while the remaster draws into it takes each size, on Vulkan and on \
               Direct3D 12, and the remaster draws every frame at it.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-RESIZE"),
        station: "dereth-client::gpu::rendering::remaster_on::the_window_resizes_while_the_remaster_draws_on_vulkan_and_direct3d_12",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.water.a-patch-of-water-is-in-view-until-it-lies-behind-a-side",
        says: "A patch of water counts as in view while any of it stands inside every side of the view, \
               and as out of it once it lies wholly behind one side, however near.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-MIRROR-IN-VIEW-BOX"),
        station: "dereth-remaster::lib::render::planar::tests::a_box_is_in_view_until_it_lies_wholly_behind_a_side",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.water.a-quarter-mirror-is-half-the-full-one-each-way",
        says: "The water's mirror is drawn at half the frame's size each way at Full, and at half that \
               again at Quarter.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-MIRROR-QUARTER-SIZE"),
        station: "dereth-remaster::lib::render::planar::tests::a_quarter_mirror_is_half_of_the_full_one_each_way",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "remaster.water.quarter-reflections-draw-a-quarter-of-the-mirror",
        says: "Water reflections at Quarter, as they are at first, draw the water's mirror at a quarter \
               of the frame's size each way, Full at half of it, and the water reflects the same \
               scene either way, a little softer at Quarter.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-MIRROR-QUARTER"),
        station: "dereth-client::gpu::rendering::remaster_reflections::water_reflections_draw_the_mirror_at_full_or_a_quarter_of_it",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.water.remaster-ripples-and-retails-color",
        says: "The remaster's water ripples from one repeating picture of wind ripples laid over \
               itself, calming with distance; over a lowered bed its own color is retail's water \
               under the bed's light.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-WATER"),
        station: "dereth-client::gpu::rendering::remaster_water::the_water_ripples_near_lies_calm_far_and_takes_retails_color_over_its_bed",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "remaster.water.the-mirror-is-drawn-only-while-water-is-in-view",
        says: "The remaster draws the water's mirror only while water near the camera stands in the \
               view: looking up from a lake's bank, the lake below the view, it draws none.",
        since: THIS_CLIENT,
        divergence: "CD-037",
        evidence: Evidence::Private("AC-EVID-REMASTER-MIRROR-IN-VIEW"),
        station: "dereth-client::gpu::rendering::remaster_reflections::the_water_is_mirrored_only_while_water_stands_in_the_view",
        tier: Tier::Gpu,
    },
];
