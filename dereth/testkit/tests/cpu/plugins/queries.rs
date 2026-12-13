//! What a plugin asks of the world without moving (`nav.sights`, `nav.path`'s options,
//! `nav.ray`, `nav.walkable`, `nav.stand`, `nav.where`, `nav.shot`, `nav.rooms`): the spec's `nav`
//! conformance cases for many lines of sight at once, routes from elsewhere, near a place and off
//! the loaded ground, rays, straight walks, places to stand, what ground a place is on, shots and
//! rooms, each run in a scripted world of walls, a door, a ledge, a ceiling, rooms and creatures.

use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::conformance::assert_case;

dereth_testkit::scenarios! {
    scenario_shots_reach_as_far_as_their_speed_carries_them_over_a_low_wall_and_onto_a_roof => shots_reach_as_far_as_their_speed_carries_them_over_a_low_wall_and_onto_a_roof ["plugins.nav.shots-reach-as-far-as-their-speed-carries-them-over-a-low-wall-and-onto-a-roof"],
    scenario_the_rooms_of_an_inside_name_its_doorways_drops_and_ways_out => the_rooms_of_an_inside_name_its_doorways_drops_and_ways_out ["plugins.nav.the-rooms-of-an-inside-name-its-doorways-drops-and-ways-out"],
    scenario_rays_straight_walks_and_places_to_stand_meet_walls_doors_ledges_and_the_ground => rays_straight_walks_and_places_to_stand_meet_walls_doors_ledges_and_the_ground ["plugins.nav.rays-straight-walks-and-places-to-stand-meet-walls-doors-ledges-and-the-ground"],
    scenario_places_a_walk_joins_share_an_area_and_a_walled_in_place_has_another => places_a_walk_joins_share_an_area_and_a_walled_in_place_has_another ["plugins.nav.places-a-walk-joins-share-an-area-and-a-walled-in-place-has-another"],
    scenario_lines_of_sight_to_many_targets_stop_at_walls_doors_and_creatures_when_asked => lines_of_sight_to_many_targets_stop_at_walls_doors_and_creatures_when_asked ["plugins.nav.lines-of-sight-to-many-targets-stop-at-walls-doors-and-creatures-when-asked"],
    scenario_a_route_starts_where_asked_ends_near_and_stops_at_the_loaded_ground => a_route_starts_where_asked_ends_near_and_stops_at_the_loaded_ground ["plugins.nav.a-route-starts-where-asked-ends-near-and-stops-at-the-loaded-ground"],
}

fn lines_of_sight_to_many_targets_stop_at_walls_doors_and_creatures_when_asked() {
    assert_case("nav", "sights");
    note_asserted(
        "plugins.nav.lines-of-sight-to-many-targets-stop-at-walls-doors-and-creatures-when-asked",
    );
}

fn a_route_starts_where_asked_ends_near_and_stops_at_the_loaded_ground() {
    assert_case("nav", "path-options");
    note_asserted(
        "plugins.nav.a-route-starts-where-asked-ends-near-and-stops-at-the-loaded-ground",
    );
}

fn rays_straight_walks_and_places_to_stand_meet_walls_doors_ledges_and_the_ground() {
    assert_case("nav", "ground");
    note_asserted(
        "plugins.nav.rays-straight-walks-and-places-to-stand-meet-walls-doors-ledges-and-the-ground",
    );
}

fn places_a_walk_joins_share_an_area_and_a_walled_in_place_has_another() {
    assert_case("nav", "where");
    note_asserted(
        "plugins.nav.places-a-walk-joins-share-an-area-and-a-walled-in-place-has-another",
    );
}

fn shots_reach_as_far_as_their_speed_carries_them_over_a_low_wall_and_onto_a_roof() {
    assert_case("nav", "shot");
    note_asserted(
        "plugins.nav.shots-reach-as-far-as-their-speed-carries-them-over-a-low-wall-and-onto-a-roof",
    );
}

fn the_rooms_of_an_inside_name_its_doorways_drops_and_ways_out() {
    assert_case("nav", "rooms");
    note_asserted("plugins.nav.the-rooms-of-an-inside-name-its-doorways-drops-and-ways-out");
}
