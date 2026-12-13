//! A plugin's windows of its own drawing, kept by a host with no screen: the spec's `immediate`
//! conformance cases, each run on the host's frames alone, its input scripted.

use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::conformance::assert_case;

dereth_testkit::scenarios! {
    scenario_a_game_object_is_dragged_between_the_hosts_windows_and_a_plugins_own => a_game_object_is_dragged_between_the_hosts_windows_and_a_plugins_own ["plugins.immediate.a-game-object-is-dragged-between-the-hosts-windows-and-a-plugins-own"],
    scenario_a_drop_reaches_a_plugins_own_window_only_where_it_is_drawn => a_drop_reaches_a_plugins_own_window_only_where_it_is_drawn ["plugins.immediate.a-drop-reaches-a-plugins-own-window-only-where-it-is-drawn"],
    scenario_a_plugins_own_windows_are_kept_as_its_last_frame_drew_them => a_plugins_own_windows_are_kept_as_its_last_frame_drew_them ["plugins.immediate.a-plugins-own-windows-are-kept-as-its-last-frame-drew-them"],
    scenario_a_press_focuses_a_plugins_own_window_and_keys_follow_the_focus => a_press_focuses_a_plugins_own_window_and_keys_follow_the_focus ["plugins.immediate.a-press-focuses-a-plugins-own-window-and-keys-follow-the-focus"],
    scenario_text_reaches_a_plugins_own_window_only_while_it_has_the_focus => text_reaches_a_plugins_own_window_only_while_it_has_the_focus ["plugins.immediate.text-reaches-a-plugins-own-window-only-while-it-has-the-focus"],
}

fn a_plugins_own_windows_are_kept_as_its_last_frame_drew_them() {
    assert_case("immediate", "frames");
    note_asserted("plugins.immediate.a-plugins-own-windows-are-kept-as-its-last-frame-drew-them");
}

fn a_press_focuses_a_plugins_own_window_and_keys_follow_the_focus() {
    assert_case("immediate", "input");
    note_asserted(
        "plugins.immediate.a-press-focuses-a-plugins-own-window-and-keys-follow-the-focus",
    );
}

fn text_reaches_a_plugins_own_window_only_while_it_has_the_focus() {
    assert_case("immediate", "text");
    note_asserted(
        "plugins.immediate.text-reaches-a-plugins-own-window-only-while-it-has-the-focus",
    );
}

fn a_game_object_is_dragged_between_the_hosts_windows_and_a_plugins_own() {
    assert_case("immediate", "drag");
    note_asserted(
        "plugins.immediate.a-game-object-is-dragged-between-the-hosts-windows-and-a-plugins-own",
    );
}

fn a_drop_reaches_a_plugins_own_window_only_where_it_is_drawn() {
    assert_case("immediate", "drop-where-drawn");
    note_asserted("plugins.immediate.a-drop-reaches-a-plugins-own-window-only-where-it-is-drawn");
}
