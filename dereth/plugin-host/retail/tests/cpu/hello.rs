//! The host inside a client: start checks the client and hooks it, each frame steps the plugin
//! host, a plugin's hello reaches the chat once the game is on screen, and a `/hello`
//! entered in the chat bar is the plugin's, answered in the chat. A fake client stands behind the
//! hook table's entries. The game's data is offered only where the data files were read, and the
//! camera, the overlays and the map's presses only where the client's own paths for them were
//! found. The plugin host's own lines are collected for the host's log.

use std::collections::BTreeMap;
use std::sync::Mutex;

use dereth_plugin_host_retail::hooks::{arm, on_frame, on_line_typed, take_log, Hooks};
use dereth_plugin_host_retail::image::Image;
use dereth_plugin_host_retail::table::{Kind, Table};

use crate::common::{image, in_world, screen, Fake};

/// Where the hooks and trampolines of the test are: made-up places, nowhere near the client's.
const FRAME_HOOK: u32 = 0x6000_0000;
const LINE_HOOK: u32 = 0x6000_1000;
const MESSAGE_HOOK: u32 = 0x6000_2000;
const SENDING_HOOK: u32 = 0x6000_3000;
const QUESTION_HOOK: u32 = 0x6000_4000;
const PLUGIN_LIST_HOOK: u32 = 0x6000_5000;
const PLUGIN_HOOK: u32 = 0x6000_6000;
const MOVED_HOOK: u32 = 0x6000_7000;
const PALETTE_MADE_HOOK: u32 = 0x6000_8000;
const PALETTE_LET_GO_HOOK: u32 = 0x6000_9000;
const MAKE_DEVICE_HOOK: u32 = 0x6000_B000;
const RESET_DEVICE_HOOK: u32 = 0x6000_C000;
const WINDOW_WATCH_HOOK: u32 = 0x6000_D000;
const DROP_HOOK: u32 = 0x6000_E000;
const FELLOWSHIP_BOX_HOOK: u32 = 0x6000_E000;
const SCENE_HOOK: u32 = 0x6000_F000;
const TRAMPOLINES: u32 = 0x7000_0000;

/// The plugin's line at load, as the chat shows it.
const HELLO: &str = "[Hello] hello from Dereth";
/// Its answer to `/hello`.
const ANSWER: &str = "Hello from Dereth, inside the retail client.";

/// Behaviour: plugins.retail.a-plugin-in-the-retail-client-says-hello-and-answers-its-command
#[test]
fn start_hooks_the_client_and_a_plugin_says_hello_and_answers_its_command() {
    let table = Table::built_in().expect("the built-in table reads");
    let bytes = image(&table);
    let ours: BTreeMap<&str, u32> = [
        ("frame-presented", FRAME_HOOK),
        ("line-typed", LINE_HOOK),
        ("scene-drawn", SCENE_HOOK),
        ("message-arrived", MESSAGE_HOOK),
        ("message-sending", SENDING_HOOK),
        ("confirmation-asked", QUESTION_HOOK),
        ("fellowship-box-made", FELLOWSHIP_BOX_HOOK),
        ("plugin-list-asked", PLUGIN_LIST_HOOK),
        ("plugin-asked", PLUGIN_HOOK),
        ("player-moved", MOVED_HOOK),
        ("palette-made", PALETTE_MADE_HOOK),
        ("palette-let-go", PALETTE_LET_GO_HOOK),
        ("make-device-call", MAKE_DEVICE_HOOK),
        ("reset-device-call", RESET_DEVICE_HOOK),
        ("game-window-messages", WINDOW_WATCH_HOOK),
        ("drop-made", DROP_HOOK),
    ]
    .into_iter()
    .collect();
    let armed = arm(
        &Image {
            base: table.client.image_base,
            bytes: &bytes,
        },
        &table,
        &ours,
        TRAMPOLINES,
    )
    .expect("start takes the client");
    // Start checked the client and found every entry, hooking the detours and keeping the place
    // of everything it calls or reads.
    let mut names: Vec<&str> = table.entries.iter().map(|e| e.name.as_str()).collect();
    names.sort_unstable();
    let mut matched: Vec<&str> = armed.checked.matched.iter().map(String::as_str).collect();
    matched.sort_unstable();
    assert_eq!(matched, names);
    assert!(armed.checked.left_out.is_empty());
    assert_eq!(
        armed.detours.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "confirmation-asked",
            "drop-made",
            "fellowship-box-made",
            "frame-presented",
            "game-window-messages",
            "line-typed",
            "message-arrived",
            "message-sending",
            "palette-let-go",
            "palette-made",
            "player-moved",
            "plugin-asked",
            "plugin-list-asked",
            "scene-drawn",
        ]
    );
    for e in table
        .entries
        .iter()
        .filter(|e| !matches!(e.kind, Kind::Detour | Kind::Redirect))
    {
        assert_eq!(armed.addresses.get(&e.name), Some(&e.address), "{}", e.name);
    }
    // Each redirect: its pushes, then a call of the host's function that returns where the
    // client's own call did.
    assert_eq!(
        armed
            .redirects
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["make-device-call", "reset-device-call"]
    );
    for (name, hook) in [
        ("make-device-call", MAKE_DEVICE_HOOK),
        ("reset-device-call", RESET_DEVICE_HOOK),
    ] {
        let e = table.entry(name).expect(name);
        let p = e.patch.as_ref().expect("its bytes");
        let r = &armed.redirects[name];
        assert_eq!(r.site, e.address + p.at, "{name}");
        assert_eq!(r.original, p.from, "{name}");
        let (pushes, call) = r.at_site.split_at(p.to.len());
        assert_eq!(pushes, p.to.as_slice(), "{name}");
        let back = r.site + u32::try_from(p.from.len()).unwrap();
        let rel = u32::from_le_bytes([call[1], call[2], call[3], call[4]]);
        assert_eq!((call[0], back.wrapping_add(rel)), (0xE8, hook), "{name}");
    }

    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut client = Fake::new(&hooks);
    // Before the first frame the host has not run, so nothing is claimed.
    assert!(!on_line_typed(&hooks, "/hello"));
    // The character list: frames step the host, and the plugin's hello waits for the game's chat.
    client.screen = Some(in_world(&table) ^ 1);
    let mut time = 0.0;
    for _ in 0..3 {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
    }
    assert!(client.chat.is_empty(), "{:?}", client.chat);
    // The tick stepped the host: the plugin's command is claimed now.
    assert!(on_line_typed(&hooks, "/hello"));
    // In the game, the held lines are shown, the hello among them, and the claimed command is
    // answered at the next frame.
    client.screen = Some(in_world(&table));
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    assert!(client.chat.iter().any(|l| l == HELLO), "{:?}", client.chat);
    assert!(client.chat.iter().any(|l| l == ANSWER), "{:?}", client.chat);
    // A /hello entered in the chat bar goes through the client's typed-line path: the plugin's,
    // answered at the next frame. A line no plugin claims goes on to the client.
    client.chat.clear();
    assert!(on_line_typed(&hooks, "/hello"));
    assert!(!on_line_typed(&hooks, "hello there"));
    assert!(!on_line_typed(&hooks, "/t Someone, hello"));
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    assert_eq!(client.chat, [ANSWER]);
}

/// A player's client never carries the palette count's hooks, nor the window watch's: without the
/// tests' options the table is armed without them, every other hook as before, and nothing asks
/// for theirs.
/// Behaviour: plugins.retail.a-plugin-in-the-retail-client-says-hello-and-answers-its-command
#[test]
fn the_palette_counts_hooks_are_armed_only_for_a_test_that_asks() {
    let mut table = Table::built_in().expect("the built-in table reads");
    let bytes = image(&table);
    dereth_plugin_host_retail::fixes::leave_out_palette_count(&mut table);
    dereth_plugin_host_retail::fixes::leave_out_window_watch(&mut table);
    assert!(table.entry("palette-made").is_none() && table.entry("palette-let-go").is_none());
    // Nor the window watch: a test's client kept behind only.
    assert!(table.entry("game-window-messages").is_none());
    let ours: BTreeMap<&str, u32> = [
        ("frame-presented", FRAME_HOOK),
        ("line-typed", LINE_HOOK),
        ("scene-drawn", SCENE_HOOK),
        ("message-arrived", MESSAGE_HOOK),
        ("message-sending", SENDING_HOOK),
        ("confirmation-asked", QUESTION_HOOK),
        ("fellowship-box-made", FELLOWSHIP_BOX_HOOK),
        ("plugin-list-asked", PLUGIN_LIST_HOOK),
        ("plugin-asked", PLUGIN_HOOK),
        ("player-moved", MOVED_HOOK),
        ("drop-made", DROP_HOOK),
    ]
    .into_iter()
    .collect();
    let armed = arm(
        &Image {
            base: table.client.image_base,
            bytes: &bytes,
        },
        &table,
        &ours,
        TRAMPOLINES,
    )
    .expect("start takes the client");
    assert_eq!(armed.detours.len(), ours.len());
    assert!(!armed.detours.contains_key("palette-made"));
    assert!(!armed.addresses.contains_key("palette-let-go"));
}

/// A test's client kept behind: the host says in its log where the client's window is, as it
/// changes: in front, behind (not the one the player is using), or behind and minimized. The
/// plugins run whichever it is.
/// Behaviour: none (a test path of the host's own: a test's client kept behind)
#[test]
fn the_hosts_log_says_where_the_clients_window_is_as_it_changes() {
    use dereth_plugin_host_retail::hooks::{take_log, WindowSeen};
    let table = Table::built_in().expect("the built-in table reads");
    let behind = WindowSeen {
        foreground: false,
        minimized: false,
        width: 800,
        height: 600,
    };
    let in_front = WindowSeen {
        foreground: true,
        ..behind
    };
    let minimized = WindowSeen {
        foreground: true,
        minimized: true,
        ..behind
    };
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut client = Fake::new(&hooks);
    client.screen = Some(in_world(&table));
    let mut time = 0.0;
    let mut frame = |client: &mut Fake<'_>, window: WindowSeen| {
        client.window = Some(window);
        time += 0.05;
        on_frame(&hooks, client, time);
    };
    frame(&mut client, in_front);
    frame(&mut client, behind);
    frame(&mut client, behind);
    // The plugins run behind: a command is answered.
    client.chat.clear();
    assert!(on_line_typed(&hooks, "/hello"));
    frame(&mut client, minimized);
    assert!(
        client.chat.iter().any(|l| l.contains("Hello from Dereth")),
        "{:?}",
        client.chat
    );
    frame(&mut client, in_front);
    client.screen = Some(in_world(&table) ^ 1);
    frame(&mut client, behind);
    let log = take_log(&hooks);
    let said: Vec<&str> = log
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("window:"))
        .collect();
    assert_eq!(
        said,
        [
            "window: in front",
            "window: behind",
            "window: behind, minimized",
            "window: in front",
            "window: behind",
        ]
    );
}

/// A fix that hooks the client is written only when it is on at start: on by default, the
/// full-screen fallback's redirects are among what the host arms; switched off, they are left out.
/// Behaviour: plugins.retail.a-retail-client-fix-is-a-switch-of-the-players-and-the-palette-leak-is-mended
#[test]
fn a_fixs_hook_is_armed_only_when_the_fix_is_on() {
    use dereth_plugin_host_retail::fixes::{leave_out_switched_off, Switches};
    let table = Table::built_in().expect("the built-in table reads");
    let hooks = ["make-device-call", "reset-device-call"];
    assert!(Switches::default().is_on("full-screen-fallback"));
    let mut on = table.clone();
    leave_out_switched_off(&mut on, &Switches::default());
    for hook in hooks {
        assert!(on.entry(hook).is_some(), "{hook}");
    }
    assert_eq!(on.entries.len(), table.entries.len());
    let mut switches = Switches::default();
    switches
        .set("full-screen-fallback", false)
        .expect("the fix is there");
    let mut off = table.clone();
    leave_out_switched_off(&mut off, &switches);
    for hook in hooks {
        assert!(off.entry(hook).is_none(), "{hook}");
    }
    assert_eq!(off.entries.len(), table.entries.len() - hooks.len());
}

/// A plugin that asks whether the host offers the game's data and its icons at load, in the
/// world.
fn asks_for_data() -> dereth_client_sdk::plugins::Package {
    let manifest = "id = \"test.data\"\nname = \"Data\"\nversion = \"0.1.0\"\napi = \"0.16\"\n\
                    [capabilities]\noptional = [\"game.data\", \"ui.icons\"]\n";
    let main = "print(\"game.data \" .. tostring(host.has(\"game.data\")))\n\
                print(\"ui.icons \" .. tostring(host.has(\"ui.icons\")))\n";
    dereth_client_sdk::plugins::Package {
        origin: "data".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// Where the data files do not open, the host offers neither the game's data nor its icons, and
/// its log says why.
/// Behaviour: plugins.retail.the-plugins-read-the-games-data-from-the-installed-clients-files
#[test]
fn without_the_data_files_the_host_offers_no_game_data_or_icons_and_says_why() {
    let table = Table::built_in().expect("the table");
    let empty = std::env::temp_dir().join(format!("dereth-retail-no-dats-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("a folder");
    let mut state = Hooks::with_packages(&table, None, vec![asks_for_data()]).expect("hooks");
    state.read_tables(empty.clone());
    let hooks = Mutex::new(Some(state));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    let mut log = Vec::new();
    let mut time = 0.0;
    // Frames until the plugin has said (the opening's failure comes from its thread first); the
    // bound guards against a hang only.
    for _ in 0..100_000 {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
        log.extend(take_log(&hooks));
        if client.chat.iter().any(|l| l.contains("ui.icons ")) {
            break;
        }
        std::thread::yield_now();
    }
    let _ = std::fs::remove_dir_all(&empty);
    assert!(
        client.chat.iter().any(|l| l.ends_with("game.data false")),
        "{:?}",
        client.chat
    );
    assert!(
        client.chat.iter().any(|l| l.ends_with("ui.icons false")),
        "{:?}",
        client.chat
    );
    assert!(
        log.iter().any(|l| l.starts_with(
            "the game's data: data.landblock and data.cell are not offered: the data files were \
             not read: "
        )),
        "{log:?}"
    );
}

/// A plugin, in the world, that says at load whether the host offers each of `names`, and says
/// each change of whether the player moved the character themselves (`frame.facts`).
fn asks_for(names: &[&str]) -> dereth_client_sdk::plugins::Package {
    let listed: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
    let manifest = format!(
        "id = \"test.asks\"\nname = \"Asks\"\nversion = \"0.1.0\"\napi = \"0.16\"\n\
         [capabilities]\noptional = [{}]\n",
        listed.join(", ")
    );
    let main = format!(
        "for _, n in ipairs({{{}}}) do print(\"has \" .. n .. \" \" .. tostring(host.has(n))) end\n\
         local moved = nil\n\
         on(\"frame.facts\", function(e)\n\
         \tif e.player_input ~= moved then moved = e.player_input; print(\"moved \" .. tostring(moved)) end\n\
         end)\n",
        listed.join(", ")
    );
    dereth_client_sdk::plugins::Package {
        origin: "asks".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.into_bytes()),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The hooks of a client whose own paths in `missing` were not found, running
/// [`asks_for`]`(names)`.
fn offering(table: &Table, missing: &[&'static str], names: &[&str]) -> Mutex<Option<Hooks>> {
    let mut state = Hooks::with_packages(table, None, vec![asks_for(names)]).expect("hooks");
    for m in missing {
        state.path_missing(m);
    }
    Mutex::new(Some(state))
}

/// Frames until `done` holds of the chat, the clock moving a twentieth of a second each; the bound
/// guards against a hang only.
fn frames_until(
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    time: &mut f64,
    done: impl Fn(&[String]) -> bool,
) {
    for _ in 0..10_000 {
        if done(&client.chat) {
            return;
        }
        *time += 0.05;
        on_frame(hooks, client, *time);
    }
    panic!("it never happened: {:?}", client.chat);
}

/// Of `names`, those the host offers, as the plugin in the world read them, for a client whose own
/// paths in `missing` were not found.
fn offered(table: &Table, missing: &[&'static str], names: &[&str]) -> Vec<String> {
    let hooks = offering(table, missing, names);
    let mut time = 0.0;
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(table, "in_world"));
    frames_until(&hooks, &mut client, &mut time, |chat| {
        names
            .iter()
            .all(|n| chat.iter().any(|l| l.contains(&format!("has {n} "))))
    });
    names
        .iter()
        .filter(|n| {
            client
                .chat
                .iter()
                .any(|l| l.ends_with(&format!("has {n} true")))
        })
        .map(|n| (*n).to_owned())
        .collect()
}

/// The client's camera is offered to the plugins (`ui.camera`) only where the client's camera
/// control was found.
/// Behaviour: none (what the host offers on the client's paths it found; the camera's own turning is checked live)
#[test]
fn the_camera_is_offered_only_where_the_clients_camera_control_was_found() {
    let table = Table::built_in().expect("the table");
    assert_eq!(offered(&table, &[], &["ui.camera"]), ["ui.camera"]);
    assert!(offered(&table, &["camera-control"], &["ui.camera"]).is_empty());
}

/// The plugins' arrow is offered (`overlay.arrow`) only where the client's drawing of its
/// interface was hooked, which it is drawn under; their marks in the world (`overlay.world`) only
/// where the world's part of the screen was found as well; their blips on the radar
/// (`overlay.radar`) only where the radar was found; and their points and lines on the map
/// (`overlay.map`), with the player's presses on it (`map.clicks`), only where the map was found.
/// Behaviour: plugins.retail.the-plugins-arrow-is-drawn-under-the-retail-clients-interface
#[test]
fn the_overlays_are_offered_only_where_what_they_need_was_found() {
    let table = Table::built_in().expect("the table");
    let names = [
        "overlay.arrow",
        "overlay.world",
        "overlay.radar",
        "overlay.map",
        "map.clicks",
    ];
    assert_eq!(offered(&table, &[], &names), names);
    assert_eq!(
        offered(&table, &["scene-drawn"], &names),
        ["overlay.radar", "overlay.map", "map.clicks"]
    );
    assert_eq!(
        offered(&table, &["game-viewport"], &names),
        [
            "overlay.arrow",
            "overlay.radar",
            "overlay.map",
            "map.clicks"
        ]
    );
    assert_eq!(
        offered(&table, &["radar-panel"], &names),
        [
            "overlay.arrow",
            "overlay.world",
            "overlay.map",
            "map.clicks"
        ]
    );
    assert_eq!(
        offered(&table, &["map-panel"], &names),
        ["overlay.arrow", "overlay.world", "overlay.radar"]
    );
}

/// The player's own movement reaches the plugins through the client's handler of the movement
/// keys: a key of the player's it takes is told at the next frame (`frame.facts`,
/// `player_input`), and the frame after, with no key, says the player did not move.
/// Behaviour: none (what the host tells of the player's own movement; the key's own effect on a plugin's movement is `plugins.nav`'s)
#[test]
fn the_players_own_movement_is_told_to_the_plugins_at_the_next_frame() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    let table = Table::built_in().expect("the table");
    let hooks = offering(&table, &[], &[]);
    let mut client = Fake::new(&hooks);
    let at = Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    );
    let (mut time, _) = crate::common::enter_world(&hooks, &mut client, &table, at);
    frames_until(&hooks, &mut client, &mut time, |chat| {
        chat.iter().any(|l| l.ends_with("moved false"))
    });
    client.press_movement_key(crate::common::keys::FORWARD, true);
    frames_until(&hooks, &mut client, &mut time, |chat| {
        chat.iter().any(|l| l.ends_with("moved true"))
    });
    let told = |chat: &[String]| chat.iter().filter(|l| l.ends_with("moved false")).count();
    let before = told(&client.chat);
    frames_until(&hooks, &mut client, &mut time, |chat| told(chat) > before);
}

/// What the plugin host says of a plugin as it runs it (here, one it refuses, for the newer plugin
/// API it needs) is collected for the host's log; a line of a crate not Dereth's is not.
/// Behaviour: none (the host's own log, read by whoever looks into a session)
#[test]
fn the_plugin_hosts_own_lines_reach_the_hosts_log() {
    dereth_plugin_host_retail::lines::install();
    let package = dereth_client_sdk::plugins::Package {
        origin: "test".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.lines\"\nname = \"Lines\"\nversion = \"1.0.0\"\napi = \"99.0\"\n"
                    .to_vec(),
            ),
            ("main.lua".to_owned(), Vec::new()),
        ]
        .into(),
    };
    tracing::warn!(target: "someone_else", "a line of another crate's");
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    // Frames until the host has loaded its plugins, and so refused that one; the bound guards
    // against a hang only.
    let mut lines = Vec::new();
    for i in 0..1_000 {
        on_frame(&hooks, &mut client, f64::from(i) * 0.05);
        lines.extend(dereth_plugin_host_retail::lines::take());
        if lines
            .iter()
            .any(|l: &String| l.contains("refused test.lines"))
        {
            break;
        }
    }
    assert!(
        lines
            .iter()
            .any(|l| l.contains("refused test.lines") && l.contains("99.0")),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.contains("another crate's")),
        "{lines:?}"
    );
}

/// The host offers the status board between its plugins, and can tell who changed the selection
/// (each change's source is the actions' test's).
#[test]
fn the_host_offers_the_status_board_and_tells_who_changed_the_selection() {
    let config = dereth_plugin_host_retail::host::Host::config();
    assert!(config
        .capabilities
        .contains(&dereth_client_sdk::plugin_api::HostCapability::Status));
    assert!(config.selection_source);
}

mod sound {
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
}
