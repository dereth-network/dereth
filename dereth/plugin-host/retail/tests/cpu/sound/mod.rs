//! A plugin's sounds (`audio.play`) in the retail client, over a fake client's sound: the plugin
//! contract's own cases for sounds run as their expectations say, a game sound by its id and a
//! file of the package each played as the client plays an interface sound, on a buffer made once
//! and a voice of the client's own; the player's settings keep a sound from being heard; the
//! plugins hold at most four of the client's voices; and buffers are kept within a bound, let go
//! only once no voice holds them.

use std::sync::{Arc, Mutex};

use dereth_client_sdk::audio::wave::Sample;
use dereth_client_sdk::plugins::Package;
use dereth_client_sdk::primitives::{CellId, DataId, Frame, Position, Quat, Vec3};
use dereth_client_sdk::runtime::frame_hook::{HookSound, SoundSource};
use dereth_plugin_host_retail::game_data::Records;
use dereth_plugin_host_retail::hooks::{on_frame, take_log, Hooks};
use dereth_plugin_host_retail::sound::{SoundOut as _, Voices, KEPT_BYTES, PLUGIN_VOICES};
use dereth_plugin_host_retail::table::Table;

use crate::common::{enter_world, Fake, FakeSound};

/// The game's sound the cases play.
const GAME_SOUND: u32 = 0x0A00_0001;

/// The data files of the tests' client: the one game sound, a short tone.
#[derive(Debug)]
struct OneSound;

impl Records for OneSound {
    fn cell(&self, _id: u32) -> Option<Vec<u8>> {
        None
    }

    fn portal(&self, id: u32) -> Option<Vec<u8>> {
        (id == GAME_SOUND).then(|| {
            let data: Vec<u8> = (0..2000u16).flat_map(|i| (i * 13).to_le_bytes()).collect();
            dereth_client_sdk::audio::testing::wave_record(DataId(id), 1, 16, 22050, &data)
        })
    }
}

/// A sound case of the contract's own, from its folder.
fn case(name: &str) -> Package {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../docs/plugins/conformance/audio")
        .join(name);
    dereth_plugin_host_retail::host::package_in(&dir).expect(name)
}

/// The console lines a case expects, as the chat shows them: a tab between the parts as a space.
fn expected_console(name: &str) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../docs/plugins/conformance/audio")
        .join(name)
        .join("expect.toml");
    let text = std::fs::read_to_string(&path).expect("the case's expectations");
    let doc: toml::Table = text.parse().expect("they read");
    doc["expect"]["console"]
        .as_array()
        .expect("its console")
        .iter()
        .map(|v| {
            v.as_str()
                .expect("a line")
                .replace('\t', " ")
                .trim_end()
                .to_owned()
        })
        .collect()
}

/// What the plugins printed in the chat, each without the plugin's name before it; the host's own
/// lines left out.
fn printed(client: &Fake<'_>) -> Vec<String> {
    client
        .chat
        .iter()
        .filter(|l| !l.starts_with("[Plugins]"))
        .filter_map(|l| l.split_once("] ").map(|(_, rest)| rest.to_owned()))
        .collect()
}

/// The hooks of a client running `packages`, the game's data its one sound.
fn hooks_with(packages: Vec<Package>) -> Hooks {
    let table = Table::built_in().expect("the table");
    let mut h = Hooks::with_packages(&table, None, packages).expect("hooks");
    h.game_mut().use_game_data(Arc::new(OneSound));
    h
}

/// The character in the world, with `sound` the client's; then `seconds` of frames, a tenth of
/// a second apart.
fn run(hooks: &Mutex<Option<Hooks>>, sound: Option<FakeSound>, seconds: u32) -> Fake<'_> {
    let table = Table::built_in().expect("the table");
    let mut client = Fake::new(hooks);
    client.sound = sound;
    let at = Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(80.0, 20.0, 94.0), Quat::IDENTITY),
    );
    let (mut t, _) = enter_world(hooks, &mut client, &table, at);
    for _ in 0..seconds * 10 {
        t += 0.1;
        client.time = t;
        on_frame(hooks, &mut client, t);
    }
    client
}

/// The contract's case for sounds plays one of the game's sounds by its id and a file of the
/// package by its path, at the volumes it gives, and prints what its expectations say. Each sound
/// is a buffer on the client's device made once, played on a voice of the client's own at the
/// loudness the client works out for an interface sound of that volume; the silent one is not
/// heard.
/// Behaviour: plugins.retail.a-plugins-sound-plays-as-the-games-own-interface-sounds-do
#[test]
fn the_contracts_sounds_case_plays_a_game_sound_and_a_file_on_the_clients_own_voices() {
    let hooks = Mutex::new(Some(hooks_with(vec![case("play")])));
    let client = run(&hooks, Some(FakeSound::default()), 2);
    assert_eq!(printed(&client), expected_console("play"));
    let s = client.sound.as_ref().expect("its sound");
    // The game's sound and the file, a buffer each.
    assert_eq!(s.made.len(), 2, "{:?}", s.made);
    let (game, file) = (s.made[0].0, s.made[1].0);
    // At full volume, at half (6 decibels down), at a quarter (12 down); the silent one is not
    // heard.
    assert_eq!(s.started, [(game, 0), (game, -6), (file, -12)]);
    let log = take_log(&hooks).join("\n");
    assert!(
        log.contains("a plugin's the game's sound 0x0A000001 played at 0"),
        "{log}"
    );
    assert!(
        log.contains("a plugin's the file chime.wav played at -12"),
        "{log}"
    );
    assert!(log.contains("too quiet to hear"), "{log}");
}

/// The contract's case for what a host refuses prints what its expectations say; and of the eight
/// sounds started at once, the plugins hold only four of the client's voices, the rest not heard,
/// as a game sound past the client's voices is not.
/// Behaviour: plugins.retail.a-plugins-sound-plays-as-the-games-own-interface-sounds-do
#[test]
fn the_contracts_refused_case_runs_as_it_says_and_the_plugins_hold_at_most_four_voices() {
    let hooks = Mutex::new(Some(hooks_with(vec![case("refused")])));
    let client = run(&hooks, Some(FakeSound::default()), 3);
    assert_eq!(printed(&client), expected_console("refused"));
    let s = client.sound.as_ref().expect("its sound");
    assert_eq!(s.started.len(), PLUGIN_VOICES, "{:?}", s.started);
    assert_eq!(s.made.len(), 1, "one buffer for the one file");
    let log = take_log(&hooks).join("\n");
    assert!(log.contains("the plugins' voices are all playing"), "{log}");
}

/// A plugin whose manifest does not name `audio.play` plays nothing; and a client with no sound
/// device does not offer it at all, as the contract's cases say.
/// Behaviour: plugins.retail.a-plugins-sound-plays-as-the-games-own-interface-sounds-do
#[test]
fn without_the_permission_or_a_sound_device_nothing_plays_as_the_contracts_cases_say() {
    let hooks = Mutex::new(Some(hooks_with(vec![case("unnamed")])));
    let client = run(&hooks, Some(FakeSound::default()), 2);
    assert_eq!(printed(&client), expected_console("unnamed"));
    assert!(client.sound.as_ref().expect("its sound").started.is_empty());
    let hooks = Mutex::new(Some(hooks_with(vec![case("without")])));
    let client = run(
        &hooks,
        Some(FakeSound {
            device: false,
            ..FakeSound::default()
        }),
        2,
    );
    assert_eq!(printed(&client), expected_console("without"));
    let log = take_log(&hooks).join("\n");
    assert!(log.contains("audio.play: not offered"), "{log}");
}

/// A sound of `seconds` seconds, decoded, as the plugin host hands one over.
fn sound(seconds: f64, volume: f32) -> HookSound {
    let frames =
        usize::try_from(dereth_client_sdk::num::to_i32_f64(seconds * 11025.0)).unwrap_or(0);
    HookSound {
        source: SoundSource::File("tone.wav".to_owned()),
        sample: Arc::new(Sample {
            frames: vec![0.25; frames * 2].into(),
            source_rate: 11025,
            source_channels: 2,
            source_bits: 16,
            format_tag: 1,
        }),
        volume,
    }
}

/// With the interface's sounds off, or the client behind with sounds playing only while it is in
/// use, a plugin's sound is not heard: no buffer, no voice, and the host says why, once.
/// Behaviour: plugins.retail.a-plugins-sound-plays-as-the-games-own-interface-sounds-do
#[test]
fn the_players_sound_settings_keep_a_plugins_sound_from_being_heard() {
    let mut out = FakeSound::default();
    let mut v = Voices::default();
    out.settings.interface_on = false;
    v.play(&mut out, vec![sound(0.5, 1.0), sound(0.5, 1.0)], 0.0);
    out.settings.interface_on = true;
    out.settings.only_when_active = true;
    out.settings.active = false;
    v.play(&mut out, vec![sound(0.5, 1.0)], 1.0);
    assert!(out.made.is_empty() && out.started.is_empty());
    let told = v.take_told().join("\n");
    assert_eq!(
        told.matches("the interface's sounds are off").count(),
        1,
        "{told}"
    );
    assert!(
        told.contains("sounds play only while the client is in use"),
        "{told}"
    );
    // In use again: heard.
    out.settings.active = true;
    v.play(&mut out, vec![sound(0.5, 1.0)], 2.0);
    assert_eq!(out.started.len(), 1);
}

/// The buffers are kept within their bound: past it the one played longest ago goes first, but
/// never while a voice of the client's holds it; a sound played again is its kept buffer.
/// Behaviour: plugins.retail.a-plugins-sound-plays-as-the-games-own-interface-sounds-do
#[test]
fn buffers_are_kept_within_their_bound_and_let_go_only_once_no_voice_holds_them() {
    let mut out = FakeSound::default();
    let mut v = Voices::default();
    // Ten seconds of 16-bit stereo is 441 000 bytes: forty fill more than the bound.
    let sounds: Vec<HookSound> = (0..40).map(|_| sound(10.0, 1.0)).collect();
    let mut t = 0.0;
    for s in &sounds {
        t += 1.0;
        v.play(&mut out, vec![s.clone()], t);
        out.end_all();
    }
    let (count, bytes) = v.kept();
    assert!(bytes <= KEPT_BYTES, "{bytes}");
    assert_eq!(count + out.released.len(), 40);
    // The first ones went, oldest first, none held.
    assert_eq!(out.released[..2], [1, 2]);
    // Played again, a kept sound is its own buffer.
    let before = out.made.len();
    v.play(&mut out, vec![sounds[39].clone()], t + 1.0);
    assert_eq!(out.made.len(), before);
    // A buffer a voice holds is never let go, however old.
    let mut out = FakeSound::default();
    let mut v = Voices::default();
    v.play(&mut out, vec![sounds[0].clone()], 0.0);
    for (i, s) in sounds[1..].iter().enumerate() {
        v.play(
            &mut out,
            vec![s.clone()],
            1.0 + f64::from(u32::try_from(i).unwrap()),
        );
        // Every voice but the first one's ends.
        for voice in out.voices.iter_mut().skip(1) {
            voice.1 = false;
        }
    }
    assert!(!out.released.contains(&1), "{:?}", out.released);
    assert!(out.ready());
}

/// The client makes its sound device once its interface is up, after its first frames: the
/// host waits for it before it is made, so sounds are offered from its first frame; with none
/// by the character screen it is made without them.
/// Behaviour: plugins.retail.a-plugins-sound-plays-as-the-games-own-interface-sounds-do
#[test]
fn the_host_waits_for_the_clients_sound_device_until_the_character_screen() {
    use dereth_client_sdk::plugin_api::HostCapability;
    let table = Table::built_in().expect("the table");
    let offered = |hooks: &Mutex<Option<Hooks>>| {
        hooks.lock().expect("the hooks").as_mut().and_then(|h| {
            h.windows().1.map(|host| {
                host.plugins()
                    .config()
                    .capabilities
                    .contains(&HostCapability::AudioPlay)
            })
        })
    };
    // The device comes a few frames in: the host is made then, with sounds.
    let hooks = Mutex::new(Some(hooks_with(Vec::new())));
    let mut client = Fake::new(&hooks);
    client.sound = Some(FakeSound {
        device: false,
        ..FakeSound::default()
    });
    for k in 0..5u32 {
        on_frame(&hooks, &mut client, f64::from(k) * 0.1);
    }
    assert_eq!(offered(&hooks), None, "no host yet");
    client.sound.as_mut().expect("its sound").device = true;
    on_frame(&hooks, &mut client, 0.6);
    assert_eq!(offered(&hooks), Some(true));
    // None by the character screen: made without them.
    let hooks = Mutex::new(Some(hooks_with(Vec::new())));
    let mut client = Fake::new(&hooks);
    client.sound = Some(FakeSound {
        device: false,
        ..FakeSound::default()
    });
    on_frame(&hooks, &mut client, 0.0);
    assert_eq!(offered(&hooks), None);
    client.screen = Some(crate::common::screen(&table, "character_list"));
    on_frame(&hooks, &mut client, 0.1);
    assert_eq!(offered(&hooks), Some(false));
}
