//! The plugins' windows over the retail client, with a fake graphics device and a fake client
//! behind the hooks: a test plugin's window drawn at the end of each frame with the client's device,
//! the device left as the client set it; and the mouse over the window the window's, the rest the
//! client's, a click on its button answered in the chat and a drag on its title bar moving it.

use crate::common::{
    frame_picture, in_holtburg, in_world, px, screen, FakeDevice, Raster, Run, PLUGIN,
};
use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
use dereth_client_sdk::plugins::Package;
use dereth_plugin_host_retail::capture;
use dereth_plugin_host_retail::draw::d3d;
use dereth_plugin_host_retail::hooks::{on_message, on_sent, Client, Hooks};
use dereth_plugin_host_retail::table::Table;
use dereth_plugin_host_retail::ui::{on_event, Event, Routed, TestInput};
use serde_json::Value;
use std::sync::Mutex;

/// What its button says in the chat.
const HELLO: &str = "Hello from Dereth's window, inside the retail client.";

/// Behaviour: plugins.retail.plugin-windows-are-drawn-over-the-retail-client-and-leave-its-device-as-it-was
#[test]
fn a_plugin_window_is_drawn_with_the_clients_device_and_leaves_its_state_as_the_client_set_it() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut run = Run::new(&hooks, &table);
    let client_state = {
        let mut d = FakeDevice::new(0);
        d.client_draws();
        d.state
    };
    run.open_window();
    // The window and the plugin bar are drawn, every triangle inside a scene of the host's own
    // with the device's state saved, and the scenes closed again.
    let d = &run.client.device;
    assert!(d.triangles > 0, "nothing was drawn");
    assert_eq!(d.stray, 0, "triangles drawn outside a scene or unsaved");
    assert!(d.scenes > 0);
    assert!(!d.in_scene, "a scene left open");
    // The device is as the client left it: every state the drawing changed was put back.
    assert!(d.changes > 0);
    assert_eq!(d.state, client_state);
    // Every picture is made in memory the device keeps across a reset, four bytes a pixel.
    assert!(!d.made.is_empty());
    for t in &d.made {
        assert_eq!(t.pool, d3d::POOL_MANAGED, "{t:?}");
        assert_eq!(t.format, d3d::FMT_A8R8G8B8, "{t:?}");
    }

    // While the device is lost nothing is drawn and nothing of it is touched.
    run.client.device.lost = true;
    let (triangles, changes, made) = (
        run.client.device.triangles,
        run.client.device.changes,
        run.client.device.made.len(),
    );
    run.frames(3);
    assert_eq!(run.client.device.triangles, triangles);
    assert_eq!(run.client.device.changes, changes);
    assert_eq!(run.client.device.made.len(), made);
    run.client.device.lost = false;
    run.frames(1);
    assert!(run.client.device.triangles > triangles);

    // The client makes its device again: the pictures on the old one are let go of, and the
    // window is drawn on the new one, which is left as the client set it too.
    let old = std::mem::replace(&mut run.client.device, FakeDevice::new(2));
    assert!(!old.live.is_empty());
    run.frames(2);
    let d = &run.client.device;
    for t in old.live.keys() {
        assert!(d.released.contains(t), "texture {t} of the old device kept");
    }
    assert!(d.triangles > 0);
    assert_eq!(d.stray, 0);
    assert_eq!(d.state, client_state);
    assert!(!d.made.is_empty());
}

/// Behaviour: plugins.retail.the-mouse-over-a-plugin-window-is-the-windows-and-the-rest-is-the-clients
#[test]
fn the_mouse_over_a_plugin_window_is_the_windows_and_everything_else_goes_on_to_the_client() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut run = Run::new(&hooks, &table);
    run.open_window();
    let (x, y, w, h) = run.window().expect("the window");
    let outside = (x + w + 40.0, y + h + 40.0);
    assert!(outside.0 < 800.0 && outside.1 < 600.0);

    // Away from the window the pointer, its buttons, the wheel and the keys are the client's.
    let kept = |r: Routed| r.kept;
    assert!(!kept(run.event(Event::Move {
        x: outside.0,
        y: outside.1
    })));
    assert!(!kept(run.event(Event::Button {
        button: 0,
        down: true
    })));
    assert!(!kept(run.event(Event::Button {
        button: 0,
        down: false
    })));
    assert!(!kept(run.event(Event::Wheel { notches: 1.0 })));
    assert!(!kept(run.event(Event::Key {
        key: 0x41,
        down: true
    })));
    assert!(!kept(run.event(Event::Char('a'))));

    // Over the window they are the window's: the client never sees the pointer there.
    let (bx, by) = run.button();
    assert!(kept(run.event(Event::Move { x: bx, y: by })));
    assert!(kept(run.event(Event::Wheel { notches: -1.0 })));
    // No line of the window has the keyboard: a key still goes on to the client.
    assert!(!kept(run.event(Event::Key {
        key: 0x41,
        down: true
    })));
    run.frame();
    let press = run.event(Event::Button {
        button: 0,
        down: true,
    });
    assert_eq!(
        press,
        Routed {
            kept: true,
            holding: true
        }
    );
    run.frame();
    let release = run.event(Event::Button {
        button: 0,
        down: false,
    });
    assert_eq!(
        release,
        Routed {
            kept: true,
            holding: false
        }
    );
    // The click reaches the plugin, which says hello in the chat.
    run.client.chat.clear();
    run.frames(3);
    assert_eq!(run.client.chat, [HELLO]);

    // A drag on the title bar moves the window; every move of it is the window's, even off it.
    let (x, y, ..) = run.window().expect("the window");
    let title = (x + 60.0, y + 12.0);
    assert!(kept(run.event(Event::Move {
        x: title.0,
        y: title.1
    })));
    run.frame();
    assert!(kept(run.event(Event::Button {
        button: 0,
        down: true
    })));
    // One long move, which leaves the pointer far off where the window was drawn.
    run.frame();
    assert!(kept(run.event(Event::Move {
        x: title.0 + 300.0,
        y: title.1 + 200.0,
    })));
    run.frame();
    assert!(kept(run.event(Event::Button {
        button: 0,
        down: false
    })));
    run.frames(2);
    let (nx, ny, ..) = run.window().expect("the window");
    assert!(
        (nx - (x + 300.0)).abs() < 1.0 && (ny - (y + 200.0)).abs() < 1.0,
        "the window moved from ({x}, {y}) to ({nx}, {ny})"
    );
    // A press the client had is the client's to the end: its release goes on to the client.
    assert!(!kept(run.event(Event::Move {
        x: outside.0,
        y: 5.0
    })));
    assert!(!kept(run.event(Event::Button {
        button: 1,
        down: true
    })));
    run.frame();
    assert!(!kept(run.event(Event::Button {
        button: 1,
        down: false
    })));
}

/// Behaviour: plugins.retail.the-mouse-over-a-plugin-window-is-the-windows-and-the-rest-is-the-clients
#[test]
fn a_tests_click_and_drag_go_through_the_windows_own_input_path() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut run = Run::new(&hooks, &table);
    run.open_window();
    let test = |run: &Run<'_>, input: TestInput| {
        let mut held = run.hooks.lock().expect("the hooks");
        held.as_mut().expect("hooks").windows().0.test_input(input);
    };
    let testing = |run: &Run<'_>| run.snapshot()["testing"] == true;
    let (bx, by) = run.button();
    run.client.chat.clear();
    test(&run, TestInput::Click { x: bx, y: by });
    while testing(&run) {
        run.frame();
    }
    run.frames(3);
    assert_eq!(run.client.chat, [HELLO]);

    let (x, y, ..) = run.window().expect("the window");
    test(
        &run,
        TestInput::Drag {
            from: (x + 60.0, y + 12.0),
            to: (x + 160.0, y + 112.0),
        },
    );
    while testing(&run) {
        run.frame();
    }
    run.frames(2);
    let (nx, ny, ..) = run.window().expect("the window");
    assert!(
        (nx - (x + 100.0)).abs() < 1.0 && (ny - (y + 100.0)).abs() < 1.0,
        "the window moved from ({x}, {y}) to ({nx}, {ny})"
    );
}

/// A plugin active before the world that enters the account's only character when the list is up.
fn enters_the_only_character() -> Package {
    let manifest = r#"
id = "test.enter"
name = "Enter"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[permissions]
"session.control" = "Logs in."

[capabilities]
required = ["session.pregame"]
"#;
    let main = r#"
on("session.pregame", function(e)
    if #e.characters == 1 then session.select_character(e.characters[1].name) end
end)
"#;
    Package {
        origin: "enter".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// What the window's node `id` says now.
fn says(run: &Run<'_>, id: &str) -> String {
    let mut held = run.hooks.lock().expect("the hooks");
    let (_, host, _) = held.as_mut().expect("hooks").windows();
    let host = host.expect("the plugin host runs");
    let w = host.plugins().window(PLUGIN, "main").expect("the window");
    w.tree.find(id).expect("the node").text("text").to_owned()
}

/// Behaviour: none (a test plugin's window: what it shows)
#[test]
fn a_plugins_window_names_the_character_in_the_world_and_ticks_the_time() {
    let table = Table::built_in().expect("the table");
    let mut packages = crate::common::fixtures();
    packages.push(enters_the_only_character());
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, packages).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    run.client.screen = Some(screen(&table, "character_list"));
    run.open_window();
    assert_eq!(says(&run, "who"), "Character: not in the world yet");
    let time = says(&run, "time");
    let clock = time.strip_prefix("Time: ").expect("the time");
    assert_eq!(clock.len(), 8, "{time}");
    assert!(
        clock.chars().all(|c| c.is_ascii_digit() || c == ':'),
        "{time}"
    );
    // A recorded entry, its messages handed over both ways as the client hands them over: the
    // account's list (one character), the entry, and the server's word on the player, from which
    // the host's model, as Dereth's own, learns who the player is.
    let blobs = &Corpus::shared("melee-attack-run").blobs;
    let named = |run: &Run<'_>| {
        let held = run.hooks.lock().expect("the hooks");
        let game = held.as_ref().expect("hooks").game();
        game.world()
            .player
            .and_then(|p| game.world().weenie(p))
            .is_some_and(|w| !w.pwd.name.is_empty())
    };
    for b in blobs.iter() {
        match b.dir {
            Direction::ServerToClient => on_message(&hooks, &b.payload),
            Direction::ClientToServer => on_sent(&hooks, &b.payload, run.time),
        }
        run.frame();
        if named(&run) {
            break;
        }
    }
    assert!(named(&run), "the recording names its player");
    run.client.screen = Some(in_world(&table));
    run.frames(10);
    assert_eq!(says(&run, "who"), "Character: +Dorsvane");
    // The press count follows the button.
    assert_eq!(says(&run, "presses"), "Pressed 0 times");
    let (bx, by) = run.button();
    {
        let mut held = run.hooks.lock().expect("the hooks");
        let (w, ..) = held.as_mut().expect("hooks").windows();
        w.test_input(TestInput::Click { x: bx, y: by });
    }
    run.frames(8);
    assert_eq!(says(&run, "presses"), "Pressed once");
}

/// Behaviour: none (a test path of the host's own: a picture of the client's frame, as PNG)
#[test]
fn a_frame_is_written_as_a_png_with_its_colours_in_order() {
    // Two pixels across, one down: blue first in, red first out.
    let bgra = [10, 20, 30, 255, 200, 100, 50, 0];
    let bytes = capture::png(2, 1, &bgra).expect("a picture");
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("a PNG");
    let mut rgb = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgb).expect("its pixels");
    assert_eq!((info.width, info.height), (2, 1));
    assert_eq!(info.color_type, png::ColorType::Rgb);
    assert_eq!(&rgb[..info.buffer_size()], [30, 20, 10, 50, 100, 200]);
    // Pixels that are not the picture's size are refused.
    assert!(capture::png(3, 1, &bgra).is_err());
    assert!(capture::png(0, 0, &[]).is_err());
}

/// Behaviour: none (a test path of the host's own: a picture of the client's frame, as PNG)
#[test]
fn a_tests_screenshot_is_the_frame_read_back_after_the_windows_are_drawn() {
    let table = Table::built_in().expect("the table");
    let dir = std::env::temp_dir().join(format!(
        "dereth-retail-host-screenshot-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut run = Run::new(&hooks, &table);
    run.open_window();
    let path = dir.join("frame.png");
    {
        let mut held = run.hooks.lock().expect("the hooks");
        held.as_mut()
            .expect("hooks")
            .windows()
            .0
            .screenshot(path.clone());
    }
    run.frame();
    // Read back after this frame's windows were drawn, the host's scene closed and the client's
    // state put back.
    let (drawn, done) = run
        .client
        .device
        .read_after
        .expect("the frame was read back");
    assert!(drawn > 0, "read back before the windows were drawn");
    assert!(done, "read back inside the host's drawing");
    let snap = run.snapshot();
    assert_eq!(snap["screenshot"]["ok"], true, "{:#}", snap["screenshot"]);
    assert_eq!(snap["screenshot"]["width"], 800);
    let decoder = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(&path).expect("the picture was written"),
    ));
    let mut reader = decoder.read_info().expect("a PNG");
    let mut rgb = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgb).expect("its pixels");
    assert_eq!((info.width, info.height), (800, 600));
    let want: Vec<u8> = frame_picture(800, 600)
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    assert!(
        rgb[..info.buffer_size()] == want[..],
        "the picture is not the frame"
    );
    // One picture a request: the next frame takes none.
    run.client.device.read_after = None;
    run.frame();
    assert!(run.client.device.read_after.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Behaviour: none (a test path of the host's own: a picture of the client's frame, as PNG)
#[test]
fn the_test_socket_asks_for_a_screenshot_and_the_snapshot_says_when_it_is_written() {
    use std::io::{BufRead, BufReader, Write};
    let table = Table::built_in().expect("the table");
    let dir = std::env::temp_dir().join(format!(
        "dereth-retail-host-screenshot-socket-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    run.frames(2);
    let ep: Value =
        serde_json::from_slice(&std::fs::read(&endpoint).expect("the endpoint file")).unwrap();
    let token = ep["token"].as_str().expect("a token").to_owned();
    let stream = std::net::TcpStream::connect(ep["address"].as_str().expect("an address"))
        .expect("it listens");
    stream.set_nonblocking(true).expect("non-blocking");
    let mut stream = BufReader::new(stream);
    // One request, frames run until its answer comes (a guard of frames against a hang only).
    let mut ask = |run: &mut Run<'_>, request: Value| -> Value {
        let mut line = request.to_string();
        line.push('\n');
        stream.get_mut().write_all(line.as_bytes()).expect("sent");
        let mut answer = String::new();
        for _ in 0..10_000 {
            run.frame();
            if matches!(stream.read_line(&mut answer), Ok(n) if n > 0) && answer.ends_with('\n') {
                return serde_json::from_str(&answer).expect("JSON");
            }
        }
        panic!("no answer");
    };
    let path = dir.join("shot.png");
    let refused = ask(
        &mut run,
        serde_json::json!({ "token": token, "op": "screenshot", "path": dir.join("shot.bmp") }),
    );
    assert_eq!(refused["ok"], false);
    let asked = ask(
        &mut run,
        serde_json::json!({ "token": token, "op": "screenshot", "path": path }),
    );
    assert_eq!(asked["ok"], true);
    run.frame();
    let snap = ask(
        &mut run,
        serde_json::json!({ "token": token, "op": "snapshot" }),
    );
    let shot = &snap["snapshot"]["screenshot"];
    assert_eq!(shot["ok"], true, "{shot:#}");
    assert_eq!(shot["path"], path.display().to_string());
    assert!(path.is_file());
    drop(run);
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The plugin panel, the host's own window, comes through the retail client's windows as the
/// plugins' windows do: `/plugin` opens it over the client, drawn and pressable, listing a plugin
/// the player put in the host's plugins folder, still off.
/// Behaviour: plugins.retail.plugin-windows-are-drawn-over-the-retail-client-and-leave-its-device-as-it-was
#[test]
fn the_plugin_panel_is_drawn_over_the_retail_client_and_lists_a_found_plugin_off() {
    use dereth_client_sdk::plugins::{HOST_ID, PANEL};
    let folder = std::env::temp_dir().join(format!("dereth-retail-panel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let found = folder.join("plugins").join("found");
    std::fs::create_dir_all(&found).expect("the plugin's folder");
    std::fs::write(
        found.join("plugin.toml"),
        "id = \"test.found\"\nname = \"Found\"\nversion = \"0.1.0\"\napi = \"0.3\"\n\
         contexts = [\"pregame\", \"world\"]\n",
    )
    .expect("a manifest");
    std::fs::write(found.join("main.lua"), "chat.print(\"found running\")\n").expect("a script");

    let table = Table::built_in().expect("the table");
    let mut hooks = crate::common::hooks(&table, None).expect("hooks");
    hooks.keep_in(folder.clone());
    let hooks = Mutex::new(Some(hooks));
    let mut run = Run::new(&hooks, &table);
    run.frames(2);
    run.client.say("/plugin");
    run.frames(3);
    let snap = run.snapshot();
    let panel = snap["host_windows"]
        .as_array()
        .expect("the host's windows")
        .iter()
        .find(|w| w["plugin"] == HOST_ID && w["window"] == PANEL)
        .cloned()
        .unwrap_or_else(|| panic!("the panel is drawn: {snap:#}"));
    let (x, y) = (
        px(&panel, "x").unwrap_or(-1.0),
        px(&panel, "y").unwrap_or(-1.0),
    );
    let (w, h) = (
        px(&panel, "w").unwrap_or(0.0),
        px(&panel, "h").unwrap_or(0.0),
    );
    assert!(w > 0.0 && h > 0.0, "{panel}");
    let presses = snap["controls"]
        .as_array()
        .expect("controls")
        .iter()
        .filter(|c| {
            let n = |k: &str| px(c, k).unwrap_or(-1.0);
            n("x") >= x && n("y") >= y && n("x") + n("w") <= x + w && n("y") + n("h") <= y + h
        })
        .count();
    assert!(presses > 0, "the panel's controls take presses: {snap:#}");
    {
        let mut held = hooks.lock().expect("the hooks");
        let (_, host, _) = held.as_mut().expect("hooks").windows();
        let plugins = host.expect("the plugin host runs").plugins();
        let listed = plugins.found().into_iter().find(|f| f.id == "test.found");
        assert_eq!(listed.map(|f| f.on), Some(false));
        let tree = format!(
            "{:?}",
            plugins.window(HOST_ID, PANEL).expect("the panel").tree
        );
        assert!(tree.contains("Found"), "{tree}");
    }
    assert!(!run.client.chat.iter().any(|l| l.contains("found running")));
    drop(run);
    drop(hooks);
    let _ = std::fs::remove_dir_all(&folder);
}

/// A plugin's window of its own drawing (window 1, 100,100 200 by 100, taking the pointer and the
/// keys), holding one quad of that size cut by its command's clip to its left half, over a white
/// texture: drawn only from 100 to 200 across.
const OWN_WINDOW: &str = r#"
local data = buffer.create(4 * 20 + 6 * 4)
for i, c in ipairs({ { 100, 100 }, { 300, 100 }, { 300, 200 }, { 100, 200 } }) do
    local at = (i - 1) * 20
    buffer.writef32(data, at, c[1])
    buffer.writef32(data, at + 4, c[2])
    buffer.writef32(data, at + 8, 0)
    buffer.writef32(data, at + 12, 0)
    buffer.writeu32(data, at + 16, 0xFF2040C0)
end
for i, v in ipairs({ 0, 1, 2, 0, 2, 3 }) do
    buffer.writeu32(data, 80 + (i - 1) * 4, v)
end
local white = buffer.create(4)
buffer.writeu32(white, 0, 0xFFFFFFFF)
ui.immediate.texture(7, 1, 1)
ui.immediate.region(7, 0, 0, 1, 1, white)
ui.immediate.frame({ windows = { {
    id = 1, rect = { 100, 100, 200, 100 }, captures = { pointer = true, keyboard = true, text = true },
    cursor = "arrow",
    lists = { {
        vertices = { at = 0, len = 80 }, indices = { at = 80, len = 24 },
        commands = { { clip = { 100, 100, 200, 200 }, texture = 7, first = 0, count = 6 } },
    } },
} } }, data)
"#;

/// A plugin, `origin` and `id`, that draws [`OWN_WINDOW`] and then runs `rest`.
fn own_window_plugin(origin: &str, id: &str, rest: &str) -> Package {
    let manifest = format!(
        r#"
id = "{id}"
name = "Own"
version = "0.1.0"
api = "0.8"
contexts = ["pregame", "world"]

[capabilities]
required = ["ui.immediate", "ui.immediate.textinput"]
"#
    );
    Package {
        origin: origin.to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.into_bytes()),
            (
                "main.lua".to_owned(),
                format!("{OWN_WINDOW}{rest}").into_bytes(),
            ),
        ]
        .into_iter()
        .collect(),
    }
}

/// A plugin drawing [`OWN_WINDOW`] that prints each input but the pointer's moves.
fn draws_its_own() -> Package {
    own_window_plugin(
        "own",
        "test.own",
        r#"
on("ui.immediate.input", function(e)
    if e.kind ~= "move" and e.kind ~= "left" then
        print(e.kind, e.window, e.x, e.y, e.button, e.key, e.down, e.text)
    end
end)
"#,
    )
}

/// A plugin's window of its own drawing is drawn over the client with the client's device, cut to
/// its command's clip, its texture put on the device; a test's look reads its pixel back; and the
/// pointer, a press, keys and typed text reach it (in its pixels, to the window under the pointer
/// and then the one with the focus), kept from the game, while a press elsewhere is the game's (a
/// test's press, as the host's log tells it with a test's depth probe).
/// Behaviour: plugins.retail.the-plugins-own-drawn-windows-are-drawn-and-heard-in-the-retail-client
#[test]
fn a_plugins_own_window_is_drawn_cut_to_its_clip_and_hears_the_players_input() {
    use dereth_plugin_host_retail::ui::{on_event, Event, TestInput};
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![draws_its_own()]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    const BACK: u32 = 0xFF00_0000;
    run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
    {
        let mut held = hooks.lock().expect("the hooks");
        held.as_mut().expect("hooks").probe_depth(true);
    }
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    run.frames(3);
    let r = run.client.device.raster.as_ref().expect("the frame");
    let at = |x: u32, y: u32| r.color[(y * r.width + x) as usize];
    // Drawn where its clip lets it be, not past it, not outside the window.
    assert_ne!(at(150, 150), BACK, "inside the clip");
    assert_eq!(at(250, 150), BACK, "past the clip");
    assert_eq!(at(50, 50), BACK, "outside the window");
    // Its texture went onto the device.
    assert!(run
        .client
        .device
        .made
        .iter()
        .any(|d| d.width == 1 && d.height == 1));
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l == "immediate: look: test.own window 1 drawn at 133,166"),
        "{log:?}"
    );
    // The player's input, as the client's window hears it: over the window, kept from the game.
    let mut ms = 1000;
    let mut event = |e: Event| {
        ms += 10;
        on_event(&hooks, e, ms).kept
    };
    assert!(event(Event::Move { x: 150.0, y: 150.0 }));
    assert!(event(Event::Button {
        button: 0,
        down: true
    }));
    assert!(event(Event::Button {
        button: 0,
        down: false
    }));
    run.frames(1);
    assert!(event(Event::Key {
        key: u32::from(b'A'),
        down: true
    }));
    assert!(
        !event(Event::Key {
            key: u32::from(b'A'),
            down: false
        }),
        "a key let go reaches the game"
    );
    assert!(event(Event::Char('x')));
    run.frames(1);
    // A test's input, as the test socket hands it over: the same path.
    {
        let mut held = hooks.lock().expect("the hooks");
        let w = held.as_mut().expect("hooks").windows().0;
        w.test_input(TestInput::Text("yz".to_owned()));
    }
    run.frames(3);
    // Elsewhere, the game's: the window lets go of the keys.
    assert!(!event(Event::Move { x: 500.0, y: 400.0 }));
    assert!(!event(Event::Button {
        button: 0,
        down: true
    }));
    assert!(!event(Event::Button {
        button: 0,
        down: false
    }));
    run.frames(1);
    assert!(!event(Event::Key {
        key: u32::from(b'B'),
        down: true
    }));
    run.frames(2);
    let heard: Vec<&String> = run
        .client
        .chat
        .iter()
        .filter(|l| l.starts_with("[Own] "))
        .collect();
    assert_eq!(
        heard,
        [
            "[Own] focus 1 nil nil nil nil nil nil",
            "[Own] down 1 150 150 left nil nil nil",
            "[Own] up 1 150 150 left nil nil nil",
            "[Own] key 1 nil nil nil a true nil",
            "[Own] key 1 nil nil nil a false nil",
            "[Own] text 1 nil nil nil nil nil x",
            "[Own] text 1 nil nil nil nil nil y",
            "[Own] text 1 nil nil nil nil nil z",
            "[Own] blur 1 nil nil nil nil nil nil",
        ]
        .map(String::from)
        .iter()
        .collect::<Vec<_>>()
    );
    // With a test's depth probe, the host tells where each of a test's presses went: one on the
    // window kept by it, one elsewhere passed on to the game.
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    {
        let mut held = hooks.lock().expect("the hooks");
        let w = held.as_mut().expect("hooks").windows().0;
        w.test_input(TestInput::Press {
            x: 150.0,
            y: 150.0,
            button: 0,
        });
        w.test_input(TestInput::Press {
            x: 700.0,
            y: 500.0,
            button: 0,
        });
    }
    run.frames(8);
    let presses: Vec<String> = dereth_plugin_host_retail::hooks::take_log(&hooks)
        .into_iter()
        .filter(|l| l.starts_with("input: "))
        .collect();
    assert_eq!(
        presses,
        [
            "input: the test's press (button 0) at 150,150 kept by the plugins' windows",
            "input: the test's press (button 0) at 700,500 passed on to the game",
        ]
    );
}

/// A plugin that prints each press on the game's map it hears: the place, the button and the
/// modifiers held.
fn map_listener() -> Package {
    let manifest = r#"
id = "test.mapclicks"
name = "Clicks"
version = "0.1.0"
api = "0.8"
contexts = ["pregame", "world"]

[capabilities]
required = ["map.clicks"]
"#;
    let main = r#"
on("map.clicked", function(e)
    local m = e.modifiers
    print(string.format("clicked %.1f %.1f %s %s %s %s", e.position.ns, e.position.ew, e.button,
        tostring(m.ctrl), tostring(m.shift), tostring(m.alt)))
end)
"#;
    Package {
        origin: "clicks".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The player's presses on the client's map are told to the plugins at the next frame, as the
/// place under the pointer (where a marker would be drawn on the pixel pressed), the button and
/// the modifiers held; the press always reaches the map, as the plugins hear it as well as, never
/// instead of, what the map does with it. A press on a plugin's own window over the map, one off
/// the map, and any while the map is not shown are told to no one.
/// Behaviour: plugins.retail.the-plugins-hear-the-players-presses-on-the-retail-clients-map
#[test]
fn the_players_presses_on_the_clients_map_are_told_to_the_plugins_and_still_reach_the_map() {
    use dereth_plugin_host_retail::map_marks::{map_point, MapPanel};
    let table = Table::built_in().expect("the table");
    let mut packages = crate::common::fixtures();
    packages.push(map_listener());
    packages.push(draws_its_own());
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, packages).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    const BACK: u32 = 0xFF00_0000;
    run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
    let map = MapPanel {
        origin: (0, 0),
        area: (6, 8, 600, 560),
        shown: true,
    };
    run.client.body = Some(in_holtburg());
    run.client.map = Some(map);
    // A declared window of a plugin's, open over the map.
    run.open_window();
    let (wx, wy, ww, wh) = run.window().expect("the window");
    let mut ms = 1000;
    let mut press = |x: f32, y: f32, button: usize| -> Routed {
        ms += 10;
        let _ = on_event(&hooks, Event::Move { x, y }, ms);
        ms += 10;
        let down = on_event(&hooks, Event::Button { button, down: true }, ms);
        ms += 10;
        let _ = on_event(
            &hooks,
            Event::Button {
                button,
                down: false,
            },
            ms,
        );
        down
    };
    // Holtburg's pixel, the left button: told, and the map still has the press.
    let (hx, hy) = map_point(&map, 42.5, 33.8).expect("on the map");
    #[allow(clippy::cast_precision_loss)]
    let routed = press(hx as f32 + 0.5, hy as f32 + 0.5, 0);
    assert!(!routed.kept, "the press reaches the map");
    // With shift held, the right button.
    let _ = on_event(
        &hooks,
        Event::Key {
            key: 0x10,
            down: true,
        },
        2000,
    );
    let routed = press(400.5, 500.5, 1);
    assert!(!routed.kept);
    let _ = on_event(
        &hooks,
        Event::Key {
            key: 0x10,
            down: false,
        },
        2100,
    );
    // On the plugin's own window over the map (100,100, 200 by 100): the window's, told to no one.
    let routed = press(150.5, 150.5, 0);
    assert!(routed.kept, "the plugin's window has it");
    // On the declared window over the map: the window's, told to no one.
    let routed = press(wx + ww / 2.0, wy + wh / 2.0, 0);
    assert!(routed.kept, "the declared window has it");
    // Off the map.
    let _ = press(700.5, 300.5, 0);
    run.frames(2);
    // The map not shown: told to no one.
    run.client.map = Some(MapPanel {
        shown: false,
        ..map
    });
    run.frames(1);
    let _ = press(hx as f32 + 0.5, hy as f32 + 0.5, 0);
    run.frames(2);
    let heard: Vec<&String> = run
        .client
        .chat
        .iter()
        .filter(|l| l.starts_with("[Clicks] "))
        .collect();
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(
        heard[0].starts_with("[Clicks] clicked 42.")
            && heard[0].contains(" 33.")
            && heard[0].ends_with(" left false false false"),
        "{heard:?}"
    );
    assert!(heard[1].ends_with(" right false true false"), "{heard:?}");
}

/// The client's own reading of the game window's mouse messages, as 6096's input manager reads
/// them: a move alone stores the pointer's place; a press takes the window's capture on the first
/// button down (a count of buttons down) and a release lets it go on the last; a left release
/// ends a drag where the stored place is, whatever place the release itself carries.
#[derive(Debug, Default)]
struct ClientInput {
    /// The stored place of the pointer.
    mouse: (f32, f32),
    /// The buttons down, as the client counts them for its capture.
    down: u32,
    /// The client carries a drag (a left press it saw, not yet let go).
    dragging: bool,
    /// Where each drag the client ended was let go.
    drops: Vec<(f32, f32)>,
}

/// The game window's capture, as the system keeps it: one holder.
#[derive(Debug, Default)]
struct System {
    window_captures: bool,
    /// The client lost a capture it held to someone else's release.
    client_capture_taken: bool,
}

impl ClientInput {
    fn feed(&mut self, e: Event, system: &mut System) {
        match e {
            Event::Move { x, y } => self.mouse = (x, y),
            Event::Button { button, down: true } => {
                self.down += 1;
                if self.down == 1 {
                    system.window_captures = true;
                }
                if button == 0 {
                    self.dragging = true;
                }
            }
            Event::Button {
                button,
                down: false,
            } => {
                if self.down > 0 {
                    self.down -= 1;
                    if self.down == 0 {
                        system.window_captures = false;
                    }
                }
                if button == 0 && std::mem::take(&mut self.dragging) {
                    self.drops.push(self.mouse);
                }
            }
            _ => {}
        }
    }
}

/// One of the game window's messages through the host, as its procedure takes it: the host's
/// delivery, its capture done to the system, and what the client gets fed to the client.
fn window_message(
    hooks: &Mutex<Option<Hooks>>,
    e: Event,
    ms: u32,
    client: &mut ClientInput,
    system: &mut System,
) {
    use dereth_plugin_host_retail::ui::{on_window_message, Capture};
    let d = on_window_message(hooks, e, ms, system.window_captures);
    match d.capture {
        Capture::Take => system.window_captures = true,
        Capture::Release => {
            if client.down > 0 && system.window_captures {
                system.client_capture_taken = true;
            }
            system.window_captures = false;
        }
        Capture::Leave => {}
    }
    if let Some(e) = d.to_client {
        client.feed(e, system);
    }
}

/// The player's drag, as the client carries it: pressed beside a plugin's window (where the
/// client's own interface or 3-D view is), moved across onto the window in steps, and let go in
/// its middle. Answers the client's reading and the system's capture.
fn drag_onto_the_window(hooks: &Mutex<Option<Hooks>>, run: &Run<'_>) -> (ClientInput, System) {
    let (wx, wy, ww, wh) = run.window().expect("the window");
    let (mut client, mut system) = (ClientInput::default(), System::default());
    let mut ms = 5000;
    let mut send = |e: Event, client: &mut ClientInput, system: &mut System| {
        ms += 10;
        window_message(hooks, e, ms, client, system);
    };
    let beside = (wx - 40.0, wy + wh / 2.0);
    send(
        Event::Move {
            x: beside.0,
            y: beside.1,
        },
        &mut client,
        &mut system,
    );
    send(
        Event::Button {
            button: 0,
            down: true,
        },
        &mut client,
        &mut system,
    );
    assert!(client.dragging && system.window_captures);
    for k in 1..=8_u8 {
        let t = f32::from(k) / 8.0;
        let x = beside.0 + (wx + ww / 2.0 - beside.0) * t;
        send(Event::Move { x, y: beside.1 }, &mut client, &mut system);
    }
    send(
        Event::Button {
            button: 0,
            down: false,
        },
        &mut client,
        &mut system,
    );
    (client, system)
}

/// A drag the client carries, let go over a plugin's window, ends on nothing: never at the last
/// place the client saw the pointer beside the window, where its 3-D view would take the item
/// (dropped on the ground, given, sold or put away), and the client always hears the release.
/// Behaviour: plugins.retail.a-client-drag-let-go-over-a-plugin-window-ends-on-nothing
#[test]
fn a_client_drag_let_go_over_a_plugin_window_ends_on_nothing() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut run = Run::new(&hooks, &table);
    run.open_window();
    let (client, _) = drag_onto_the_window(&hooks, &run);
    assert_eq!(client.drops.len(), 1, "the client heard the release");
    let (dx, dy) = client.drops[0];
    assert!(
        !(0.0..800.0).contains(&dx) || !(0.0..600.0).contains(&dy),
        "the drag ended at {dx},{dy}, on the client's screen beside the window"
    );
}

/// A drag the client carries keeps the client's own capture of the pointer while it passes over a
/// plugin's window: the host lets go only of a capture it took itself.
/// Behaviour: plugins.retail.a-client-drag-let-go-over-a-plugin-window-ends-on-nothing
#[test]
fn a_client_drag_over_a_plugin_window_keeps_the_clients_capture() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut run = Run::new(&hooks, &table);
    run.open_window();
    let (_, system) = drag_onto_the_window(&hooks, &run);
    assert!(
        !system.client_capture_taken,
        "the host let go of the client's capture mid-drag"
    );
}

/// With no press of the client's, a move over a plugin's window is the layer's alone; the layer's
/// own press there takes the window's capture and its release lets go of it; and once the window
/// loses the pointer, the client's press is over (a later move over the window is the layer's).
/// Behaviour: plugins.retail.a-client-drag-let-go-over-a-plugin-window-ends-on-nothing
#[test]
fn the_layer_takes_and_lets_go_only_of_its_own_capture_and_keeps_moves_over_its_windows() {
    use dereth_plugin_host_retail::ui::{on_window_message, Capture};
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut run = Run::new(&hooks, &table);
    run.open_window();
    let (wx, wy, ww, wh) = run.window().expect("the window");
    let (mx, my) = (wx + ww / 2.0, wy + wh / 2.0);
    let over = Event::Move { x: mx, y: my };
    let d = on_window_message(&hooks, over, 9000, false);
    assert_eq!(d.to_client, None, "the move is the layer's");
    assert_eq!(d.capture, Capture::Leave);
    // The layer's own press: the window takes the pointer; its release lets it go.
    let d = on_window_message(
        &hooks,
        Event::Button {
            button: 0,
            down: true,
        },
        9010,
        false,
    );
    assert_eq!((d.to_client, d.capture), (None, Capture::Take));
    let d = on_window_message(
        &hooks,
        Event::Button {
            button: 0,
            down: false,
        },
        9020,
        true,
    );
    assert_eq!((d.to_client, d.capture), (None, Capture::Release));
    // A press of the client's beside the window, then the window loses the pointer: the press is
    // over, and a move over the window is the layer's again.
    let beside = Event::Move {
        x: wx - 40.0,
        y: my,
    };
    assert_eq!(
        on_window_message(&hooks, beside, 9030, false).to_client,
        Some(beside)
    );
    let down = Event::Button {
        button: 0,
        down: true,
    };
    assert_eq!(
        on_window_message(&hooks, down, 9040, false).to_client,
        Some(down)
    );
    let moved = on_window_message(&hooks, over, 9050, true);
    assert!(
        matches!(moved.to_client, Some(Event::Move { x, y }) if x < 0.0 && y < 0.0),
        "{moved:?}"
    );
    assert_eq!(moved.capture, Capture::Leave, "the client's capture stays");
    assert_eq!(
        on_window_message(&hooks, Event::Lost, 9060, false).to_client,
        Some(Event::Lost)
    );
    assert_eq!(on_window_message(&hooks, over, 9070, false).to_client, None);
}

/// The interface's drag let go where a plugin's window stands (a declared one, or one of its own
/// drawing) ends on nothing (the host says so in its log), and one let go elsewhere is the client's
/// to end as it does.
/// Behaviour: plugins.retail.a-client-drag-let-go-over-a-plugin-window-ends-on-nothing
#[test]
fn a_drag_let_go_over_a_plugin_window_is_made_to_end_on_nothing() {
    use dereth_plugin_host_retail::ui::{on_drop, on_window_message};
    let table = Table::built_in().expect("the table");
    let mut packages = crate::common::fixtures();
    packages.push(draws_its_own());
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, packages).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    run.open_window();
    let (wx, wy, ww, wh) = run.window().expect("the window");
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let _ = on_window_message(
        &hooks,
        Event::Move {
            x: wx - 40.0,
            y: wy + wh / 2.0,
        },
        9000,
        false,
    );
    assert!(!on_drop(&hooks), "beside the window: the client's");
    let _ = on_window_message(
        &hooks,
        Event::Move {
            x: wx + ww / 2.0,
            y: wy + wh / 2.0,
        },
        9010,
        false,
    );
    assert!(on_drop(&hooks), "over the window: on nothing");
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l.starts_with("drag: let go over a window of the plugins at ")),
        "{log:?}"
    );
    // Over a drawn part of a plugin's own window (its left half, 100 to 200 across, 100 to 200
    // down, taking the pointer) too, by the same reading of where the pointer is.
    let inside = |x: f32, y: f32| x >= wx && x < wx + ww && y >= wy && y < wy + wh;
    let (ox, oy) = [
        (105.0, 105.0),
        (195.0, 195.0),
        (105.0, 195.0),
        (195.0, 105.0),
    ]
    .into_iter()
    .find(|&(x, y)| !inside(x, y))
    .expect("a drawn place of the plugin's own window clear of the declared one");
    let _ = on_window_message(&hooks, Event::Move { x: ox, y: oy }, 9020, false);
    assert!(on_drop(&hooks), "over the plugin's own window: on nothing");
    let _ = on_window_message(&hooks, Event::Move { x: 700.0, y: 560.0 }, 9030, false);
    assert!(
        !on_drop(&hooks),
        "over nothing of the plugins': the client's"
    );
}

/// A plugin's window of its own drawing takes the pointer only where it is drawn: over a part of
/// its rectangle it draws nothing in, the pointer, a press and the interface's drag let go are the
/// client's, as if the window were not there; over a drawn part they are the window's. The pointer
/// passing over the window, or leaving it, is no gesture of the player's; a press on it is.
/// Behaviour: plugins.retail.the-plugins-own-drawn-windows-are-drawn-and-heard-in-the-retail-client
#[test]
fn an_undrawn_part_of_a_plugins_own_window_is_the_clients_and_hovering_is_no_gesture() {
    use dereth_plugin_host_retail::ui::{on_drop, on_event};
    let table = Table::built_in().expect("the table");
    let tells = own_window_plugin(
        "tells",
        "test.tells",
        r#"
on("ui.immediate.input", function(e)
    print(e.kind, permissions.activation() > 0)
end)
"#,
    );
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![tells]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    run.frames(3);
    let mut ms = 1000;
    let mut event = |e: Event| {
        ms += 10;
        on_event(&hooks, e, ms).kept
    };
    let heard = |run: &Run<'_>| -> Vec<String> {
        run.client
            .chat
            .iter()
            .filter_map(|l| l.strip_prefix("[Own] "))
            .map(String::from)
            .collect()
    };
    // The window's right half, inside its rectangle but cut off by its clip: the client's.
    assert!(
        !event(Event::Move { x: 250.0, y: 150.0 }),
        "an undrawn move"
    );
    assert!(!on_drop(&hooks), "a drag let go over an undrawn part");
    assert!(
        !event(Event::Button {
            button: 0,
            down: true
        }),
        "an undrawn press"
    );
    assert!(!event(Event::Button {
        button: 0,
        down: false
    }));
    run.frames(1);
    assert!(heard(&run).is_empty(), "{:?}", run.client.chat);
    // Its left half, where it is drawn: the window's, and hovering there gives no activation.
    assert!(event(Event::Move { x: 150.0, y: 150.0 }), "a drawn move");
    assert!(on_drop(&hooks), "a drag let go over a drawn part");
    run.frames(1);
    assert!(!event(Event::Move { x: 250.0, y: 150.0 }), "off again");
    run.frames(1);
    assert_eq!(heard(&run), ["move false", "left false"]);
    // A press on it is the player's gesture.
    assert!(event(Event::Move { x: 150.0, y: 150.0 }));
    run.frames(1);
    assert!(event(Event::Button {
        button: 0,
        down: true
    }));
    run.frames(1);
    assert_eq!(heard(&run)[3..], ["focus true", "down true"]);
}

/// While a test looks (its depth probe here), every drag the client ends is told: where the client
/// last saw the pointer, and what the release landed on (a slot of the pack's grid and its item, an
/// element by its number, or nothing); with no test looking, nothing is told.
/// Behaviour: plugins.retail.a-client-drag-let-go-over-a-plugin-window-ends-on-nothing
#[test]
fn each_drag_the_client_ends_is_told_where_it_landed_while_a_test_looks() {
    use dereth_plugin_host_retail::hooks::DropSeen;
    use dereth_plugin_host_retail::ui::on_drop_seen;
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, Vec::new()).expect("hooks"),
    ));
    let seen = DropSeen {
        client_at: Some((612, 418)),
        element: Some(0),
        slot: Some((3, 0x5000_0A11)),
        mark: Some(0x1000_0046),
        waiting: Some((4, 0x5000_0A11)),
    };
    on_drop_seen(&hooks, &seen);
    assert!(
        dereth_plugin_host_retail::hooks::take_log(&hooks)
            .iter()
            .all(|l| !l.starts_with("drag: the client's drag ended")),
        "nothing told with no test looking"
    );
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    on_drop_seen(&hooks, &seen);
    on_drop_seen(
        &hooks,
        &DropSeen {
            client_at: Some((-1, -1)),
            waiting: Some((0, 0)),
            ..DropSeen::default()
        },
    );
    on_drop_seen(
        &hooks,
        &DropSeen {
            element: Some(0x1000_049A),
            ..DropSeen::default()
        },
    );
    let told: Vec<String> = dereth_plugin_host_retail::hooks::take_log(&hooks)
        .into_iter()
        .filter(|l| l.starts_with("drag: the client's drag ended"))
        .collect();
    assert_eq!(
        told,
        [
            "drag: the client's drag ended with its pointer at 612,418, let go on slot 3 of the pack's grid (the slot that shows 0x50000a11), its drag mark 0x10000046; an inventory request of kind 4 waits on the server for 0x50000a11",
            "drag: the client's drag ended with its pointer at -1,-1, let go on nothing; no inventory request waits",
            "drag: the client's drag ended with its pointer at somewhere it can't tell, let go on element 0x1000049a; its inventory request can't be told"
        ]
    );
}
