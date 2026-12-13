//! A plugin's sounds on the desktop: `audio.play` of one of the game's waves and of a WAV file the
//! plugin ships goes from the desktop's own plugin host through the client's frame to the mixer,
//! and the device's block carries both; a desktop with no sound does not offer it.
//!
//! Fixture: the retail dats (a game wave), a plugin folder written for the test, and a headless
//! client with its sound output replaced by one whose fill the test runs, as the device's own
//! callback would.

use dereth_audio::MIX_RATE;
use dereth_client_runtime::audio::Audio;
use dereth_client_runtime::present::NullPresentation;
use dereth_plugin_api::HostCapability;
use dereth_primitives::DataId;
use {dereth_client::app::App, dereth_client_runtime::config::Config};

use crate::common::client_dir;

/// Below this a sound is not heard over a desktop's noise floor: −40 dBFS.
const AUDIBLE: f32 = 0.01;

/// An output whose fill the test keeps, and runs as the device would.
#[derive(Default)]
struct Endpoint {
    #[allow(clippy::type_complexity)] // a one-off, named where it is read
    fill: Option<Box<dyn FnMut(&mut [f32]) + Send>>,
}

impl dereth_client_runtime::platform::audio_out::AudioOutput for Endpoint {
    fn probe(&mut self) -> Result<(u32, u16), String> {
        Ok((MIX_RATE, 2))
    }
    fn start(
        &mut self,
        fill: Box<dyn FnMut(&mut [f32]) + Send>,
    ) -> Result<Box<dyn std::any::Any>, String> {
        self.fill = Some(fill);
        Ok(Box::new(()))
    }
}

/// The first of the game's waves that plays, by id.
fn a_game_wave(store: &dereth_dat::RetailDatStore) -> u32 {
    use dereth_assets::Decode as _;
    (0x0A00_0001..0x0A00_1000)
        .find(|&id| {
            store.read_portal(DataId(id)).ok().is_some_and(|bytes| {
                dereth_assets::audio::Wave::decode_payload(DataId(id), &bytes)
                    .ok()
                    .and_then(|w| dereth_audio::wave::decode(&w, &bytes).ok())
                    .is_some_and(|s| s.seconds() > 0.05 && s.seconds() < 10.0)
            })
        })
        .expect("the data holds a game wave")
}

/// Behaviour: plugins.audio.a-plugins-sound-reaches-the-desktops-output
#[test]
fn a_plugins_game_sound_and_its_own_file_reach_the_desktops_output() {
    assert!(
        dereth_dat::testing::have_dats(),
        "the retail dats hold the game's wave"
    );
    let mut scratch =
        dereth_dat::testing::ScratchDir::new("plugin-sounds").expect("a disposable directory");
    let store = dereth_dat::testing::open_store_or_fail();
    let wave = a_game_wave(&store);

    // A plugin that plays the game's wave and a file of its own as it loads.
    let dir = scratch.path().join("chime");
    std::fs::create_dir_all(&dir).expect("the plugin's folder");
    std::fs::write(
        dir.join("plugin.toml"),
        "id = \"test.chime\"\nname = \"Chime\"\nversion = \"1.0.0\"\napi = \"0.11\"\n\n\
         [permissions]\n\"audio.play\" = \"Chimes.\"\n",
    )
    .expect("the manifest");
    std::fs::write(
        dir.join("main.lua"),
        format!("audio.play({wave:#010X})\naudio.play(\"chime.wav\", 0.5)\n"),
    )
    .expect("the script");
    let tone: Vec<u8> = (0..MIX_RATE / 5)
        .flat_map(|i| if i % 16 < 8 { 16_000i16 } else { -16_000 }.to_le_bytes())
        .collect();
    std::fs::write(
        dir.join("chime.wav"),
        dereth_audio::testing::wav_file(1, 16, MIX_RATE, &tone),
    )
    .expect("the sound");

    let mut app = App::with_presentation(
        Config {
            headless: true,
            sound: false,
            ui: true,
            world: false,
            character: false,
            dat_dir: client_dir(),
            preferences_file: scratch.path().join("prefs.ini"),
            ..Config::default()
        },
        Box::new(NullPresentation::new(800, 600)),
    )
    .expect("the application starts");
    app.start_shell().expect("the shell starts");
    let plugins = dereth_client::plugins::DesktopPlugins {
        extra_dirs: vec![scratch.path().to_path_buf()],
        ..Default::default()
    };
    let offered = |app: &mut App| {
        app.frame_hook_mut()
            .and_then(|h| {
                h.as_any_mut()
                    .downcast_mut::<dereth_plugin_host::PluginHook>()
            })
            .expect("the plugin host")
            .host
            .config()
            .capabilities
            .contains(&HostCapability::AudioPlay)
    };
    // Started with its sound off, the client has no sound device: no audio.play.
    plugins.install(&mut app);
    assert!(
        !offered(&mut app),
        "a desktop with no sound offers no audio.play"
    );

    let mut out = Endpoint::default();
    app.audio = Some(Audio::with_output(
        dereth_audio::Prefs::default(),
        1,
        Some(&mut out),
    ));
    let mut fill = out.fill.take().expect("the output was started");
    plugins.install(&mut app);
    assert!(
        offered(&mut app),
        "a desktop with a sound device offers audio.play"
    );
    for _ in 0..3 {
        assert!(app.frame());
    }
    assert_eq!(
        app.audio_mut().expect("sound").active_voices(),
        2,
        "the game's wave and the plugin's file"
    );
    let mut block = vec![0.0f32; MIX_RATE as usize / 10 * 2];
    fill(&mut block);
    let peak = block.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > AUDIBLE, "the device's block peaks at {peak}");

    scratch.cleanup().expect("remove the scratch directory");
}
