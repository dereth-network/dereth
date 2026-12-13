//! A plugin's sounds (`audio.play`): the spec's `audio` conformance cases, each run in a scripted
//! world whose data holds the game sounds the case names, on a host that keeps what it was asked to
//! play.

use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::conformance::assert_case;

dereth_testkit::scenarios! {
    scenario_a_plugin_plays_a_game_sound_or_a_file_of_its_package_at_a_volume => a_plugin_plays_a_game_sound_or_a_file_of_its_package_at_a_volume ["plugins.audio.a-plugin-plays-a-game-sound-or-a-file-of-its-package-at-a-volume"],
    scenario_a_sound_the_host_cannot_play_is_refused_and_plays_nothing => a_sound_the_host_cannot_play_is_refused_and_plays_nothing ["plugins.audio.a-sound-the-host-cannot-play-is-refused-and-plays-nothing"],
    scenario_a_plugin_plays_sounds_only_when_its_manifest_names_audio_play => a_plugin_plays_sounds_only_when_its_manifest_names_audio_play ["plugins.audio.a-plugin-plays-sounds-only-when-its-manifest-names-audio-play"],
    scenario_a_host_without_sound_does_not_offer_audio_play => a_host_without_sound_does_not_offer_audio_play ["plugins.audio.a-host-without-sound-does-not-offer-audio-play"],
}

fn audio(case: &str, id: &'static str) {
    assert_case("audio", case);
    note_asserted(id);
}

fn a_plugin_plays_a_game_sound_or_a_file_of_its_package_at_a_volume() {
    audio(
        "play",
        "plugins.audio.a-plugin-plays-a-game-sound-or-a-file-of-its-package-at-a-volume",
    );
}

fn a_sound_the_host_cannot_play_is_refused_and_plays_nothing() {
    audio(
        "refused",
        "plugins.audio.a-sound-the-host-cannot-play-is-refused-and-plays-nothing",
    );
}

fn a_plugin_plays_sounds_only_when_its_manifest_names_audio_play() {
    audio(
        "unnamed",
        "plugins.audio.a-plugin-plays-sounds-only-when-its-manifest-names-audio-play",
    );
}

fn a_host_without_sound_does_not_offer_audio_play() {
    audio(
        "without",
        "plugins.audio.a-host-without-sound-does-not-offer-audio-play",
    );
}
