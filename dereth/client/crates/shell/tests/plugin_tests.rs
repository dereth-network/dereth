//! The plugins under each interface. A plugin's hotkey, its marks in the world, its windows and
//! HUDs work under the modern, the classic and the Horizon interface alike; a file a plugin asks
//! for is asked in a dialog of the interface's own, answered by its buttons, as is whether a
//! program that connects as a plugin is let in; a plugin in mirror mode is told what the window and
//! the camera show; switching interfaces with plugins loaded leaves nothing of the last
//! interface behind; a plugin that enters the world takes the screen there as the player's own
//! entry does; a creature a plugin selects is asked for its health as the player's own
//! selection asks, and an item it selects is not; the Casting line of a plugin's cast names the
//! cast, where the player's own names none; and a door the server opens by its motion alone reads
//! open to a plugin once the client's body of it stands open.
//!
//! Fixture: the client at the gameplay screen on the retail dats, on a device-free presentation
//! that builds the world, with a body loaded, the classic and Horizon interfaces brought up beside
//! the modern one (Horizon with no art), and a plugin host with the Luau engine installed as the
//! frame hook. Input is the window's: events queued as the window queues them. The tests that
//! enter the world start instead from a connection to a stand-in server, whose messages reach the
//! client through its own transport and session; the cast's, with the modern interface alone. The
//! door's test has the modern interface alone, and the door comes by the server's create.

use super::*;
use crate::{app::CoreApp, platform::host::NullHost};
use dereth_client_contract::options::{
    interface::{Interface, INTERFACE},
    store,
};
use dereth_client_contract::PrefValue;
use dereth_input::host::HostEvent;
use dereth_input::keys::{Key, MouseButton};
use dereth_plugin_host::{HostConfig, MemoryStorage, Package, PluginHook, PluginHost};

/// Each call's time budget for the tests' plugins: the budget is not what they test, and a busy
/// machine must not stop a plugin.
const UNHURRIED_BUDGET_MS: f64 = 10_000.0;

const CTRL: Key = Key::new(0x11, 0x1D);
const F5: Key = Key::new(0x74, 0x3F);
const ESCAPE: Key = Key::new(0x1B, 0x01);
const F6: Key = Key::new(0x75, 0x40);
const F7: Key = Key::new(0x76, 0x41);
const F9: Key = Key::new(0x78, 0x43);
const SPACE: Key = Key::new(0x20, 0x39);
const ONE: Key = Key::new(0x31, 0x02);
const ENTER: Key = Key::new(0x0D, 0x1C);

/// A plugin that prints an error line (`/err`).
const ERRS: &str = r#"
commands.add("err", "print an error line", function() chat.print("not here", "error") end)
"#;

/// A plugin that asks the player for a key for the third shortcut (`/third`), and says what the
/// check reads, what the bind took it from, and the first shortcut's keys after.
const MOVES: &str = r#"
local function from(list)
	local out = {}
	for _, h in ipairs(list or {}) do
		table.insert(out, type(h) == "table" and h.command or h)
	end
	return table.concat(out, ",")
end
commands.add("third", "give a key to the third shortcut", function()
	task.spawn(function()
		local k = await(bindings.capture())
		local c = bindings.check("UseQuickSlot_3", k.token)
		print("check " .. c.state .. " " .. from(c.from))
		local ok, taken = pawait(bindings.bind("UseQuickSlot_3", k.token))
		print("bind " .. tostring(ok) .. " " .. from(taken))
		print("first " .. table.concat(bindings.of("UseQuickSlot_1"), ","))
	end)
end)
"#;

/// A plugin that asks the player for a key and gives it to the fifth shortcut (`/keys`), or to its
/// own `/go 1` (`/cmdkey`), saying what it was told at each step.
const BINDS: &str = r#"
commands.add("keys", "give a key to the fifth shortcut", function()
	task.spawn(function()
		local k = await(bindings.capture())
		if not k then print("cancelled") return end
		print("pressed " .. k.key)
		local c = bindings.check("UseQuickSlot_5", k.token)
		local from = {}
		for _, h in ipairs(c.from or {}) do
			table.insert(from, type(h) == "table" and h.command or h)
		end
		print("check " .. c.state .. " " .. table.concat(from, ","))
		print("bound " .. tostring((pawait(bindings.bind("UseQuickSlot_5", k.token)))))
		print("of " .. table.concat(bindings.of("UseQuickSlot_5"), ","))
	end)
end)
commands.add("cmdkey", "give a key to /go 1", function()
	task.spawn(function()
		local k = await(bindings.capture())
		print("go bound " .. tostring((pawait(bindings.bind({ command = "go 1" }, k.token)))))
	end)
end)
commands.add("go", "go", function(args) print("go " .. args) end)
"#;

/// A plugin with a hotkey (Ctrl+F5 runs its `/hk`, which says so) and a marker in the world.
const KEYS: &str = r#"
commands.add("hk", "run by a hotkey", function() print("hotkey") end)
ui.window({ id = "main", title = "Keys", ui.hotkey({ id = "go", command = "hk", key = "Ctrl+F5" }) })
markers.world:add({ position = { ns = 42.25, ew = 33.8 }, label = "Here" })
"#;

/// A plugin with a window holding a button (a click says so) and a HUD with a line, which opens
/// as the player opens the window.
const WINDOWED: &str = r#"
ui.window({ id = "main", title = "Windowed", ui.button({ id = "go", text = "Go" }) })
local hud = ui.hud({ id = "hud", anchor = "bottom_right", ui.label({ text = "On the HUD" }) })
on("ui.clicked", function(e) print("clicked " .. e.id) end)
on("ui.opened", function(e) hud:show() end)
"#;

/// A plugin that asks the player for a file as it loads, and says what it was given.
const PICKER: &str = r#"
task.spawn(function() print("file", pawait(files.import({ prompt = "a meta to run" }))) end)
"#;
const READS: &str = "[permissions]\n\"files.import\" = \"Reads a meta.\"\n";

/// A package of API 0.10, which has `bindings`.
fn package_at_0_10(id: &str, main: &str) -> Package {
    let mut p = package(id, main, "");
    let manifest = p.files.get_mut("plugin.toml").expect("a manifest");
    *manifest = String::from_utf8_lossy(manifest)
        .replace("api = \"0.6\"", "api = \"0.10\"")
        .into_bytes();
    p
}

fn package(id: &str, main: &str, extra: &str) -> Package {
    let manifest = format!(
        "id = \"{id}\"\nname = \"Test {id}\"\nversion = \"1.0.0\"\napi = \"0.6\"\ncontexts = [\"pregame\", \"world\"]\n{extra}"
    );
    Package {
        origin: id.to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.into_bytes()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// A desktop's plugin host over `packages`.
fn plugin_host(packages: Vec<Package>) -> PluginHost {
    use dereth_plugin_api::HostCapability as C;
    let mut config = HostConfig::new(
        "dereth-desktop",
        vec![
            C::Core,
            C::UiWindow,
            C::UiHud,
            C::OverlayWorld,
            C::MapClicks,
            C::RetailUi,
            C::Bindings,
        ],
    );
    config.limits.call_budget_ms = UNHURRIED_BUDGET_MS;
    let mut host = PluginHost::new(
        config,
        Box::new(dereth_plugin_lua::LuauEngine::dereth()),
        Box::new(dereth_plugin_host::StaticSource { packages }),
        Box::new(MemoryStorage::default()),
    );
    host.load_all();
    host
}

struct Client {
    app: CoreApp<NullHost>,
    shell: ClientShell<NullHost>,
    state: std::path::PathBuf,
}

impl Client {
    /// The client at the gameplay screen with a body in the world, every interface up and
    /// the modern one shown.
    fn new(tag: &str) -> Self {
        Self::in_world(tag, true)
    }

    /// The client at the gameplay screen with a body in the world, with the modern interface
    /// alone.
    fn modern(tag: &str) -> Self {
        Self::in_world(tag, false)
    }

    /// The client at the gameplay screen with a body in the world, the modern interface shown and,
    /// with `every_interface`, the classic and Horizon interfaces up beside it.
    fn in_world(tag: &str, every_interface: bool) -> Self {
        let state =
            std::env::temp_dir().join(format!("dereth-plugins-{tag}-{}", std::process::id()));
        let cfg = dereth_client_runtime::config::Config {
            headless: true,
            connect: false,
            sound: false,
            world: false,
            width: 800,
            height: 600,
            dat_dir: dereth_dat::testing::dat_dir(),
            preferences_file: state.join("prefs.ini"),
            ..Default::default()
        };
        let mut app = CoreApp::<NullHost>::bring_up_with_store(
            cfg,
            None,
            |_| Ok(dereth_client_runtime::app::Platform::headless(800, 600)),
            |_, _, _, _| {
                Ok(Box::new(
                    dereth_client_runtime::sim_present::SimPresentation::new(800, 600),
                ))
            },
        )
        .expect("real tables and a device-free presentation");
        let mut shell =
            ClientShell::with_window_events(app.window.raw_handle(), Default::default());
        app.start_shell(&mut shell).expect("real input and UI");
        for _ in 0..2 {
            assert!(app.frame(&mut shell));
        }
        shell
            .modern
            .ui
            .as_mut()
            .expect("UI")
            .queue(dereth_ui::framework::mode::GAME_PLAY);
        for _ in 0..6 {
            assert!(app.frame(&mut shell));
        }
        let mut c = Self { app, shell, state };
        if every_interface {
            c.install_horizon(dereth_horizon::options::StartScreen::Game);
            c.install_classic();
        }
        let files = std::sync::Arc::clone(c.app.probe().dat_store());
        let cfg = dereth_client_runtime::scene::SceneConfig {
            land_radius: 0,
            scenery_radius: 0,
            ..Default::default()
        };
        c.app
            .probe_mut()
            .load_world(&files, cfg)
            .expect("a world with the player's body");
        c.frame();
        c
    }

    /// The client connected to a stand-in server that has said nothing yet, every interface
    /// up (Horizon at its character list) and the modern one shown.
    fn connecting(tag: &str) -> (Self, Server) {
        let (mut c, server) = Self::connected(tag);
        c.install_horizon(dereth_horizon::options::StartScreen::Lobby);
        c.install_classic();
        c.frames(2);
        (c, server)
    }

    /// The client connected to a stand-in server that has said nothing yet, with the modern
    /// interface alone.
    fn connecting_modern(tag: &str) -> (Self, Server) {
        let (mut c, server) = Self::connected(tag);
        c.frames(2);
        (c, server)
    }

    /// The client connected to a stand-in server, its shell started, before its first frame.
    fn connected(tag: &str) -> (Self, Server) {
        let state =
            std::env::temp_dir().join(format!("dereth-plugins-{tag}-{}", std::process::id()));
        let cfg = dereth_client_runtime::config::Config {
            headless: true,
            connect: false,
            sound: false,
            world: false,
            width: 800,
            height: 600,
            dat_dir: dereth_dat::testing::dat_dir(),
            preferences_file: state.join("prefs.ini"),
            ..Default::default()
        };
        let mut app = CoreApp::<NullHost>::bring_up_with_store(
            cfg,
            None,
            |_| Ok(dereth_client_runtime::app::Platform::headless(800, 600)),
            |_, _, _, _| {
                Ok(Box::new(
                    dereth_client_runtime::sim_present::SimPresentation::new(800, 600),
                ))
            },
        )
        .expect("real tables and a device-free presentation");
        let server = Server::attach(&mut app);
        let mut shell =
            ClientShell::with_window_events(app.window.raw_handle(), Default::default());
        app.start_shell(&mut shell).expect("real input and UI");
        (Self { app, shell, state }, server)
    }

    fn install_horizon(&mut self, screen: dereth_horizon::options::StartScreen) {
        let mut ui = dereth_horizon::runtime::HorizonFrontEnd::new(
            std::sync::Arc::new(dereth_horizon::art::Art::empty()),
            dereth_horizon::options::HorizonOptions {
                screen,
                ..Default::default()
            },
            None,
        );
        ui.start(&mut self.app.ui_context());
        self.shell.horizon.ui = Some(ui);
    }

    fn install_classic(&mut self) {
        struct Fonts;
        impl dereth_classic_dat::fonts::FontSource for Fonts {
            fn rasterize(
                &self,
                _: &dereth_classic_dat::fonts::FontSpec,
            ) -> Result<dereth_classic_dat::fonts::FontAtlas, String> {
                Ok(Default::default())
            }
        }
        let portal = std::path::PathBuf::from(
            std::env::var_os("DERETH_CLASSIC_PORTAL").expect("classic portal"),
        );
        let art = std::sync::Arc::new(
            dereth_classic_ui::art::ClassicArt::new(
                dereth_classic_dat::ClassicPortal::open(&portal).unwrap(),
                &Fonts,
            )
            .unwrap(),
        );
        let mut ui = dereth_classic_ui::runtime::ClassicUi::new(
            dereth_classic_ui::resources::Resources::new(
                art,
                Err("World creation tables unavailable".into()),
                None,
            ),
            dereth_classic_ui::art::ClassicPaths {
                state: self.state.join("classic"),
            },
            dereth_classic_ui::panels::factory,
            (800, 600),
        );
        ui.start(&mut self.app.ui_context())
            .expect("the classic interface starts");
        self.shell.classic.ui = Some(ui);
    }

    fn install(&mut self, host: PluginHost) {
        self.app.install_frame_hook(Box::new(PluginHook { host }));
    }

    fn host(&mut self) -> &mut PluginHost {
        &mut self
            .app
            .frame_hook_mut()
            .and_then(|h| h.as_any_mut().downcast_mut::<PluginHook>())
            .expect("the plugin host")
            .host
    }

    fn console(&mut self, id: &str) -> Vec<String> {
        self.host().console(id).unwrap_or_default()
    }

    fn frame(&mut self) {
        assert!(self.app.frame(&mut self.shell));
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// The player opens plugin `id`'s main window from the plugin bar: a plugin's window opens
    /// only when the player asks.
    fn open(&mut self, id: &str) {
        self.host().toggle_window(id).expect("on the plugin bar");
        self.frames(2);
    }

    fn choose(&mut self, interface: Interface) {
        store::set_value(INTERFACE, PrefValue::Int(interface.value()));
        self.frames(2);
        assert_eq!(self.shell.shown_interface(), interface);
    }

    fn event(&mut self, event: HostEvent) {
        self.shell.queue_window_event(event);
    }

    fn key(&mut self, key: Key, pressed: bool) {
        self.event(HostEvent::KeyboardInput {
            key,
            pressed,
            text: None,
        });
    }

    /// Ctrl+F5, pressed and let go, one frame for each.
    fn ctrl_f5(&mut self) {
        self.key(CTRL, true);
        self.key(F5, true);
        self.frame();
        self.key(F5, false);
        self.key(CTRL, false);
        self.frames(2);
    }

    /// `key` pressed and let go, one frame for each.
    fn press(&mut self, key: Key) {
        self.key(key, true);
        self.frame();
        self.key(key, false);
        self.frames(2);
    }

    /// The player runs plugin `plugin`'s command `verb` from a control of the interface, a
    /// gesture.
    fn run(&mut self, plugin: &str, verb: &str) {
        self.host().run_command(plugin, verb).expect("claimed");
        self.frames(3);
    }

    /// What the chat has said of keys that could not be saved, oldest first.
    fn told_of_unsaved_keys(&self) -> Vec<String> {
        self.shell
            .classic
            .history()
            .map(|l| l.body.clone())
            .filter(|body| body.starts_with("Your keys can't be saved"))
            .collect()
    }

    /// The keys on `action` in the key map in use.
    fn keys_on(&self, action: &str) -> Vec<dereth_input::ControlChord> {
        let action = dereth_client_contract::actions::names::action_for_enum_name(action)
            .expect("an action");
        let input = self.shell.shared.input.as_ref().expect("the input");
        dereth_input::presentation::rows_of(action)
            .flat_map(|r| input.keys_for_action(action, r.map))
            .chain(input.keys_for_action(action, dereth_input::dereth::INPUT_MAP))
            .collect()
    }

    /// A press and a release of the left button at `(x, y)`.
    fn click(&mut self, (x, y): (f64, f64)) {
        self.event(HostEvent::CursorMoved { x, y });
        self.frame();
        for pressed in [true, false] {
            self.event(HostEvent::MouseInput {
                button: MouseButton::Left,
                pressed,
            });
            self.frame();
        }
    }

    /// How many marks the world was last given to draw.
    fn marks(&self) -> u64 {
        self.app
            .present
            .as_any()
            .downcast_ref::<dereth_client_runtime::sim_present::SimPresentation>()
            .expect("the device-free presentation")
            .device()
            .counts()
            .world_marks
    }

    /// How many filled triangles the world was last given to draw.
    fn fill_triangles(&self) -> u64 {
        self.app
            .present
            .as_any()
            .downcast_ref::<dereth_client_runtime::sim_present::SimPresentation>()
            .expect("the device-free presentation")
            .device()
            .counts()
            .world_fill_triangles
    }

    /// Where the plugin host's question is drawn under the shown interface: Horizon's own top
    /// tier under Horizon, the plugins' layer under the others.
    fn asking(&self) -> &dereth_plugin_ui::host::Asking {
        match self.shell.shown_interface() {
            Interface::Horizon => {
                &self
                    .shell
                    .horizon
                    .ui
                    .as_ref()
                    .expect("Horizon")
                    .ui
                    .windows
                    .plugins
                    .host
                    .asking
            }
            _ => &self.shell.plugins.layer.layer.host.asking,
        }
    }

    /// The id of the host's question the shown interface draws.
    fn question_shown(&self) -> Option<u64> {
        self.asking().id()
    }

    /// The interfaces not shown that still ask the host's question.
    fn questions_left_behind(&self) -> Vec<Interface> {
        let shown = self.shell.shown_interface();
        let mut left = Vec::new();
        if shown != Interface::Horizon
            && self
                .shell
                .horizon
                .ui
                .as_ref()
                .and_then(|u| u.host_question())
                .is_some()
        {
            left.push(Interface::Horizon);
        }
        if shown == Interface::Horizon && self.shell.plugins.layer.asking() {
            left.push(Interface::Modern);
        }
        left
    }

    /// The player's press on the first (`yes`) or the last button of the host's question under
    /// the interface shown.
    fn answer(&mut self, yes: bool) {
        let buttons = &self.asking().drawn.buttons;
        let r = if yes {
            buttons[0]
        } else {
            buttons[buttons.len() - 1]
        };
        self.click((f64::from(r.x + r.w / 2.0), f64::from(r.y + r.h / 2.0)));
        self.frames(3);
    }

    /// The controls the shown interface noted last frame for the pointer and the pad, with the
    /// panels they are in: the plugins' layer's under the modern and the classic interface,
    /// Horizon's own under Horizon.
    fn controls(
        &self,
    ) -> (
        Vec<dereth_ui_kit::nav::Target>,
        Vec<dereth_ui_kit::nav::Layer>,
    ) {
        let snap = match self.shell.shown_interface() {
            Interface::Horizon => {
                &self
                    .shell
                    .horizon
                    .ui
                    .as_ref()
                    .expect("Horizon")
                    .frame_input
                    .nav
                    .last
            }
            _ => &self.shell.plugins.layer.input.nav.last,
        };
        (snap.targets.clone(), snap.layers.clone())
    }

    /// Where the plugin window's button is: the control in the window's panel.
    fn plugin_button(&self) -> dereth_ui_kit::draw::Rect {
        let (targets, layers) = self.controls();
        let at = 1 + layers
            .iter()
            .position(|l| l.name == "Windowed" || l.name.starts_with("Plugin"))
            .expect("the plugin's window is drawn");
        targets
            .iter()
            .find(|t| t.layer == at)
            .map(|t| t.rect)
            .expect("its button is noted")
    }

    fn finish(self) {
        let Self {
            app,
            mut shell,
            state,
        } = self;
        app.shutdown(&mut shell);
        let _ = std::fs::remove_dir_all(&state);
    }
}

/// A plugin's batch of world drawing reaches the world as filled triangles under every interface: a
/// line's band, a ring's band and wall in 32 segments, and a triangle as given; nil draws none.
///
/// Behaviour: plugins.overlay.a-plugins-batch-is-drawn-in-the-world-under-every-interface
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_plugins_batch_is_drawn_in_the_world_as_filled_triangles_under_every_interface() {
    const BATCH: &str = r##"
draw.batch({
	lines = { { from = { ns = 42.25, ew = 33.8 }, to = { ns = 42.26, ew = 33.8 }, color = 0x80FFD700 } },
	rings = { { at = { ns = 42.25, ew = 33.81 }, radius = 2, height = 1, color = "#FF0000" } },
	triangles = { { points = { { ns = 42.25, ew = 33.8 }, { ns = 42.25, ew = 33.802 }, { ns = 42.252, ew = 33.8 } }, color = "#4000FF00" } },
})
commands.add("none", "draw none", function() draw.batch(nil) end)
ui.window({ id = "main", title = "Batch", ui.hotkey({ id = "go", command = "none", key = "Ctrl+F5" }) })
"##;
    let mut c = Client::new("batch");
    c.install(plugin_host(vec![package(
        "test.batch",
        BATCH,
        "[capabilities]\nrequired = [\"overlay.world\"]\n",
    )]));
    c.frames(3);
    for interface in [Interface::Horizon, Interface::Classic, Interface::Modern] {
        c.choose(interface);
        assert_eq!(
            c.fill_triangles(),
            2 + 32 * 4 + 1,
            "{interface:?}: the line's band, the ring's band and wall, and the triangle"
        );
    }
    c.ctrl_f5();
    c.frames(2);
    assert_eq!(c.fill_triangles(), 0, "nil draws none");
    c.finish();
}

/// A plugin that says, on its command, whether the door stands open.
const DOOR_READER: &str = r#"
commands.add("door", "is the door open", function()
	local o = game.world:get(0x70001801)
	print("open", o and o.open)
end)
"#;

/// Behaviour: plugins.host.a-door-is-open-or-shut-as-the-clients-own-body-of-it-is
/// A door the server opens and closes by its motion alone, as the retail servers and Empyrean do,
/// is open to a plugin once the client's animation of it has made its body ethereal, and shut again
/// once the close has made it solid; the server's description of it says solid throughout.
///
/// Falsified by a read of the server's description alone: the door reads shut while it stands
/// open.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_door_the_server_opens_by_its_motion_is_open_to_a_plugin_while_its_body_is() {
    use dereth_client_net::client_session::SessionEvent;
    use dereth_primitives::{LocalTime, ObjectId};
    use dereth_protocol::movement::{
        InterpretedMotionState, MovementBody, MovementBuffer, MovementSetObjectMovement,
    };
    use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
    use dereth_protocol::types::physicsdesc;
    use dereth_protocol::Opcode;
    const DOOR: ObjectId = ObjectId(0x7000_1801);
    /// The physics state's bit for a body everything passes through.
    const ETHEREAL: u32 = 0x4;
    /// The most frames the door's animation is given to open or close it: ten seconds.
    const FRAMES: usize = 300;

    let mut c = Client::modern("door");
    let mut doors = package("test.doors", DOOR_READER, "");
    let manifest = doors.files.get_mut("plugin.toml").expect("a manifest");
    *manifest = String::from_utf8_lossy(manifest)
        .replace("api = \"0.6\"", "api = \"0.16\"")
        .into_bytes();
    c.install(plugin_host(vec![doors]));
    c.frames(3);

    let at = c
        .app
        .world_state()
        .and_then(|w| w.character.as_ref())
        .map(dereth_client_runtime::character::Character::position)
        .expect("the player's body");
    let apply = |c: &mut Client, opcode: Opcode, body: Vec<u8>| {
        let now = LocalTime(c.app.clock().local_time);
        c.app
            .probe_mut()
            .objects_mut()
            .apply_event(&SessionEvent::WorldObject { opcode, body }, now);
    };
    // A door ten metres from the body, shut: the Training Academy's door as a recorded session
    // describes it.
    let mut create = ObjectCreatePayload {
        id: DOOR,
        ..ObjectCreatePayload::default()
    };
    create.physicsdesc.bitfield |=
        physicsdesc::flags::SETUP | physicsdesc::flags::MTABLE | physicsdesc::flags::POSITION;
    create.physicsdesc.setup_id = Some(0x0200_05DA);
    create.physicsdesc.mtable_id = Some(0x0900_0086);
    create.physicsdesc.state = 0x0001_0018;
    create.physicsdesc.position = Some(dereth_protocol::types::PositionWire {
        objcell_id: at.cell.0,
        frame: dereth_protocol::types::Frame {
            origin: dereth_protocol::types::Vec3 {
                x: at.frame.origin.x + 10.0,
                y: at.frame.origin.y,
                z: at.frame.origin.z,
            },
            orientation: dereth_protocol::types::Quat::default(),
        },
    });
    create.physicsdesc.timestamps.instance = 1;
    create.wdesc.name = "Door".to_owned();
    create.wdesc.bitfield = 0x0000_1000;
    let body = dereth_protocol::write_body(&ItemCreateObject(create)).expect("the create encodes");
    apply(&mut c, Opcode::ITEM_CREATE_OBJECT, body);
    c.frames(3);

    let body_open = |c: &Client| {
        let ch = c.app.world_state()?.character.as_ref()?;
        let h = ch.world.by_object_id(DOOR)?;
        ch.world.get(h).map(|o| o.state.is_ethereal())
    };
    let server_says_open = |c: &Client| {
        c.app
            .objects()
            .physics_state(DOOR)
            .map(|s| s & ETHEREAL != 0)
    };
    let read = |c: &mut Client| {
        c.run("test.doors", "door");
        c.console("test.doors").last().cloned().unwrap_or_default()
    };
    assert_eq!(body_open(&c), Some(false), "the door's body stands shut");
    assert_eq!(read(&mut c), "open\tfalse");

    // The server's motion for the door, as it opens and closes one: no state of its own.
    let mut stamp = 0u16;
    let mut motion = |c: &mut Client, command: dereth_animation::MotionCommand| {
        stamp += 1;
        let p = c.app.objects().presence(DOOR).expect("the door");
        let movement = MovementSetObjectMovement::encode_movement(&MovementBuffer {
            movement_timestamp: p.movement_ts.wrapping_add(stamp),
            server_control_timestamp: p.server_control_ts.wrapping_add(stamp),
            autonomous: false,
            body: MovementBody {
                current_style: 61, // NonCombat in the retail command_ids table.
                interpreted: Some(InterpretedMotionState {
                    current_style: Some(61),
                    forward_command: command.to_index(),
                    ..InterpretedMotionState::default()
                }),
                ..MovementBody::default()
            },
        })
        .expect("the movement encodes");
        let m = MovementSetObjectMovement {
            id: DOOR,
            instance_sequence: p.instance,
            movement,
        };
        let body = dereth_protocol::write_body(&m).expect("the motion encodes");
        apply(c, Opcode::MOVEMENT_SET_OBJECT_MOVEMENT, body);
    };
    let until = |c: &mut Client, open: bool| {
        for _ in 0..FRAMES {
            if body_open(c) == Some(open) {
                return;
            }
            c.frame();
        }
        panic!("the door's body never came to open = {open}");
    };

    motion(&mut c, dereth_animation::MotionCommand::ON);
    until(&mut c, true);
    assert_eq!(server_says_open(&c), Some(false), "the server said nothing");
    assert_eq!(read(&mut c), "open\ttrue", "open as its body is");

    motion(&mut c, dereth_animation::MotionCommand::OFF);
    until(&mut c, false);
    assert_eq!(read(&mut c), "open\tfalse", "shut as its body is");
    c.finish();
}

/// Behaviour: plugins.interfaces.a-plugins-hotkey-and-marks-work-under-every-interface
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_plugins_hotkey_runs_its_command_and_its_mark_is_drawn_in_the_world_under_every_interface() {
    let mut c = Client::new("keys");
    c.install(plugin_host(vec![package("test.keys", KEYS, "")]));
    c.frames(3);
    for interface in [Interface::Horizon, Interface::Classic, Interface::Modern] {
        c.choose(interface);
        assert_eq!(
            c.marks(),
            1,
            "{interface:?}: the plugin's marker is drawn in the world"
        );
        let before = c.console("test.keys").len();
        c.ctrl_f5();
        assert_eq!(
            c.console("test.keys")[before..],
            ["hotkey"],
            "{interface:?}: Ctrl+F5 ran the plugin's command once"
        );
    }
    c.finish();
}

/// Behaviour: plugins.interfaces.a-plugins-hotkey-and-marks-work-under-every-interface
/// Control and Shift held as the window loses the focus are held no more when it comes back, though
/// their release went to another window: no interface follows them as held, and F5 alone is not a
/// plugin's Ctrl+F5.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn keys_let_go_in_another_window_are_not_held_when_the_player_comes_back() {
    const SHIFT: Key = Key::new(0x10, 0x2A);
    let mut c = Client::new("focus-keys");
    c.install(plugin_host(vec![package("test.keys", KEYS, "")]));
    c.frames(3);
    for interface in [Interface::Horizon, Interface::Classic, Interface::Modern] {
        c.choose(interface);
        for key in [SHIFT, CTRL] {
            c.key(key, true);
            c.frame();
            c.event(HostEvent::Focused(false));
            c.frame();
            c.event(HostEvent::Focused(true));
            c.frame();
        }
        c.press(F5);
        assert_eq!(
            c.console("test.keys"),
            Vec::<String>::new(),
            "{interface:?}: no Control is held with F5"
        );
        let layer = &c.shell.plugins.layer.input;
        assert!(
            !layer.ctrl && !layer.shift,
            "{interface:?}: the plugins' windows"
        );
        if interface == Interface::Horizon {
            let ui = c.shell.horizon.ui.as_ref().expect("shown");
            assert!(!ui.frame_input.ctrl && !ui.frame_input.shift);
        }
    }
    c.finish();
}

/// Beside the host's question a plugin's marks in the world are still drawn.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn beside_the_hosts_question_a_plugins_marks_in_the_world_are_still_drawn() {
    let mut c = Client::new("beside");
    c.install(plugin_host(vec![
        package("test.keys", KEYS, ""),
        package("test.picker", PICKER, READS),
    ]));
    c.frames(4);
    let q = c.host().question().expect("test.picker's file");
    assert_eq!(c.marks(), 1, "the mark beside the question");
    c.host().answer_question(q.id, false).expect("answered");
    c.frames(3);
    assert_eq!(c.marks(), 1, "and after it");
    c.finish();
}

/// A plugin with a window holding a button (a press says so), and a command after which it opens
/// a second window of its own accord, a moment later.
const PADDED: &str = r#"
ui.window({ id = "main", title = "Padded", ui.button({ id = "go", text = "Go" }) })
on("ui.clicked", function(e) print("clicked " .. e.id) end)
commands.add("later", "opens a window later", function()
    task.after(50, function()
        ui.window({ id = "later", title = "Later", ui.button({ id = "late", text = "Late" }) })
    end)
end)
"#;

impl Client {
    /// The pad's `buttons` pressed for a frame, then let go for two.
    fn pad(&mut self, buttons: &[dereth_input::pad::PadButton]) {
        let mut state = dereth_input::pad::PadState::default();
        for b in buttons {
            state.set(*b, true);
        }
        self.shell.shared.scripted_pad = Some(state);
        self.frame();
        self.shell.shared.scripted_pad = Some(dereth_input::pad::PadState::default());
        self.frames(2);
    }

    fn window_open(&mut self, window: &str) -> bool {
        self.host()
            .window("test.padded", window)
            .is_some_and(|w| w.open)
    }
}

/// Under the modern and the classic interface, which take no pad themselves, the pad drives the
/// plugins' layer: the d-pad brings a focus to the plugin's window, A presses its button, a
/// window the plugin then declares of its own accord stays closed and does not take the focus,
/// and B closes the window the focus is in.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_modern_and_classic_the_pad_moves_a_focus_on_the_plugins_layer_presses_and_closes() {
    use dereth_input::pad::PadButton as B;
    for interface in [Interface::Modern, Interface::Classic] {
        let mut c = Client::new(&format!("pad-{interface:?}"));
        c.install(plugin_host(vec![package("test.padded", PADDED, "")]));
        c.frames(3);
        c.choose(interface);
        c.frames(2);
        assert_eq!(
            c.shell.plugins.layer.pad_focus(),
            None,
            "{interface:?}: no focus before the pad is used, nor any window open"
        );
        c.open("test.padded");
        c.pad(&[B::DPadDown]);
        let focus = c
            .shell
            .plugins
            .layer
            .pad_focus()
            .expect("the d-pad brings the focus in");
        let window = c
            .shell
            .plugins
            .layer
            .layer
            .ui
            .rect_of("test.padded", "main")
            .expect("the window is drawn");
        assert!(
            window.contains(focus.x + 1.0, focus.y + 1.0),
            "{interface:?}: in the plugin's window"
        );
        c.pad(&[B::South]);
        assert_eq!(
            c.console("test.padded").last().map(String::as_str),
            Some("clicked go"),
            "{interface:?}: A presses the button in focus"
        );
        c.host()
            .run_command("test.padded", "later")
            .expect("the plugin's command");
        c.frames(3);
        assert!(
            !c.window_open("later"),
            "{interface:?}: the second window, declared of the plugin's own accord, stays closed"
        );
        assert_eq!(
            c.shell.plugins.layer.pad_focus(),
            Some(focus),
            "{interface:?}: and does not take the focus"
        );
        c.pad(&[B::East]);
        assert!(
            !c.window_open("main"),
            "{interface:?}: B closes the window the focus is in"
        );
        // With no window open, the d-pad brings the focus to the plugin bar, and A there opens the
        // plugin's main window, which, opened by the pad, takes the focus.
        let bar = c.shell.plugins.layer.layer.bar_rect().expect("the bar");
        let on_bar = |c: &Client| {
            c.shell
                .plugins
                .layer
                .pad_focus()
                .is_some_and(|f| bar.contains(f.x + 1.0, f.y + 1.0))
        };
        c.pad(&[B::DPadDown]);
        for _ in 0..3 {
            if on_bar(&c) {
                break;
            }
            c.pad(&[B::Back]);
        }
        assert!(
            on_bar(&c),
            "{interface:?}: the d-pad brings the focus to the bar"
        );
        c.pad(&[B::South]);
        assert!(
            c.window_open("main"),
            "{interface:?}: A on the bar opens it"
        );
        let window = c
            .shell
            .plugins
            .layer
            .layer
            .ui
            .rect_of("test.padded", "main")
            .expect("the window is drawn");
        let focus = c.shell.plugins.layer.pad_focus().expect("a focus");
        assert!(
            window.contains(focus.x + 1.0, focus.y + 1.0),
            "{interface:?}: and the focus goes into the window the pad opened"
        );
        c.finish();
    }
}

/// The game's panels a plugin hides or moves reach the fixed panels and the classic interface
/// (hidden there, their panels docked) and Horizon (hidden and moved there), as each has them.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_plugins_hidden_and_moved_panels_reach_every_interface() {
    let mut c = Client::new("retail-ui");
    c.install(plugin_host(vec![package(
        "test.panels",
        "retail_ui.hide('chat') retail_ui.move('radar', 100, 200)",
        "[permissions]
\"retail_ui\" = \"Tidies the screen.\"
",
    )]));
    c.frames(3);
    c.choose(Interface::Fixed);
    c.frames(2);
    {
        use dereth_ui_screens::screens::gameplay::window;
        let shell = c.shell.modern.ui.as_ref().expect("UI");
        let root = shell.flow.current().expect("a screen").roots()[0];
        let find = |id| shell.ui.get_child_recursive(root, id).expect("a frame");
        assert!(!shell.ui.is_visible(find(window::MAIN_CHAT)));
        let radar = shell.ui.screen_box(find(window::RADAR));
        assert_eq!(
            (radar.x1 + 1, radar.y0),
            (shell.ui.screen_box(root).x1 + 1, 28),
            "the radar stays in the corner of the view"
        );
    }
    c.choose(Interface::Classic);
    c.frames(2);
    let classic = &c.shell.classic.ui.as_ref().expect("Classic").classic;
    assert_eq!(
        classic.retail_hidden.iter().collect::<Vec<_>>(),
        ["chat"],
        "the classic chat hidden; the radar, docked, is not moved"
    );
    c.choose(Interface::Horizon);
    c.frames(2);
    let ui = &c.shell.horizon.ui.as_ref().expect("Horizon").ui;
    assert!(
        ui.hud.retail_hidden.contains("chat"),
        "Horizon's log window"
    );
    assert_eq!(ui.hud.layout.pinned.get("minimap"), Some(&(100.0, 200.0)));
    c.finish();
}

/// A plugin opens and closes one of the game's pages, after the player's command, under every
/// interface, each with its own window for it (the modern interface's, the panel its toggle key opens),
/// and reads whether it is open.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_plugins_page_opens_and_closes_under_every_interface() {
    const PAGES: &str = r#"
commands.add("open", "open the spellbook", function() print("open", retail_ui.open("spellbook")) end)
commands.add("close", "close the spellbook", function() print("close", retail_ui.close("spellbook")) end)
commands.add("ask", "is it open", function() print("open?", retail_ui.pages().spellbook) end)
"#;
    for interface in [Interface::Classic, Interface::Horizon, Interface::Modern] {
        let mut c = Client::new("pages");
        c.choose(interface);
        c.install(plugin_host(vec![package(
            "test.pages",
            PAGES,
            "[permissions]
\"retail_ui\" = \"Opens your spellbook.\"
",
        )]));
        c.frames(3);
        let shown = |c: &Client| -> Option<bool> {
            let pages = match interface {
                Interface::Classic => c.shell.classic.ui.as_ref().expect("Classic").retail_pages(),
                Interface::Horizon => c.shell.horizon.ui.as_ref().expect("Horizon").retail_pages(),
                _ => super::plugins::modern_pages(&c.shell.modern.ui.as_ref().expect("modern").ui),
            };
            pages
                .into_iter()
                .find(|(p, _)| p == "spellbook")
                .map(|(_, open)| open)
        };
        for verb in ["ask", "open"] {
            c.host()
                .run_command("test.pages", verb)
                .expect("its command");
            c.frames(3);
        }
        c.host()
            .run_command("test.pages", "ask")
            .expect("its command");
        c.frames(3);
        assert_eq!(
            shown(&c),
            Some(true),
            "{interface:?}: the spellbook is open"
        );
        c.host()
            .run_command("test.pages", "close")
            .expect("its command");
        c.frames(3);
        c.host()
            .run_command("test.pages", "ask")
            .expect("its command");
        c.frames(3);
        assert_eq!(shown(&c), Some(false), "{interface:?}: and closed");
        assert_eq!(
            c.console("test.pages"),
            [
                "open?\tfalse",
                "open\ttrue",
                "open?\ttrue",
                "close\ttrue",
                "open?\tfalse"
            ],
            "{interface:?}"
        );
        c.finish();
    }
}

/// The fellowship page opens and closes after the player's command under the classic and the modern
/// interface, each with its own panel for it; Horizon has none, so it lists no fellowship page and
/// answers false.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn the_fellowship_page_opens_and_closes_under_the_interfaces_that_have_one() {
    const PAGES: &str = r#"
commands.add("open", "open the fellowship page", function() print("open", retail_ui.open("fellowship")) end)
commands.add("close", "close it", function() print("close", retail_ui.close("fellowship")) end)
commands.add("ask", "is it open", function() print("open?", retail_ui.pages().fellowship) end)
"#;
    for interface in [Interface::Classic, Interface::Modern, Interface::Horizon] {
        let mut c = Client::new("fellowship");
        c.choose(interface);
        c.install(plugin_host(vec![package(
            "test.fellowship",
            PAGES,
            "[permissions]\n\"retail_ui\" = \"Opens your fellowship.\"\n",
        )]));
        c.frames(3);
        for verb in ["ask", "open", "ask", "close", "ask"] {
            c.host()
                .run_command("test.fellowship", verb)
                .expect("its command");
            c.frames(3);
        }
        let want: &[&str] = match interface {
            Interface::Horizon => &[
                "open?\tnil",
                "open\tfalse",
                "open?\tnil",
                "close\tfalse",
                "open?\tnil",
            ],
            _ => &[
                "open?\tfalse",
                "open\ttrue",
                "open?\ttrue",
                "close\ttrue",
                "open?\tfalse",
            ],
        };
        assert_eq!(c.console("test.fellowship"), want, "{interface:?}");
        c.finish();
    }
}

/// Under Horizon the plugins' commands are handed to the interface for its cross hotbars, and one
/// run from a slot reaches its plugin as the player's own.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_horizon_a_plugins_command_is_offered_to_the_cross_hotbars_and_one_run_from_a_slot_reaches_it(
) {
    let mut c = Client::new("slots");
    c.install(plugin_host(vec![package("test.keys", KEYS, "")]));
    c.frames(3);
    c.choose(Interface::Horizon);
    fn seat(c: &mut Client) -> &mut dereth_horizon::ui::plugins::PluginSeat {
        &mut c
            .shell
            .horizon
            .ui
            .as_mut()
            .expect("Horizon")
            .ui
            .windows
            .plugins
    }
    let offered: Vec<(String, String)> = seat(&mut c)
        .frame
        .commands
        .iter()
        .map(|e| (e.plugin.clone(), e.verb.clone()))
        .collect();
    assert_eq!(offered, [("test.keys".to_owned(), "hk".to_owned())]);
    let before = c.console("test.keys").len();
    seat(&mut c).push_input(dereth_plugin_ui::Input::Command {
        plugin: "test.keys".into(),
        verb: "hk".into(),
    });
    c.frames(3);
    assert_eq!(c.console("test.keys")[before..], ["hotkey"], "it ran once");
    c.finish();
}

/// Behaviour: plugins.files.every-interface-asks-for-a-file-in-a-dialog-of-its-own
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_every_interface_a_plugins_file_is_asked_for_in_a_dialog_its_buttons_and_escape_answer() {
    for interface in Interface::ALL {
        let mut c = Client::new("ask");
        c.choose(interface);
        c.install(plugin_host(vec![
            package("test.first", PICKER, READS),
            package("test.second", PICKER, READS),
        ]));
        c.frames(4);
        let first = c.host().question().expect("the host asks");
        assert_eq!(first.asker, "Test test.first 1.0.0 (test.first)");
        assert_eq!(
            c.question_shown(),
            Some(first.id),
            "{interface:?}: the question is drawn"
        );
        c.answer(true);
        assert_eq!(
            c.question_shown(),
            Some(first.id),
            "{interface:?}: with no file to give, Give it answers nothing"
        );
        c.answer(false);
        assert_eq!(
            c.console("test.first"),
            ["file\tfalse\trefused"],
            "{interface:?}: refused"
        );
        c.frames(2);
        let second = c.host().question().expect("the next plugin's question");
        assert_ne!(second.id, first.id);
        assert_eq!(c.question_shown(), Some(second.id), "{interface:?}");
        // Escape refuses it.
        c.key(ESCAPE, true);
        c.key(ESCAPE, false);
        c.frames(3);
        assert_eq!(
            c.console("test.second"),
            ["file\tfalse\trefused"],
            "{interface:?}: refused by Escape"
        );
        assert_eq!(c.host().question(), None);
        assert_eq!(
            c.question_shown(),
            None,
            "{interface:?}: the question is gone"
        );
        c.finish();
    }
}

/// Behaviour: plugins.interfaces.switching-interfaces-leaves-no-plugin-surface-behind
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn switching_interfaces_with_plugins_loaded_leaves_nothing_of_the_last_interface_behind() {
    let mut c = Client::new("switch");
    c.install(plugin_host(vec![
        package("test.keys", KEYS, ""),
        package("test.picker", PICKER, READS),
    ]));
    c.frames(4);
    // Under the modern interface the host's question is up, in the plugins' layer.
    assert!(c.shell.plugins.layer.asking());
    // Ctrl goes down here and comes up under Horizon: it is not held when Modern comes back.
    c.key(CTRL, true);
    c.frame();
    for interface in [
        Interface::Horizon,
        Interface::Classic,
        Interface::Horizon,
        Interface::Modern,
        Interface::Classic,
    ] {
        c.choose(interface);
        if interface == Interface::Horizon {
            c.key(CTRL, false);
            c.frame();
        }
        assert_eq!(
            c.questions_left_behind(),
            Vec::<Interface>::new(),
            "{interface:?}: no other interface still asks"
        );
        assert_eq!(c.marks(), 1, "{interface:?}: the mark beside the question");
        assert!(c.question_shown().is_some(), "{interface:?}: it asks");
    }
    // Answered in Classic, it is asked nowhere.
    c.answer(false);
    assert_eq!(c.console("test.picker"), ["file\tfalse\trefused"]);
    for interface in [Interface::Horizon, Interface::Modern] {
        c.choose(interface);
        assert_eq!(c.question_shown(), None, "{interface:?}");
        assert_eq!(c.questions_left_behind(), Vec::<Interface>::new());
        assert!(!c.shell.plugins.layer.asking(), "{interface:?}");
    }
    // F5 alone under Modern is no Ctrl+F5: the Ctrl let go under Horizon was followed.
    c.key(F5, true);
    c.key(F5, false);
    c.frames(2);
    assert!(
        !c.console("test.keys").iter().any(|l| l == "hotkey"),
        "{:?}",
        c.console("test.keys")
    );
    c.finish();
}

/// Under the classic interface the host's question stands over the interface's own modal box: a
/// press on the question's button answers it with the box still up.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_classic_the_hosts_question_stands_over_the_interfaces_modal_box() {
    let mut c = Client::new("modal");
    c.choose(Interface::Classic);
    c.install(plugin_host(vec![package("test.picker", PICKER, READS)]));
    c.frames(4);
    assert!(c.shell.plugins.layer.asking(), "the host's question is up");
    let ui = c.shell.classic.ui.as_mut().expect("classic");
    ui.desktop.show_dialog(
        "box".into(),
        "A box of the interface's own".into(),
        vec![],
        vec![],
    );
    c.frames(2);
    let ui = c.shell.classic.ui.as_ref().expect("classic");
    assert!(ui.modal_up(), "the interface's modal box is up");
    c.answer(false);
    assert!(c.host().question().is_none(), "the question is answered");
    assert_eq!(c.console("test.picker"), ["file\tfalse\trefused"]);
    c.finish();
}

/// A window's tree changing faster than 30 times a second is shown afresh at most that often, the
/// latest change each time; a window opened or closed is shown at once.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_windows_changes_are_shown_at_most_thirty_times_a_second() {
    use dereth_plugin_host::UiInput;
    let mut c = Client::new("coalesce");
    c.install(plugin_host(vec![package(
        "test.toggled",
        r#"ui.window({ id = "main", title = "Toggled", ui.toggle({ id = "t", text = "On" }) })"#,
        "",
    )]));
    c.frames(3);
    c.open("test.toggled");
    let mut cache = super::plugins::ViewCache::default();
    let seen = |views: Vec<dereth_plugin_ui::WindowView>| {
        views
            .iter()
            .find(|v| v.window == "main")
            .map(|v| (v.revision, v.open))
            .expect("the window")
    };
    let (first, _) = seen(cache.refresh(c.host(), 10.0));
    let flip = |c: &mut Client, on: bool| {
        c.host()
            .ui_input(
                "test.toggled",
                "main",
                UiInput::Change {
                    node: "t".into(),
                    value: dereth_plugin_api::Value::Bool(on),
                },
            )
            .expect("a change");
    };
    flip(&mut c, true);
    assert_eq!(
        seen(cache.refresh(c.host(), 10.01)),
        (first, true),
        "a hundredth of a second on, the tree shown is the last"
    );
    flip(&mut c, false);
    assert_eq!(
        seen(cache.refresh(c.host(), 10.04)),
        (first + 2, true),
        "a thirtieth on, the latest"
    );
    flip(&mut c, true);
    c.host().toggle_window("test.toggled").expect("closed");
    assert_eq!(
        seen(cache.refresh(c.host(), 10.05)),
        (first + 4, false),
        "closed: shown at once"
    );
    c.finish();
}

/// A plugin with a HUD at each of the screen's corners, edges and middle, each holding a button
/// named for its place; a click says which, and `/huds` shows them all.
const OVER: &str = r#"
local huds = {}
for _, at in ipairs({ "top_left", "top", "top_right", "left", "center", "right", "bottom_left", "bottom", "bottom_right" }) do
  table.insert(huds, ui.hud({ id = "hud_" .. at, anchor = at, ui.button({ id = at, text = at, width = 12 }) }))
end
on("ui.clicked", function(e) print("clicked " .. e.id) end)
commands.add("huds", "shows the HUDs", function() for _, h in ipairs(huds) do h:show() end end)
"#;

/// A plugin with a main window it keeps closed: the plugin bar has a button to open it.
const BARRED: &str = r#"
local w = ui.window({ id = "main", title = "Barred", ui.label({ text = "Behind the bar" }) })
w:close()
"#;

/// Under the modern and the classic interface a click on one of the game's own panels or controls
/// is the game's even with a plugin's HUD drawn over it, and a click on a HUD's button where the
/// game has none reaches the plugin; the plugin bar, the client's own, stands over the game's
/// panels and takes the click there.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_click_on_the_games_panels_is_the_games_with_a_plugins_hud_over_them() {
    let mut c = Client::new("over");
    c.install(plugin_host(vec![
        package("test.over", OVER, ""),
        package("test.bar", BARRED, ""),
    ]));
    // The bar where the classic interface's screen has its controls.
    c.host().remember(
        "bar",
        dereth_plugin_api::Value::map()
            .with("x", 400_i64)
            .with("y", 400_i64),
    );
    c.frames(3);
    c.host()
        .run_command("test.over", "huds")
        .expect("the command");
    c.frames(2);
    for interface in [Interface::Modern, Interface::Classic] {
        c.choose(interface);
        c.frames(2);
        let huds: Vec<dereth_ui_kit::draw::Rect> = [
            "top_left",
            "top",
            "top_right",
            "left",
            "center",
            "right",
            "bottom_left",
            "bottom",
            "bottom_right",
        ]
        .iter()
        .filter_map(|at| {
            c.shell
                .plugins
                .layer
                .layer
                .ui
                .rect_of("test.over", &format!("hud_{at}"))
        })
        .collect();
        assert_eq!(huds.len(), 9, "{interface:?}: a button on each HUD");
        // What is under a place: one of the game's own panels or controls (`Some(true)`: under
        // the modern interface its chat window, toolbar, radar or vitals, under the classic one
        // any of its panels or controls), or nothing of the game's (`Some(false)`: the world
        // under the modern interface).
        let game_at = |c: &Client, (x, y): (f32, f32)| match interface {
            Interface::Classic => Some(
                c.shell
                    .classic
                    .ui
                    .as_ref()
                    .expect("classic")
                    .game_control_at(
                        dereth_primitives::num::to_i32(x),
                        dereth_primitives::num::to_i32(y),
                    ),
            ),
            _ => {
                let ui = &c.shell.modern.ui.as_ref().expect("UI").ui;
                let hit = ui.hit_test_screen(
                    dereth_primitives::num::to_i32(x),
                    dereth_primitives::num::to_i32(y),
                );
                let mut at = hit;
                let mut ids = Vec::new();
                while let Some(h) = at {
                    ids.push(ui.node(h).map_or(0, |n| n.element_id().0));
                    at = ui.parent(h);
                }
                if [0x1000_0601, 0x1000_0611, 0x1000_06D2, 0x1000_05FA]
                    .iter()
                    .any(|id| ids.contains(id))
                {
                    Some(true)
                } else if ids.first() == Some(&0x1000_049A) {
                    Some(false)
                } else {
                    None
                }
            }
        };
        let centres: Vec<(f32, f32)> = huds
            .iter()
            .map(|r| (r.x + r.w / 2.0, r.y + r.h / 2.0))
            .collect();
        let over_game = *centres
            .iter()
            .find(|p| game_at(&c, **p) == Some(true))
            .expect("a HUD over one of the game's controls");
        let over_nothing = *centres
            .iter()
            .find(|p| game_at(&c, **p) == Some(false))
            .expect("a HUD where the game has none");
        let before = c.console("test.over").len();
        c.click((f64::from(over_game.0), f64::from(over_game.1)));
        c.frames(2);
        assert_eq!(
            c.console("test.over")[before..],
            [] as [String; 0],
            "{interface:?}: the click over the game's control is the game's"
        );
        c.click((f64::from(over_nothing.0), f64::from(over_nothing.1)));
        c.frames(2);
        let heard = c.console("test.over")[before..].to_vec();
        assert!(
            heard.len() == 1 && heard[0].starts_with("clicked "),
            "{interface:?}: the click where the game has nothing is the plugin's: {heard:?}"
        );
        let bar = c
            .shell
            .plugins
            .layer
            .layer
            .bar_rect()
            .expect("the plugin bar");
        // The plugin's button, short of the grip at the bar's right end.
        let button = (bar.right() - 20.0, bar.y + bar.h / 2.0);
        if interface == Interface::Classic {
            assert_eq!(
                game_at(&c, button),
                Some(true),
                "the bar over one of the screen's controls"
            );
        }
        c.click((f64::from(button.0), f64::from(button.1)));
        c.frames(2);
        let open = |c: &mut Client| c.host().window("test.bar", "main").is_some_and(|w| w.open);
        assert!(
            open(&mut c),
            "{interface:?}: the bar's button opened the window"
        );
        c.host().toggle_window("test.bar").expect("closed again");
        c.frames(2);
        assert!(!open(&mut c));
    }
    c.finish();
}

/// Behaviour: plugins.interfaces.a-plugins-windows-and-huds-are-drawn-under-every-interface
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_plugins_window_and_hud_are_drawn_under_every_interface_and_a_click_on_its_button_reaches_it() {
    let mut c = Client::new("windows");
    c.install(plugin_host(vec![package("test.win", WINDOWED, "")]));
    c.frames(3);
    c.open("test.win");
    for interface in [
        Interface::Modern,
        Interface::Classic,
        Interface::Horizon,
        Interface::Modern,
    ] {
        c.choose(interface);
        c.frames(2);
        match interface {
            Interface::Horizon => {
                let ui = &c.shell.horizon.ui.as_ref().expect("Horizon").ui;
                assert!(
                    ui.windows
                        .is_open(dereth_horizon::ui::panels::WindowId::Plugin(0)),
                    "Horizon seats the window among its own"
                );
                assert!(
                    ui.windows
                        .plugins
                        .frame
                        .views
                        .iter()
                        .any(|v| v.window == "main" && v.by_player),
                    "opened by the player from the plugin bar"
                );
                assert!(
                    !ui.windows.plugins.hits.is_empty(),
                    "and the HUD and the bar among its HUD's elements"
                );
            }
            _ => {
                let drawn = c.shell.plugins.layer.layer.drawn();
                assert_eq!(drawn.windows.len(), 1, "{interface:?}: the window is drawn");
                assert!(
                    !c.shell.plugins.layer.slices.under.is_empty(),
                    "{interface:?}: the HUD and the bar are drawn"
                );
            }
        }
        let go = c.plugin_button();
        let before = c.console("test.win").len();
        c.click((f64::from(go.x + go.w / 2.0), f64::from(go.y + go.h / 2.0)));
        c.frames(2);
        assert_eq!(
            c.console("test.win")[before..],
            ["clicked go"],
            "{interface:?}: the click reached the plugin, once"
        );
    }
    c.finish();
}

/// An element of the modern interface's own over `r`, taking the pointer: one of its windows.
fn a_window_of_the_interface(
    ui: &mut dereth_ui::UiSystem,
    r: dereth_ui_kit::draw::Rect,
) -> dereth_ui::ElemHandle {
    struct NoAssets;
    impl dereth_primitives::AssetSource for NoAssets {
        fn read(
            &self,
            id: dereth_primitives::DataId,
        ) -> Result<Vec<u8>, dereth_primitives::AssetError> {
            Err(dereth_primitives::AssetError::NotFound(id))
        }
        fn exists(&self, _: dereth_primitives::DataId) -> bool {
            false
        }
        fn iter_type(
            &self,
            _: dereth_primitives::DataType,
        ) -> Box<dyn Iterator<Item = dereth_primitives::DataId> + '_> {
            Box::new(std::iter::empty())
        }
    }
    let desc = dereth_ui::ElementDesc {
        base: dereth_ui::StateDesc {
            incorporation: dereth_ui::desc::incorporation::LEGACY_ALL_GEOMETRY,
            width: 1,
            height: 1,
            ..dereth_ui::StateDesc::default()
        },
        element_id: dereth_ui::ElementId(0x7D00_0001),
        ty: dereth_ui::factory::ty::FIELD,
        ..dereth_ui::ElementDesc::default()
    };
    let layout = dereth_ui::LayoutDesc {
        did: dereth_primitives::DataId(0),
        display_width: 800,
        display_height: 600,
        elements: std::iter::once((desc.element_id, desc.clone())).collect(),
    };
    let h = ui
        .create_element_recursive_from_full_desc(&NoAssets, &layout, &desc)
        .expect("an element")
        .expect("an element");
    let root = ui.root();
    ui.set_parent(h, Some(root));
    ui.initialize_tree(h);
    ui.set_mouse_visible(h, true);
    if let Some(n) = ui.node_mut(h) {
        n.region.surface_fills.push(dereth_ui::UiFill {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
            color: 0xFF00_0000,
        });
    }
    let to = |v: f32| dereth_primitives::num::to_i32(v);
    ui.move_to(h, to(r.x), to(r.y));
    ui.resize_to(h, to(r.w), to(r.h));
    h
}

/// Behaviour: plugins.interfaces.under-modern-a-plugin-window-stands-among-the-interfaces-windows
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_modern_a_plugin_window_stands_among_the_interface_s_windows_and_a_press_brings_it_forward()
{
    let mut c = Client::new("interleave");
    c.install(plugin_host(vec![package("test.win", WINDOWED, "")]));
    c.frames(4);
    c.open("test.win");
    let go = c.plugin_button();
    let window = c.shell.plugins.layer.layer.drawn().windows[0].1;
    let centre = (f64::from(go.x + go.w / 2.0), f64::from(go.y + go.h / 2.0));
    // One of the interface's own windows opens over the plugin's button.
    let cover = a_window_of_the_interface(
        &mut c.shell.modern.ui.as_mut().expect("UI").ui,
        go.inset(-4.0),
    );
    c.frames(2);
    let place = |c: &Client, h| {
        let cmds = &c.shell.shared.ui_draw_list;
        (
            cmds.iter().position(|cmd| cmd.who == h),
            c.shell
                .plugins
                .layer
                .modern_inserts(cmds)
                .last()
                .map(|(i, _)| *i),
        )
    };
    let (at_cover, at_window) = place(&c, cover);
    assert!(
        at_cover.zip(at_window).is_some_and(|(c, w)| w <= c),
        "the window that opened later is drawn over the plugin's: {at_cover:?}, {at_window:?}"
    );
    let before = c.console("test.win").len();
    c.click(centre);
    c.frames(2);
    assert!(
        c.console("test.win")[before..].is_empty(),
        "the interface's window over it takes the press"
    );
    // A press on the part of the plugin window nothing covers (its title bar) brings it in front
    // of that window.
    c.click((f64::from(window.x + 4.0), f64::from(window.y + 4.0)));
    c.frames(2);
    let (at_cover, at_window) = place(&c, cover);
    assert!(
        at_cover.zip(at_window).is_some_and(|(c, w)| w > c),
        "brought forward, the plugin's window is drawn over it: {at_cover:?}, {at_window:?}"
    );
    c.click(centre);
    c.frames(2);
    assert_eq!(
        c.console("test.win")[before..],
        ["clicked go"],
        "in front, its button takes the press"
    );
    c.finish();
}

/// Behaviour: plugins.interfaces.switching-interfaces-leaves-no-plugin-surface-behind
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn switching_away_from_the_modern_interface_takes_its_plugin_stand_ins_and_the_layer_with_it() {
    let mut c = Client::new("unseat");
    let seats = |c: &Client| {
        let ui = &c.shell.modern.ui.as_ref().expect("UI").ui;
        ui.children(ui.root())
            .into_iter()
            .filter(|h| {
                ui.node(*h)
                    .is_some_and(|n| n.element_id().0 & 0xFF00_0000 == 0x7E00_0000)
            })
            .count()
    };
    assert_eq!(
        seats(&c),
        0,
        "with nothing of the plugins' to draw, no stand-in"
    );
    c.install(plugin_host(vec![package("test.win", WINDOWED, "")]));
    c.frames(4);
    c.open("test.win");
    assert_eq!(seats(&c), 2, "the window's stand-in and the HUDs'");
    for interface in [Interface::Horizon, Interface::Classic] {
        c.choose(interface);
        assert_eq!(
            seats(&c),
            0,
            "{interface:?}: none is left among the modern interface's"
        );
        if interface == Interface::Horizon {
            assert!(
                c.shell.plugins.layer.slices.labels.is_empty()
                    && c.shell.plugins.layer.slices.over_labels().is_empty(),
                "the layer draws nothing under Horizon"
            );
        }
    }
    c.choose(Interface::Modern);
    c.frames(2);
    assert_eq!(
        seats(&c),
        2,
        "seated again when the modern interface is back"
    );
    c.finish();
}

/// A plugin that says each press on the game's map: the button and where it fell.
const MAPPED: &str = r#"
on("map.clicked", function(e) print(e.button, e.position.ns, e.position.ew) end)
"#;

/// How an interface places a mark on its map: the box of the modern map page's picture on the
/// screen, the classic map page's own projection, or where Horizon's picture is drawn.
#[derive(Clone, Copy)]
enum MapPlacing {
    Modern(dereth_ui::Box2D),
    Classic,
    Horizon(dereth_ui_kit::draw::Rect),
}

impl Client {
    /// The screen pixel a mark at `ns`, `ew` is drawn on.
    #[allow(clippy::cast_possible_truncation)]
    fn map_pixel(&self, placing: MapPlacing, ns: f64, ew: f64) -> (i32, i32) {
        use dereth_ui_screens::mapradar::map::{place_marker_on_map, SHIPPED_NOTE_BINDING};
        let (mx, my) = place_marker_on_map(SHIPPED_NOTE_BINDING.2, ew as f32, ns as f32, (0, 0));
        match placing {
            MapPlacing::Modern(b) => (b.x0 + mx, b.y0 + my),
            MapPlacing::Classic => self
                .shell
                .classic
                .active()
                .and_then(|ui| ui.map_point(None, ns, ew))
                .expect("the place is on the classic map"),
            MapPlacing::Horizon(area) => {
                let (x, y) = dereth_horizon::ui::panels::map::MapView::default()
                    .on_screen(area, dereth_horizon::ui::panels::map::map_pixel(ns, ew));
                (x as i32, y as i32)
            }
        }
    }

    /// Where on the screen the middle of `pixel` is.
    fn map_press_point((x, y): (i32, i32)) -> (f64, f64) {
        (f64::from(x) + 0.5, f64::from(y) + 0.5)
    }
}

/// Under each interface a press on the world map reaches the plugin with the place under the
/// pointer: pressed on the pixel Holtburg's mark is drawn on, it reads back Holtburg to within a
/// pixel, and the interface draws a mark at the place told on the pixel pressed.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_press_on_each_interfaces_map_reaches_the_plugins_with_the_place_under_the_pointer() {
    let mut c = Client::new("map");
    c.install(plugin_host(vec![package("test.map", MAPPED, "")]));
    c.frames(3);
    for interface in Interface::ALL {
        c.choose(interface);
        press_the_map(&mut c, interface);
    }
    c.finish();
}

/// With Use Original Map off, each interface that has the game's map keeps showing it until the
/// land is drawn, then shows the land; a press on it is told with the same place, from the same
/// pixel, as on the game's. Horizon's own map is left alone, and the option on brings the game's
/// back at once.
///
/// Behaviour: map.drawn.lies-inside-the-game-s-frame-with-its-places-marked
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats and the classic portal: --features retail-dats"
)]
fn the_drawn_map_shows_once_it_is_drawn_and_a_press_on_it_names_the_same_place() {
    use dereth_client_contract::options::drawn_map::USE_ORIGINAL_MAP;
    let mut c = Client::new("drawn-map");
    c.install(plugin_host(vec![package("test.map", MAPPED, "")]));
    c.frames(3);
    let shows = |c: &mut Client| c.app.ui_context().hud().era.drawn_map;
    for interface in Interface::ALL {
        c.choose(interface);
        assert!(!shows(&mut c), "{interface:?}: the game's at first");
        assert!(store::set_value(USE_ORIGINAL_MAP, PrefValue::Bool(false)));
        c.frames(1);
        c.shell.drawn_map.keeper.finish();
        c.frames(2);
        assert_eq!(
            shows(&mut c),
            interface != Interface::Horizon,
            "{interface:?}"
        );
        press_the_map(&mut c, interface);
        assert!(store::set_value(USE_ORIGINAL_MAP, PrefValue::Bool(true)));
        c.frames(1);
        assert!(!shows(&mut c), "{interface:?}: the game's again");
    }
    c.finish();
}

/// On the drawn map the wheel zooms about the pointer and a drag moves the map with it, which is
/// no press; a click tells the plugins the place now under the pointer, and a mark of theirs there
/// is drawn on that pixel. Zoomed out and opened again the page shows the whole world. On the
/// game's own map, and off the drawn one, the wheel and a drag do nothing to the map.
///
/// Behaviour: map.drawn.zooms-with-the-wheel-and-moves-with-a-drag
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats and the classic portal: --features retail-dats"
)]
fn the_drawn_map_zooms_with_the_wheel_and_moves_with_a_drag() {
    use dereth_client_contract::options::drawn_map::USE_ORIGINAL_MAP;
    let mut c = Client::new("drawn-map-zoom");
    c.install(plugin_host(vec![package("test.map", MAPPED, "")]));
    c.frames(3);
    for interface in [Interface::Modern, Interface::Fixed, Interface::Classic] {
        c.choose(interface);
        press_the_map(&mut c, interface);
        let ((x, y, w, h), _) = c.shell.map_land((0.0, 0.0)).expect("the map is open");
        let at = |across: f64, down: f64| {
            (
                (f64::from(x) + f64::from(w) * across).floor() + 0.5,
                (f64::from(y) + f64::from(h) * down).floor() + 0.5,
            )
        };
        let start = at(0.665, 0.29);
        c.wheel(start, 5.0);
        assert_eq!(c.zoom(), None, "{interface:?}: the game's map");

        assert!(store::set_value(USE_ORIGINAL_MAP, PrefValue::Bool(false)));
        c.settle_map();
        let first = c.told_at(start);
        c.wheel(start, 5.0);
        let part = c.zoom().expect("zoomed in");
        assert!((part.side - 204.8 / 1.25_f64.powi(5)).abs() < 1e-6);
        let second = c.told_at(start);
        // A pixel of the whole map is most of a unit across.
        assert!(
            (first.0 - second.0).abs() < 0.9 && (first.1 - second.1).abs() < 0.9,
            "{interface:?}: {first:?} stays under the pointer: {second:?}"
        );

        // Dragged, what was under the pointer goes with it, and nothing is told.
        let end = at(0.8, 0.45);
        let said = c.console("test.map").len();
        c.drag(start, end);
        assert_eq!(c.console("test.map").len(), said, "{interface:?}: no press");
        assert!((c.zoom().expect("zoomed in").side - part.side).abs() < 1e-9);
        let third = c.told_at(end);
        assert!(
            (third.0 - second.0).abs() < 0.3 && (third.1 - second.1).abs() < 0.3,
            "{interface:?}: {second:?} came along: {third:?}"
        );
        let marked = c.marked(interface, third);
        assert!(
            (f64::from(marked.0) + 0.5 - end.0).abs() <= 1.0
                && (f64::from(marked.1) + 0.5 - end.1).abs() <= 1.0,
            "{interface:?}: a mark there is on the pixel pressed: {marked:?} for {end:?}"
        );

        // The wheel off the land is not the map's.
        let part = c.zoom();
        c.wheel((f64::from(x) - 3.0, f64::from(y) + 20.0), 2.0);
        assert_eq!(c.zoom(), part, "{interface:?}: beside the land");

        c.wheel(end, -20.0);
        assert_eq!(c.zoom(), None, "{interface:?}: the whole again");
        c.wheel(end, 3.0);
        assert!(c.zoom().is_some());
        c.close_map(interface);
        c.frames(2);
        assert_eq!(c.zoom(), None, "{interface:?}: closed");
        press_the_map(&mut c, interface);
        assert_eq!(c.zoom(), None, "{interface:?}: opened on the whole");
        assert!(store::set_value(USE_ORIGINAL_MAP, PrefValue::Bool(true)));
        c.close_map(interface);
        c.frames(1);
    }
    c.finish();
}

impl Client {
    /// Frames until the page shows the land asked for.
    fn settle_map(&mut self) {
        for _ in 0..3 {
            self.frame();
            self.shell.drawn_map.keeper.finish();
        }
        self.frames(2);
    }

    /// The part of the world the map page shows, zoomed in.
    fn zoom(&mut self) -> Option<dereth_client_contract::panels::map::MapFrame> {
        let cx = self.app.ui_context();
        let era = &cx.hud().era;
        era.map_zoom.as_ref().map(|z| z.shown)
    }

    fn wheel(&mut self, (x, y): (f64, f64), notches: f32) {
        self.event(HostEvent::CursorMoved { x, y });
        self.event(HostEvent::MouseWheel { notches });
        self.settle_map();
    }

    /// The left button pressed at one place, taken to another and let go.
    fn drag(&mut self, (x, y): (f64, f64), to: (f64, f64)) {
        let button = |pressed| HostEvent::MouseInput {
            button: MouseButton::Left,
            pressed,
        };
        self.event(HostEvent::CursorMoved { x, y });
        self.frame();
        self.event(button(true));
        self.frame();
        for (x, y) in [(f64::midpoint(x, to.0), f64::midpoint(y, to.1)), to] {
            self.event(HostEvent::CursorMoved { x, y });
            self.frame();
        }
        self.event(button(false));
        self.settle_map();
    }

    /// Click at `at`: the place the plugin is told, once.
    fn told_at(&mut self, at: (f64, f64)) -> (f64, f64) {
        let before = self.console("test.map").len();
        self.click(at);
        self.frames(2);
        let said = self.console("test.map")[before..].to_vec();
        let [line] = &said[..] else {
            panic!("one press told: {said:?}");
        };
        let told: Vec<f64> = line.split('\t').filter_map(|v| v.parse().ok()).collect();
        (told[0], told[1])
    }

    /// The screen pixel the interface draws a plugin's mark at `(ns, ew)` on.
    fn marked(&mut self, interface: Interface, (ns, ew): (f64, f64)) -> (i32, i32) {
        use dereth_ui_screens::mapradar::map::{framed_marker, SHIPPED_NOTE_BINDING};
        let frame = self.app.ui_context().hud().era.map_page_frame();
        if interface == Interface::Classic {
            let ui = self.shell.classic.active().expect("the classic interface");
            return ui.map_point(frame, ns, ew).expect("on the map");
        }
        let ((x, y, ..), _) = self.shell.map_land((0.0, 0.0)).expect("the map is open");
        let area = SHIPPED_NOTE_BINDING.2;
        let at = framed_marker(area, frame, ew, ns, (0, 0)).expect("on the map");
        (x - area.x0 + at.0, y - area.y0 + at.1)
    }

    /// Open the classic interface's map page, or put it away.
    fn classic_map(&mut self, open: bool) {
        let ui = self.shell.classic.ui.as_mut().expect("the interface");
        let cx = self.app.ui_context();
        let view = cx.hud().view(cx.objects());
        let context = dereth_classic_ui::panels::Context {
            resources: &ui.resources,
            layout: ui.desktop.layout(),
            now: dereth_primitives::LocalTime(0.0),
            game: &view,
            pregame: cx.pregame(),
            keyboard: &ui.keyboard,
            settings: &ui.settings,
            map_teleport_allowed: false,
            classic: &ui.classic,
        };
        if open {
            ui.desktop.open("map", &context);
        } else {
            ui.desktop.close("map", &context);
        }
    }

    /// Put `interface`'s map page away.
    fn close_map(&mut self, interface: Interface) {
        if interface == Interface::Classic {
            self.classic_map(false);
            return;
        }
        let shell = self.shell.modern.ui.as_mut().expect("the interface");
        let screen = crate::hud_drive::game_screen(&mut shell.flow).expect("gameplay");
        let any: &mut dyn std::any::Any = screen;
        let screen = any
            .downcast_mut::<dereth_ui_screens::screens::gameplay::GamePlayScreen>()
            .expect("the gameplay screen");
        let panel = screen
            .panels
            .pages
            .iter()
            .find(|p| p.element == dereth_ui_screens::panels::house::PAGE)
            .map(|p| p.panel_id)
            .expect("the map's page on the toolbar");
        screen.recv_set_panel_visibility(&mut shell.ui, panel, false);
    }
}

/// Open `interface`'s map, the one shown, press Holtburg's pixel on it, and check that the plugin
/// is told of one press there.
fn press_the_map(c: &mut Client, interface: Interface) {
    use dereth_horizon::ui::panels::WindowId;
    let placing = match interface {
        Interface::Modern | Interface::Fixed => {
            // The toolbar's map page brought up, as its button brings it.
            let shell = c.shell.modern.ui.as_mut().expect("the modern interface");
            let screen = crate::hud_drive::game_screen(&mut shell.flow).expect("gameplay");
            let any: &mut dyn std::any::Any = screen;
            let screen = any
                .downcast_mut::<dereth_ui_screens::screens::gameplay::GamePlayScreen>()
                .expect("the gameplay screen");
            let panel = screen
                .panels
                .pages
                .iter()
                .find(|p| p.element == dereth_ui_screens::panels::house::PAGE)
                .map(|p| p.panel_id)
                .expect("the map's page on the toolbar");
            screen.recv_set_panel_visibility(&mut shell.ui, panel, true);
            c.frames(3);
            let ui = &c.shell.modern.ui.as_ref().expect("the modern interface").ui;
            let image = ui
                .get_child_recursive(
                    ui.root(),
                    dereth_ui_screens::mapradar::map::child::MAP_IMAGE,
                )
                .filter(|h| ui.is_visible(*h))
                .expect("the map page is open");
            MapPlacing::Modern(ui.screen_box(image))
        }
        Interface::Classic => {
            // The map page opened, as its key opens it in the world (with no server, the
            // classic interface is not in the world here).
            c.classic_map(true);
            c.frames(3);
            MapPlacing::Classic
        }
        _ => {
            let ui = c.shell.horizon.ui.as_mut().expect("Horizon");
            ui.ui.windows.open(WindowId::Map, 0.0);
            c.frames(3);
            let ui = c.shell.horizon.ui.as_ref().expect("Horizon");
            let area = ui.ui.windows.map_picture.expect("the map window is open");
            MapPlacing::Horizon(area)
        }
    };
    let pixel = c.map_pixel(placing, 42.2, 33.8);
    let before = c.console("test.map").len();
    c.click(Client::map_press_point(pixel));
    c.frames(2);
    let said = c.console("test.map")[before..].to_vec();
    let told: Vec<&str> = said
        .first()
        .map(|l| l.split('\t').collect())
        .unwrap_or_default();
    let place = |i: usize| told.get(i).and_then(|v| v.parse::<f64>().ok());
    let (Some(ns), Some(ew)) = (place(1), place(2)) else {
        panic!("{interface:?}: the press told, with a place: {said:?}");
    };
    assert_eq!(
        (said.len(), told[0]),
        (1, "left"),
        "{interface:?}: one left press: {said:?}"
    );
    assert!(
        (ns - 42.2).abs() < 0.85 && (ew - 33.8).abs() < 0.85,
        "{interface:?}: Holtburg to within a pixel: {ns}, {ew}"
    );
    assert_eq!(
        c.map_pixel(placing, ns, ew),
        pixel,
        "{interface:?}: a mark at {ns}, {ew} is drawn on the pixel pressed"
    );
}

/// Programs that connect as plugins, from a listener of this test's own: each arrives as it proves
/// the token.
#[derive(Debug)]
struct Arrivals(dereth_plugin_process::AttachPoint);

impl dereth_plugin_host::PluginArrivals for Arrivals {
    fn arrived(&mut self) -> Vec<Result<Package, String>> {
        self.0.poll_now().into_iter().collect()
    }
}

/// A desktop's plugin host that lets in the programs that connect to `point`, and fills the frame
/// facts a window and its drawing show.
fn connecting_host(point: dereth_plugin_process::AttachPoint) -> PluginHost {
    use dereth_plugin_api::HostCapability as C;
    use dereth_plugin_host::observe::{GAME_FACTS, SCREEN_FACTS};
    let mut config = HostConfig::new("dereth-desktop", vec![C::Core, C::UiWindow, C::Messages]);
    config.facts = [GAME_FACTS, SCREEN_FACTS].concat();
    config.limits.call_budget_ms = UNHURRIED_BUDGET_MS;
    let facts = dereth_plugin_process::HostFacts {
        game: "dereth".into(),
        host_name: config.name.clone(),
        host_version: config.version.clone(),
        capabilities: config.backings(),
        unavailable: Vec::new(),
        facts: config.facts.iter().map(|s| (*s).to_owned()).collect(),
    };
    let engine = dereth_plugin_process::RemoteEngine::new(
        std::rc::Rc::new(dereth_plugin_process::StandInLauncher { argv: Vec::new() }),
        dereth_plugin_process::Admits::Host,
        facts,
    )
    .starting_across_frames()
    .with_attached(point.attached());
    let mut host = PluginHost::new(
        config,
        Box::new(dereth_plugin_lua::LuauEngine::dereth()),
        Box::new(dereth_plugin_host::StaticSource::default()),
        Box::new(MemoryStorage::default()),
    )
    .with_engine(Box::new(engine))
    .with_arrivals(Box::new(Arrivals(point)));
    host.load_all();
    host
}

/// The manifest a program that connects as plugin `id` names: active before the world too.
fn side_manifest(id: &str) -> dereth_plugin_api::Value {
    use dereth_plugin_api::Value;
    Value::map()
        .with("id", id)
        .with("name", "Side")
        .with("version", "1.0.0")
        .with("api", "0.8")
        .with(
            "contexts",
            Value::List(vec![Value::from("pregame"), Value::from("world")]),
        )
}

/// Frames until `done` holds; a guard against a hang only.
fn frames_until(c: &mut Client, mut done: impl FnMut(&mut Client) -> bool) {
    let guard = std::time::Instant::now();
    while !done(c) {
        assert!(
            guard.elapsed() < std::time::Duration::from_secs(60),
            "it never happened"
        );
        c.frame();
        std::thread::yield_now();
    }
}

/// The facts of the frames a mirror plugin is sent, each as the plugin read it.
fn facts_until(
    rx: &std::sync::mpsc::Receiver<dereth_plugin_api::Value>,
    mut want: impl FnMut(&dereth_plugin_api::Value) -> bool,
) -> dereth_plugin_api::Value {
    loop {
        let f = rx
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("a frame");
        if want(&f) {
            return f;
        }
    }
}

/// Under each interface a mirror plugin is told where that interface draws the game's radar: a
/// square-ish box inside the window, near its top right, in a place of each interface's own; and
/// nothing under an interface that shows none (the classic one at its character list here, as
/// this client has no session to put it in the world).
///
/// Behaviour: plugins.remote.a-mirror-plugin-is-told-where-the-radar-is
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_mirror_plugin_is_told_where_each_interface_draws_the_radar() {
    let mut c = Client::new("radar");
    let point =
        dereth_plugin_process::AttachPoint::open_as("dereth-desktop", None).expect("listening");
    let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
    c.install(connecting_host(point));
    let (tx, rx) = std::sync::mpsc::channel();
    let side = std::thread::spawn(move || {
        dereth_plugin_process::client::mirror(
            &endpoint,
            &token,
            side_manifest("test.mirror"),
            &["frame.facts"],
            |f| tx.send(f.facts.clone()).is_ok(),
        )
    });
    frames_until(&mut c, |c| {
        c.host()
            .plugins()
            .iter()
            .any(|p| p.id == "test.mirror" && p.status == "running")
    });
    // The radar the frames drawn under `interface` tell, once they tell one at all.
    let radar = |c: &mut Client, interface: Interface| {
        c.choose(interface);
        while rx.try_recv().is_ok() {}
        let mut told = dereth_plugin_api::Value::Nil;
        for _ in 0..10 {
            c.frame();
            while let Ok(f) = rx.try_recv() {
                assert!(
                    f.as_map().is_some_and(|m| m.contains_key("radar")),
                    "{interface:?}: the fact is filled"
                );
                told = f.get("radar").clone();
            }
        }
        told
    };
    let mut seen = Vec::new();
    for interface in [Interface::Modern, Interface::Horizon] {
        let r = radar(&mut c, interface);
        let n = |k: &str| {
            r.get(k)
                .as_i64()
                .unwrap_or_else(|| panic!("{interface:?}: the radar's {k}"))
        };
        let (x, y, w, h) = (n("x"), n("y"), n("width"), n("height"));
        assert!(
            (60..=320).contains(&w) && (60..=320).contains(&h) && (w - h).abs() <= w / 4,
            "{interface:?}: a radar's size, {w} by {h}"
        );
        assert!(
            x >= 0 && y >= 0 && x + w <= 800 && y + h <= 600,
            "{interface:?}: inside the window, at ({x}, {y})"
        );
        assert!(
            x + w / 2 > 400 && y + h / 2 < 300,
            "{interface:?}: near the top right, at ({x}, {y})"
        );
        seen.push((x, y, w, h));
    }
    assert_ne!(
        seen[0], seen[1],
        "Modern and Horizon place it each their own way"
    );
    assert!(
        radar(&mut c, Interface::Classic).is_nil(),
        "the classic character list shows no radar"
    );
    let host = c.app.remove_frame_hook().expect("the plugin host");
    drop(host);
    side.join().expect("the program's thread").expect("it ran");
    c.finish();
}

/// Behaviour: plugins.remote.a-mirror-plugin-on-the-desktop-is-told-the-window-the-pick-where-input-goes-and-the-camera
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_mirror_plugin_on_the_desktop_is_told_the_window_the_pick_where_input_goes_and_the_camera() {
    use dereth_plugin_api::Value;
    let mut c = Client::new("facts");
    let point =
        dereth_plugin_process::AttachPoint::open_as("dereth-desktop", None).expect("listening");
    let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
    c.install(connecting_host(point));
    let (tx, rx) = std::sync::mpsc::channel();
    let side = std::thread::spawn(move || {
        dereth_plugin_process::client::mirror(
            &endpoint,
            &token,
            side_manifest("test.mirror"),
            &["frame.facts", "chat.lines"],
            |f| tx.send(f.facts.clone()).is_ok(),
        )
    });
    frames_until(&mut c, |c| {
        c.host()
            .plugins()
            .iter()
            .any(|p| p.id == "test.mirror" && p.status == "running")
    });
    c.frames(2);

    // The window: the one in use, 800 by 600; and the camera, whose projection of the player's
    // place lands where the client's own projection does.
    let f = facts_until(&rx, |f| !f.get("camera").is_nil());
    assert_eq!(
        f.get("window").to_json(),
        r#"{"foreground":true,"height":600,"minimized":false,"width":800}"#
    );
    let numbers = |v: &Value| -> [f64; 16] {
        let l = v.as_list().expect("16 numbers");
        assert_eq!(l.len(), 16);
        std::array::from_fn(|i| l[i].as_f64().expect("a number"))
    };
    let camera = f.get("camera");
    let viewport = camera.get("viewport");
    let at = |k: &str| u32::try_from(viewport.get(k).as_i64().expect("a number")).expect("pixels");
    let facts = dereth_client_runtime::frame_hook::CameraFacts {
        view: numbers(camera.get("view")),
        projection: numbers(camera.get("projection")),
        viewport: [at("x"), at("y"), at("width"), at("height")],
    };
    let place = f.get("player_place");
    let n = |k: &str| place.get(k).as_f64().expect("a number");
    let (x, y) = facts
        .project([n("x"), n("y"), n("z")])
        .expect("the player is before the camera");
    #[allow(clippy::cast_possible_truncation)]
    let pos = dereth_primitives::Position {
        cell: dereth_primitives::CellId(
            u32::try_from(place.get("cell").as_i64().expect("a cell")).expect("a cell"),
        ),
        frame: dereth_primitives::Frame::new(
            dereth_primitives::Vec3::new(n("x") as f32, n("y") as f32, n("z") as f32),
            dereth_primitives::Quat::IDENTITY,
        ),
    };
    let (sx, sy) = c.app.screen_point(&pos).expect("the client projects it");
    assert!(
        (x - f64::from(sx)).abs() <= 1.0 && (y - f64::from(sy)).abs() <= 1.0,
        "the camera puts the player at ({x}, {y}); the client at ({sx}, {sy})"
    );
    assert!(f.get("pick").is_nil(), "nothing under the pointer");
    assert_eq!(
        f.get("input").to_json(),
        r#"{"pointer":false,"text":false}"#
    );

    // The object under the pointer.
    c.app
        .probe_mut()
        .interaction_mut()
        .pick
        .set_found_object(dereth_primitives::ObjectId(0x8000_1234), -1);
    c.frame();
    facts_until(&rx, |f| f.get("pick").as_i64() == Some(0x8000_1234));

    // The pointer over the interface rather than the world.
    let over = (0..60)
        .flat_map(|i| (0..80).map(move |j| (j * 10, i * 10)))
        .find(|&p| !c.shell.pointer_over_game_view(p))
        .expect("somewhere on the interface");
    c.event(HostEvent::CursorMoved {
        x: f64::from(over.0),
        y: f64::from(over.1),
    });
    c.frames(2);
    facts_until(&rx, |f| {
        f.get("input").get("pointer").as_bool() == Some(true)
    });

    // A text field with the keyboard: the chat line, opened with Enter.
    c.event(HostEvent::CursorMoved { x: 400.0, y: 250.0 });
    let enter = Key::new(0x0D, 0x1C);
    c.key(enter, true);
    c.frame();
    c.key(enter, false);
    c.frames(2);
    assert!(
        Shell::typing(&mut c.shell),
        "the chat line has the keyboard"
    );
    facts_until(&rx, |f| f.get("input").get("text").as_bool() == Some(true));

    let host = c.app.remove_frame_hook().expect("the plugin host");
    drop(host);
    let welcome = side.join().expect("the plugin's thread").expect("it ran");
    assert_eq!(
        welcome.facts,
        [
            "time",
            "selection",
            "player_place",
            "player_input",
            "pick",
            "window",
            "input",
            "camera",
            "radar"
        ]
    );
    c.finish();
}

/// The account's one character.
const KUPO: dereth_primitives::ObjectId = dereth_primitives::ObjectId(0x5000_0246);

/// A stand-in server on the other end of the client's connection: its messages go through the
/// client's own transport and session, framed as a server frames them.
struct Server {
    crypto: dereth_transport::CryptoSystem,
    sequence: u32,
    blob: u32,
    stamp: u32,
}

impl Server {
    /// UI messages.
    const UI: u16 = 9;
    /// World objects.
    const OBJECTS: u16 = 10;
    /// The data check.
    const DATA: u16 = 5;

    /// Connect `app` to a new stand-in server, through the handshake: the connect request, then a
    /// first ordinary packet.
    fn attach(app: &mut CoreApp<NullHost>) -> Self {
        let net = dereth_client_runtime::net::ClientNetwork::new(
            "127.0.0.1:19000",
            7304,
            "plugin-entry",
            "unused",
            0,
        )
        .expect("a client network with no socket");
        app.attach_replay_network(net)
            .expect("the connection is the client's first");
        let mut server = Self {
            crypto: dereth_transport::CryptoSystem::new(0xDEAD_BEEF),
            sequence: 1,
            blob: 0,
            stamp: 0,
        };
        let mut packet = dereth_transport::OutPacket::new(server.header(0));
        packet
            .add_optional_header(
                dereth_transport::wire::PacketFlags::CONNECT_REQUEST,
                dereth_transport::conn::ConnectRequest {
                    server_time: 0.0,
                    cookie: 0,
                    net_id: 0,
                    outgoing_seed: 0xDEAD_BEEF,
                    incoming_seed: 0x1234_5678,
                }
                .to_bytes()
                .to_vec(),
            )
            .expect("one optional header");
        Self::feed(app, &packet.serialize(None).expect("a packet"));
        server.sequence += 1;
        let mut packet = dereth_transport::OutPacket::new(server.header(server.sequence));
        packet
            .add_optional_header(
                dereth_transport::wire::PacketFlags::ECHO_REQUEST,
                0f32.to_le_bytes().to_vec(),
            )
            .expect("one optional header");
        let raw = packet
            .serialize(Some(server.crypto.next()))
            .expect("a packet");
        Self::feed(app, &raw);
        server
    }

    fn header(&self, seq_id: u32) -> dereth_transport::ProtoHeader {
        dereth_transport::ProtoHeader {
            seq_id,
            rec_id: 0xB,
            interval: 0x100,
            iteration: 1,
            ..Default::default()
        }
    }

    fn feed(app: &mut CoreApp<NullHost>, raw: &[u8]) {
        let now = dereth_primitives::LocalTime(app.clock().local_time);
        app.replay_network_mut().expect("the connection").feed(
            raw,
            "127.0.0.1:19000".parse().expect("an address"),
            now,
        );
    }

    fn send(&mut self, app: &mut CoreApp<NullHost>, queue: u16, bytes: Vec<u8>) {
        self.sequence += 1;
        self.blob += 1;
        let mut packet = dereth_transport::OutPacket::new(self.header(self.sequence));
        packet
            .add_fragment(dereth_transport::Fragment::new(
                dereth_transport::FragmentHeader {
                    blob_id_low: self.blob,
                    blob_id_high: 0x8000_0000,
                    num_frags: 1,
                    blob_frag_size: 0,
                    blob_num: 0,
                    queue_id: queue,
                },
                bytes,
            ))
            .expect("one fragment fits");
        let raw = packet
            .serialize(Some(self.crypto.next()))
            .expect("a packet");
        Self::feed(app, &raw);
    }

    fn message<M: dereth_protocol::Message>(
        &mut self,
        app: &mut CoreApp<NullHost>,
        queue: u16,
        m: &M,
    ) {
        let bytes = dereth_protocol::write_blob(m).expect("the message frames");
        self.send(app, queue, bytes);
    }

    /// The world's name, the account's characters and the end of the data check: the character
    /// list is up.
    fn character_list(&mut self, app: &mut CoreApp<NullHost>) {
        use dereth_protocol::login::{CharacterIdentity, LoginCharacterSet, LoginWorldInfo};
        self.message(
            app,
            Self::UI,
            &LoginWorldInfo {
                connections: 1,
                max_connections: 100,
                world_name: "Frostfell".to_owned(),
            },
        );
        self.message(
            app,
            Self::UI,
            &LoginCharacterSet {
                characters: vec![CharacterIdentity {
                    gid: KUPO,
                    name: "Kupo".to_owned(),
                    seconds_greyed_out: 0,
                }],
                num_allowed_characters: 5,
                account: "plugin-entry".to_owned(),
                ..Default::default()
            },
        );
        self.message(app, Self::DATA, &dereth_protocol::admin::DddEndDdd);
    }

    /// The server is ready for the character the client asked to enter as.
    fn ready(&mut self, app: &mut CoreApp<NullHost>) {
        self.message(
            app,
            Self::UI,
            &dereth_protocol::login::LoginEnterGameServerReady,
        );
    }

    /// The character arrives and is described: the session is in the world.
    fn arrive(&mut self, app: &mut CoreApp<NullHost>) {
        self.arrive_carrying(app, &[]);
    }

    /// The character arrives carrying `items` in the main pack, and is described.
    fn arrive_carrying(
        &mut self,
        app: &mut CoreApp<NullHost>,
        items: &[dereth_primitives::ObjectId],
    ) {
        use dereth_protocol::objects::{ItemCreateObject, LoginCreatePlayer, ObjectCreatePayload};
        self.message(app, Self::OBJECTS, &LoginCreatePlayer { player_id: KUPO });
        let mut create = ObjectCreatePayload {
            id: KUPO,
            ..Default::default()
        };
        create.physicsdesc.bitfield |= dereth_protocol::types::physicsdesc::flags::SETUP;
        create.physicsdesc.setup_id = Some(0x0200_0001);
        create.physicsdesc.timestamps.instance = 1;
        create.wdesc.name = "Kupo".to_owned();
        create.wdesc.header |= dereth_protocol::types::weeniedesc::header::ITEMS_CAPACITY
            | dereth_protocol::types::weeniedesc::header::CONTAINERS_CAPACITY;
        create.wdesc.items_capacity = Some(102);
        create.wdesc.containers_capacity = Some(7);
        self.message(app, Self::OBJECTS, &ItemCreateObject(create));
        self.stamp += 1;
        let bytes = dereth_protocol::events::pack_event(
            KUPO,
            self.stamp,
            &dereth_protocol::login::LoginPlayerDescription {
                content_profiles: items
                    .iter()
                    .map(|iid| dereth_protocol::types::weeniedesc::ContentProfile {
                        iid: *iid,
                        container_properties: 0,
                    })
                    .collect(),
                ..Default::default()
            },
        )
        .expect("the description frames");
        self.send(app, Self::UI, bytes);
    }
}

/// A plugin that enters the world as Kupo as soon as the account's characters are in, and says
/// how it went.
const ENTERS: &str = r#"
on("session.pregame", function()
	task.spawn(function()
		local ok, why = pawait(session.select_character("Kupo"))
		print("entry", ok, ok and why.name or why)
	end)
end)
"#;
const ENTERS_MANIFEST: &str = "[permissions]\n\"session.control\" = \"Logs Kupo in.\"\n\n[capabilities]\nrequired = [\"session.pregame\"]\n";

/// A desktop's plugin host over `packages` that may enter the world.
fn session_host(packages: Vec<Package>) -> PluginHost {
    use dereth_plugin_api::HostCapability as C;
    let mut config = HostConfig::new(
        "dereth-desktop",
        vec![
            C::Core,
            C::UiWindow,
            C::UiHud,
            C::SessionPregame,
            C::RetailUi,
        ],
    );
    config.limits.call_budget_ms = UNHURRIED_BUDGET_MS;
    let mut host = PluginHost::new(
        config,
        Box::new(dereth_plugin_lua::LuauEngine::dereth()),
        Box::new(dereth_plugin_host::StaticSource { packages }),
        Box::new(MemoryStorage::default()),
    );
    host.load_all();
    host
}

/// Where the session stands.
fn phase(c: &Client) -> dereth_client_contract::pregame::GamePhase {
    c.app.host_state().phase.clone()
}

/// Behaviour: plugins.pregame.every-interface-follows-the-session-into-the-world
/// A plugin enters the world as soon as the account's characters arrive, while the modern
/// interface is still on its intro: under every interface the screen goes to the world once the
/// character is in it.
///
/// Falsified by a modern interface that leaves for the world only when the entry finds the
/// character list or the creation wizard up: the intro goes on to the character list, and the
/// player, in the world, is left on it.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_every_interface_a_plugin_that_enters_the_world_takes_the_screen_into_it() {
    use dereth_client_contract::pregame::GamePhase;
    use dereth_ui::framework::mode;
    for interface in Interface::ALL {
        let (mut c, mut server) = Client::connecting("enters");
        c.install(session_host(vec![package(
            "test.enters",
            ENTERS,
            ENTERS_MANIFEST,
        )]));
        c.choose(interface);
        server.character_list(&mut c.app);
        frames_until(&mut c, |c| phase(c) == GamePhase::EnteringWorld);
        // The plugin enters as the list arrives: the modern interface is still on its way to the
        // character list, which the player has not yet seen.
        let modern = c.shell.modern.ui.as_ref().expect("the modern interface");
        assert!(
            matches!(
                modern.flow.current_mode(),
                Some(mode::DATA_PATCH | mode::INTRO)
            ),
            "{interface:?}: the modern interface is at {:?}",
            modern.flow.current_mode()
        );
        assert!(
            !Shell::in_gameplay(&c.shell),
            "{interface:?}: not yet in the world"
        );
        server.ready(&mut c.app);
        c.frames(2);
        server.arrive(&mut c.app);
        frames_until(&mut c, |c| phase(c) == GamePhase::InWorld);
        c.frames(3);
        assert_eq!(
            c.console("test.enters"),
            ["entry\ttrue\tKupo"],
            "{interface:?}: the plugin's entry succeeded"
        );
        assert!(
            Shell::in_gameplay(&c.shell),
            "{interface:?}: the screen followed the session into the world"
        );
        if interface == Interface::Modern {
            assert_eq!(
                c.shell.modern.ui.as_ref().unwrap().flow.current_mode(),
                Some(mode::GAME_PLAY)
            );
        }
        c.finish();
    }
}

/// The player's own press of the character list's way into the world, under the interface shown:
/// the modern interface's Enter button, the classic interface's Enter with the keyboard on it, and
/// Horizon's Log In and then Yes.
fn players_entry(c: &mut Client) {
    match c.shell.shown_interface() {
        Interface::Modern | Interface::Fixed => {
            let ui = c.shell.modern.ui.as_ref().expect("the modern interface");
            let root = ui.flow.current().expect("the character list").roots()[0];
            let enter = ui
                .ui
                .get_child_recursive(root, dereth_ui::ElementId(0x1000_03A2))
                .expect("its Enter button");
            let b = ui.ui.screen_box(enter);
            c.click((f64::from((b.x0 + b.x1) / 2), f64::from((b.y0 + b.y1) / 2)));
        }
        Interface::Classic => {
            let ui = c.shell.classic.ui.as_mut().expect("the classic interface");
            assert!(ui.desktop.focus_control("enter"), "its Enter button");
            let enter = Key::new(0x0D, 0x1C);
            c.key(enter, true);
            c.frame();
            c.key(enter, false);
            c.frame();
        }
        Interface::Horizon => {
            let log_in = c
                .shell
                .horizon
                .ui
                .as_ref()
                .expect("the Horizon interface")
                .frame_input
                .nav
                .last
                .homes[0];
            c.click(middle(log_in));
            c.frames(2);
            let (targets, layers) = c.controls();
            let yes = targets
                .iter()
                .find(|t| t.layer == layers.len())
                .expect("the question's Yes");
            c.click(middle(yes.rect));
        }
    }
}

/// The middle of `r`.
fn middle(r: dereth_ui_kit::draw::Rect) -> (f64, f64) {
    (f64::from(r.x + r.w / 2.0), f64::from(r.y + r.h / 2.0))
}

/// Behaviour: plugins.pregame.every-interface-follows-the-session-into-the-world
/// The player's own press on the character list still takes the screen into the world, under
/// every interface.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_every_interface_the_players_own_entry_still_takes_the_screen_into_the_world() {
    use dereth_client_contract::pregame::GamePhase;
    use dereth_ui::framework::mode;
    for interface in Interface::ALL {
        let (mut c, mut server) = Client::connecting("own-entry");
        c.choose(interface);
        server.character_list(&mut c.app);
        frames_until(&mut c, |c| {
            phase(c) == GamePhase::CharacterSelect
                && match interface {
                    Interface::Modern | Interface::Fixed => {
                        c.shell.modern.ui.as_ref().unwrap().flow.current_mode()
                            == Some(mode::CHARACTER_MANAGEMENT)
                    }
                    Interface::Classic => true,
                    Interface::Horizon => !c
                        .shell
                        .horizon
                        .ui
                        .as_ref()
                        .unwrap()
                        .frame_input
                        .nav
                        .last
                        .homes
                        .is_empty(),
                }
        });
        c.frames(2);
        players_entry(&mut c);
        frames_until(&mut c, |c| phase(c) == GamePhase::EnteringWorld);
        server.ready(&mut c.app);
        c.frames(2);
        server.arrive(&mut c.app);
        frames_until(&mut c, |c| phase(c) == GamePhase::InWorld);
        c.frames(3);
        assert!(
            Shell::in_gameplay(&c.shell),
            "{interface:?}: the screen followed the player into the world"
        );
        c.finish();
    }
}

/// The bread the character carries in the drag tests, behind an apple in the main pack.
const BREAD: dereth_primitives::ObjectId = dereth_primitives::ObjectId(0x8000_0060);
/// The apple in front of it.
const APPLE: dereth_primitives::ObjectId = dereth_primitives::ObjectId(0x8000_0062);

impl Server {
    /// Food of the character's, in the main pack.
    fn give(&mut self, app: &mut CoreApp<NullHost>, id: dereth_primitives::ObjectId, name: &str) {
        use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
        use dereth_protocol::types::weeniedesc::header;
        let mut create = ObjectCreatePayload {
            id,
            ..Default::default()
        };
        create.physicsdesc.timestamps.instance = 1;
        create.wdesc.name = name.to_owned();
        create.wdesc.wcid = 258;
        create.wdesc.icon_id = 0x0600_13A5;
        create.wdesc.obj_type = 0x20;
        create.wdesc.header |= header::CONTAINER_ID;
        create.wdesc.container_id = Some(KUPO);
        self.message(app, Self::OBJECTS, &ItemCreateObject(create));
    }
}

/// A plugin with a window of its own drawing, 40 pixels square and opaque white, at `(300, 400)`
/// until its commands move it, two pixels each; that opens the inventory; starts a drag of the
/// bread from a press on its window once armed; and says what was dropped on it, how its drag
/// ended, what the pointer carries and what the client sent of the inventory.
const DRAGS: &str = r#"
local function quad(x, y, w, h)
	local data = buffer.create(4 * 20 + 6 * 4)
	for i, c in ipairs({ { x, y }, { x + w, y }, { x + w, y + h }, { x, y + h } }) do
		local at = (i - 1) * 20
		buffer.writef32(data, at, c[1])
		buffer.writef32(data, at + 4, c[2])
		buffer.writef32(data, at + 8, 0)
		buffer.writef32(data, at + 12, 0)
		buffer.writeu32(data, at + 16, 0xFFFFFFFF)
	end
	for i, v in ipairs({ 0, 1, 2, 0, 2, 3 }) do
		buffer.writeu32(data, 80 + (i - 1) * 4, v)
	end
	return data
end
local white = buffer.create(4)
buffer.writeu32(white, 0, 0xFFFFFFFF)
ui.immediate.texture(7, 1, 1, white)
local x, y = 300, 400
local function draw()
	ui.immediate.frame({ windows = { {
		id = 1, rect = { x, y, 40, 40 }, captures = { pointer = true },
		lists = { {
			vertices = { at = 0, len = 80 }, indices = { at = 80, len = 24 },
			commands = { { clip = { x, y, x + 40, y + 40 }, texture = 7, first = 0, count = 6 } },
		} },
	} } }, quad(x, y, 40, 40))
end
draw()
commands.add("left", "move the window left", function() x = x - 2; draw() end)
commands.add("right", "move the window right", function() x = x + 2; draw() end)
commands.add("up", "move the window up", function() y = y - 2; draw() end)
commands.add("down", "move the window down", function() y = y + 2; draw() end)
commands.add("home", "move the window back", function() x, y = 300, 400; draw() end)
local armed = false
commands.add("open", "open the inventory", function() retail_ui.open("inventory") end)
commands.add("arm", "drag the bread at the next press", function() armed = true end)
local carried
on("frame.facts", function(e)
	local now = e.drag and e.drag.object
	if now ~= carried then
		carried = now
		print("carrying", now)
	end
end)
on("ui.dropped", function(e)
	print("dropped", e.object)
end)
on("ui.immediate.input", function(e)
	if e.kind == "down" and armed then
		armed = false
		ui.drag(0x80000060)
		print("drag")
	end
end)
on("ui.drag_ended", function(e)
	print("ended", e.object, e.outcome)
end)
messages.on("any", function(m)
	if m.dir == "sent" and string.find(m.name, "Inventory_") then
		print("sent", m.name)
	end
end)
"#;
const DRAGS_MANIFEST: &str = r#"id = "test.drags"
name = "Drags"
version = "1.0.0"
api = "0.9"

[permissions]
"retail_ui" = "Opens your inventory."
"messages" = "Watches what you send."

[capabilities]
required = ["ui.immediate", "ui.drag", "retail_ui"]
"#;

/// The drag plugin's package.
fn drag_package() -> Package {
    Package {
        origin: "test.drags".to_owned(),
        files: [
            ("plugin.toml".to_owned(), DRAGS_MANIFEST.as_bytes().to_vec()),
            ("main.lua".to_owned(), DRAGS.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// A desktop's plugin host with drags, the plugins' own windows, the game's pages and the message
/// stream.
fn drag_host(packages: Vec<Package>) -> PluginHost {
    use dereth_plugin_api::HostCapability as C;
    let mut config = HostConfig::new(
        "dereth-desktop",
        vec![
            C::Core,
            C::UiWindow,
            C::RetailUi,
            C::Messages,
            C::UiImmediate,
            C::UiDrag,
        ],
    );
    config.facts = vec![dereth_plugin_host::observe::DRAG_FACT];
    config.limits.call_budget_ms = UNHURRIED_BUDGET_MS;
    let mut host = PluginHost::new(
        config,
        Box::new(dereth_plugin_lua::LuauEngine::dereth()),
        Box::new(dereth_plugin_host::StaticSource { packages }),
        Box::new(MemoryStorage::default()),
    );
    host.load_all();
    host
}

/// The client in the world as Kupo under `interface`, with the apple and the bread in the main
/// pack, the drag plugin loaded and the inventory open.
fn carrying_bread(interface: Interface) -> (Client, Server) {
    use dereth_client_contract::pregame::GamePhase;
    let (mut c, mut server) = Client::connecting(&format!("drags-{interface:?}"));
    c.choose(interface);
    c.install(drag_host(vec![drag_package()]));
    server.character_list(&mut c.app);
    frames_until(&mut c, |c| {
        phase(c) == GamePhase::CharacterSelect
            && match interface {
                Interface::Modern | Interface::Fixed => {
                    c.shell.modern.ui.as_ref().unwrap().flow.current_mode()
                        == Some(dereth_ui::framework::mode::CHARACTER_MANAGEMENT)
                }
                Interface::Classic => true,
                Interface::Horizon => !c
                    .shell
                    .horizon
                    .ui
                    .as_ref()
                    .unwrap()
                    .frame_input
                    .nav
                    .last
                    .homes
                    .is_empty(),
            }
    });
    c.frames(2);
    players_entry(&mut c);
    frames_until(&mut c, |c| phase(c) == GamePhase::EnteringWorld);
    server.ready(&mut c.app);
    c.frames(2);
    server.arrive_carrying(&mut c.app, &[APPLE, BREAD]);
    server.give(&mut c.app, APPLE, "Apple");
    server.give(&mut c.app, BREAD, "Bread");
    frames_until(&mut c, |c| c.host().plugins().iter().all(|p| p.active));
    c.host()
        .run_command("test.drags", "open")
        .expect("its command");
    c.frames(4);
    (c, server)
}

impl Client {
    /// Where `item`'s tile in the inventory is under the interface shown, in the screen's pixels.
    fn tile(&mut self, item: dereth_primitives::ObjectId) -> Option<(f64, f64)> {
        match self.shell.shown_interface() {
            Interface::Modern | Interface::Fixed => {
                let shell = self.shell.modern.ui.as_mut().expect("the modern interface");
                let screen = crate::hud_drive::game_screen(&mut shell.flow)?;
                let any: &mut dyn std::any::Any = screen;
                let screen =
                    any.downcast_mut::<dereth_ui_screens::screens::gameplay::GamePlayScreen>()?;
                let slot = screen
                    .inventory
                    .lists_mut()
                    .flat_map(|l| l.slots.iter())
                    .find(|s| s.item == Some(item))?
                    .handle;
                let b = shell.ui.screen_box(slot);
                Some((f64::from((b.x0 + b.x1) / 2), f64::from((b.y0 + b.y1) / 2)))
            }
            Interface::Classic => {
                let ui = self
                    .shell
                    .classic
                    .ui
                    .as_ref()
                    .expect("the classic interface");
                (0..600).step_by(2).find_map(|y| {
                    (0..800)
                        .step_by(2)
                        .find(|x| ui.desktop.item_at(*x, y) == Some(item))
                        .map(|x| (f64::from(x + 6), f64::from(y + 6)))
                })
            }
            Interface::Horizon => {
                let ui = self
                    .shell
                    .horizon
                    .ui
                    .as_ref()
                    .expect("the Horizon interface");
                use dereth_client_contract::view::DropTarget;
                use dereth_horizon::ui::kit::Drop;
                ui.ui.drops.iter().find_map(|(r, t)| {
                    matches!(
                        t,
                        Some(Drop::Target(
                            DropTarget::ItemListSlot { under: Some(u), .. } | DropTarget::Container(u)
                        )) if *u == item
                    )
                    .then(|| middle(*r))
                })
            }
        }
    }
}

impl Client {
    fn pointer(&mut self, (x, y): (f64, f64)) {
        self.event(HostEvent::CursorMoved { x, y });
        self.frame();
    }

    fn left(&mut self, pressed: bool) {
        self.event(HostEvent::MouseInput {
            button: MouseButton::Left,
            pressed,
        });
        self.frame();
    }
}

/// The middle of the drag plugin's window where it starts.
const DRAG_WINDOW: (f64, f64) = (320.0, 420.0);

impl Client {
    /// The drag plugin moves its window to stand centred on `at`, to two pixels.
    fn drag_window_to(&mut self, at: (f64, f64)) {
        #[allow(clippy::cast_possible_truncation)] // a few hundred pixels
        let steps = |d: f64| (d / 2.0).round() as i64;
        let (dx, dy) = (steps(at.0 - DRAG_WINDOW.0), steps(at.1 - DRAG_WINDOW.1));
        let host = self.host();
        for (n, more, less) in [(dx, "right", "left"), (dy, "down", "up")] {
            for _ in 0..n.abs() {
                host.run_command("test.drags", if n > 0 { more } else { less })
                    .expect("its command");
            }
        }
        self.frames(2);
    }
}

/// The bread dragged under `interface`, as the player drags it with the left button: from its tile
/// onto the plugin's window, standing over the apple, which takes it and nothing moves; then picked
/// up by the plugin from a press on its window, carried as the interface's own drag and let go on
/// the apple's tile, where the interface's own drop puts it in the apple's place in the pack.
fn bread_dragged_between_the_pack_and_a_plugins_window(interface: Interface) {
    const B: &str = "2147483744";
    let (mut c, _server) = carrying_bread(interface);
    let bread = c.tile(BREAD).expect("the bread's tile");
    let apple = c.tile(APPLE).expect("the apple's tile");
    c.drag_window_to(apple);
    c.pointer(bread);
    c.left(true);
    c.pointer((bread.0 - 10.0, bread.1 - 10.0));
    c.pointer((apple.0 + 4.0, apple.1 + 4.0));
    c.pointer(apple);
    assert_eq!(
        c.shell.carried(),
        Some(BREAD),
        "{interface:?}: the player carries the bread"
    );
    c.left(false);
    c.frames(3);
    assert_eq!(c.shell.carried(), None, "{interface:?}: let go");
    assert_eq!(
        c.console("test.drags"),
        [
            format!("carrying\t{B}"),
            format!("dropped\t{B}"),
            "carrying\tnil".to_owned()
        ],
        "{interface:?}: the plugin's window over the apple took the bread, and the client sent nothing"
    );

    c.host()
        .run_command("test.drags", "home")
        .expect("its command");
    c.host()
        .run_command("test.drags", "arm")
        .expect("its command");
    c.frames(2);
    c.pointer(DRAG_WINDOW);
    c.left(true);
    c.frames(3);
    assert_eq!(
        c.shell.carried(),
        Some(BREAD),
        "{interface:?}: the plugin's drag is on the pointer"
    );
    c.pointer((DRAG_WINDOW.0 - 10.0, DRAG_WINDOW.1 - 10.0));
    c.pointer(apple);
    c.left(false);
    c.frames(3);
    assert_eq!(c.shell.carried(), None, "{interface:?}: put down");
    assert_eq!(
        c.console("test.drags")[3..],
        [
            "drag".to_owned(),
            format!("carrying\t{B}"),
            format!("ended\t{B}\thost"),
            "sent\tInventory_PutItemInContainer".to_owned(),
            "carrying\tnil".to_owned()
        ],
        "{interface:?}: the interface's own drop put the bread in its new place"
    );
    c.finish();
}

/// Behaviour: plugins.immediate.every-interface-drags-items-between-its-windows-and-a-plugins-own
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_modern_an_item_is_dragged_between_the_pack_and_a_plugins_own_window() {
    bread_dragged_between_the_pack_and_a_plugins_window(Interface::Modern);
}

/// Behaviour: plugins.immediate.every-interface-drags-items-between-its-windows-and-a-plugins-own
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_classic_an_item_is_dragged_between_the_pack_and_a_plugins_own_window() {
    bread_dragged_between_the_pack_and_a_plugins_window(Interface::Classic);
}

/// Behaviour: plugins.immediate.every-interface-drags-items-between-its-windows-and-a-plugins-own
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_horizon_an_item_is_dragged_between_the_pack_and_a_plugins_own_window() {
    bread_dragged_between_the_pack_and_a_plugins_window(Interface::Horizon);
}

/// Behaviour: plugins.immediate.a-plugins-own-windows-take-no-input-while-the-host-covers-them
/// While the host's loading screen covers the interface, the plugins' windows of their own drawing
/// are not drawn and take no input: a press where the drag plugin's window stands reaches no
/// plugin window and focuses none; with the interface shown again, the same press does.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_plugins_own_window_takes_no_input_while_the_host_covers_the_interface() {
    let (mut c, _server) = carrying_bread(Interface::Modern);
    let focused = |c: &mut Client| {
        c.host()
            .immediate_dump()
            .lines()
            .any(|l| l.starts_with("focus "))
    };
    c.shell.host_hides_ui = true;
    c.click(DRAG_WINDOW);
    assert!(
        !focused(&mut c),
        "covered: the press reaches no plugin window"
    );
    c.shell.host_hides_ui = false;
    c.click(DRAG_WINDOW);
    assert!(
        focused(&mut c),
        "shown: the press focuses the plugin's window"
    );
    c.finish();
}

/// The player picks the bread up from its tile under `interface`, one frame at a time: the frame
/// after the one the interface picks it up on, the plugin's frame facts already say the pointer
/// carries it, as they do for an item a plugin puts on the pointer.
fn the_drag_fact_names_the_item_the_frame_after_the_pick_up(interface: Interface) {
    const B: &str = "2147483744";
    let (mut c, _server) = carrying_bread(interface);
    let bread = c.tile(BREAD).expect("the bread's tile");
    let before = c.console("test.drags").len();
    c.pointer(bread);
    c.left(true);
    let mut away = 0.0;
    while c.shell.carried().is_none() {
        away += 2.0;
        assert!(
            away <= 40.0,
            "{interface:?}: the player never picked the bread up"
        );
        c.pointer((bread.0 - away, bread.1 - away));
    }
    c.frame();
    assert_eq!(
        c.console("test.drags")[before..],
        [format!("carrying\t{B}")],
        "{interface:?}: the next frame's facts say the pointer carries the bread"
    );
    c.finish();
}

/// Behaviour: plugins.immediate.every-interface-drags-items-between-its-windows-and-a-plugins-own
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_modern_the_drag_fact_names_a_picked_up_item_the_next_frame() {
    the_drag_fact_names_the_item_the_frame_after_the_pick_up(Interface::Modern);
}

/// Behaviour: plugins.immediate.every-interface-drags-items-between-its-windows-and-a-plugins-own
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_classic_the_drag_fact_names_a_picked_up_item_the_next_frame() {
    the_drag_fact_names_the_item_the_frame_after_the_pick_up(Interface::Classic);
}

/// Behaviour: plugins.immediate.every-interface-drags-items-between-its-windows-and-a-plugins-own
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_horizon_the_drag_fact_names_a_picked_up_item_the_next_frame() {
    the_drag_fact_names_the_item_the_frame_after_the_pick_up(Interface::Horizon);
}

/// A drudge in front of the character: a creature the player may attack.
const DRUDGE: dereth_primitives::ObjectId = dereth_primitives::ObjectId(0x8000_0070);
/// A second one.
const SECOND_DRUDGE: dereth_primitives::ObjectId = dereth_primitives::ObjectId(0x8000_0071);
/// A lantern on the ground beside them: an item of no one's.
const LANTERN: dereth_primitives::ObjectId = dereth_primitives::ObjectId(0x8000_0072);

impl Server {
    /// A drudge, a creature the character may attack.
    fn drudge(&mut self, app: &mut CoreApp<NullHost>, id: dereth_primitives::ObjectId) {
        use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
        let mut create = ObjectCreatePayload {
            id,
            ..Default::default()
        };
        create.physicsdesc.timestamps.instance = 1;
        create.wdesc.name = "Drudge".to_owned();
        create.wdesc.wcid = 3;
        create.wdesc.obj_type = dereth_rules::weenie::item_type::CREATURE;
        create.wdesc.bitfield |= dereth_rules::weenie::bitfield::ATTACKABLE;
        self.message(app, Self::OBJECTS, &ItemCreateObject(create));
    }

    /// A lantern of no one's: a thing, not a creature, that cannot be attacked.
    fn lantern(&mut self, app: &mut CoreApp<NullHost>) {
        use dereth_protocol::objects::{ItemCreateObject, ObjectCreatePayload};
        let mut create = ObjectCreatePayload {
            id: LANTERN,
            ..Default::default()
        };
        create.physicsdesc.timestamps.instance = 1;
        create.wdesc.name = "Lantern".to_owned();
        create.wdesc.wcid = 2541;
        create.wdesc.obj_type = dereth_rules::weenie::item_type::MISC;
        self.message(app, Self::OBJECTS, &ItemCreateObject(create));
    }

    /// The answer to a health query: `object` is at full health.
    fn full_health(&mut self, app: &mut CoreApp<NullHost>, object: dereth_primitives::ObjectId) {
        self.stamp += 1;
        let bytes = dereth_protocol::events::pack_event(
            KUPO,
            self.stamp,
            &dereth_protocol::combat::CombatQueryHealthResponse {
                object,
                health: 1.0,
            },
        )
        .expect("the answer frames");
        self.send(app, Self::UI, bytes);
    }
}

/// A plugin that takes Kupo into the world as the account's characters arrive, as a program that
/// plays for the player does; selects the first or the second drudge, the lantern, or nothing, on
/// its commands; and says what the client asks the server about the selection's health.
const SELECTS: &str = r#"
on("session.pregame", function()
	task.spawn(function()
		print("entry", pawait(session.select_character("Kupo")))
	end)
end)
local drudges = {}
local lantern
on("world.object_created", function(e)
	if e.name == "Drudge" then
		table.insert(drudges, e.id)
	elseif e.name == "Lantern" then
		lantern = e.id
	end
end)
commands.add("first", "select the first drudge", function() act.select(drudges[1]) end)
commands.add("second", "select the second drudge", function() act.select(drudges[2]) end)
commands.add("lantern", "select the lantern", function() act.select(lantern) end)
commands.add("none", "select nothing", function() act.clear_selection() end)
messages.on("Combat_QueryHealth", function(m)
	if m.dir == "sent" then
		print("asked", m.fields.target)
	end
end)
"#;
const SELECTS_MANIFEST: &str = r#"id = "test.selects"
name = "Selects"
version = "1.0.0"
api = "0.9"
contexts = ["pregame", "world"]

[permissions]
"session.control" = "Logs Kupo in."
"act.interactive" = "Selects when asked."
"messages" = "Watches what you send."

[capabilities]
required = ["session.pregame"]
"#;

/// A desktop's plugin host that may enter the world, act and hear the message stream.
fn select_host() -> PluginHost {
    use dereth_plugin_api::HostCapability as C;
    let mut config = HostConfig::new(
        "dereth-desktop",
        vec![C::Core, C::SessionPregame, C::Messages],
    );
    config.limits.call_budget_ms = UNHURRIED_BUDGET_MS;
    let mut host = PluginHost::new(
        config,
        Box::new(dereth_plugin_lua::LuauEngine::dereth()),
        Box::new(dereth_plugin_host::StaticSource {
            packages: vec![Package {
                origin: "test.selects".to_owned(),
                files: [
                    (
                        "plugin.toml".to_owned(),
                        SELECTS_MANIFEST.as_bytes().to_vec(),
                    ),
                    ("main.lua".to_owned(), SELECTS.as_bytes().to_vec()),
                ]
                .into_iter()
                .collect(),
            }],
        }),
        Box::new(MemoryStorage::default()),
    );
    host.load_all();
    host
}

/// Under `interface`, the selecting plugin takes the character into the world from the character
/// list as it arrives, and two drudges and a lantern come into view.
fn in_world_with_drudges_and_a_lantern(interface: Interface, tag: &str) -> (Client, Server) {
    use dereth_client_contract::pregame::GamePhase;
    let (mut c, mut server) = Client::connecting(&format!("{tag}-{interface:?}"));
    c.install(select_host());
    c.choose(interface);
    server.character_list(&mut c.app);
    frames_until(&mut c, |c| phase(c) == GamePhase::EnteringWorld);
    server.ready(&mut c.app);
    c.frames(2);
    server.arrive(&mut c.app);
    frames_until(&mut c, |c| phase(c) == GamePhase::InWorld);
    server.drudge(&mut c.app, DRUDGE);
    server.drudge(&mut c.app, SECOND_DRUDGE);
    server.lantern(&mut c.app);
    c.frames(3);
    (c, server)
}

/// The classic interface's view in that world.
#[path = "classic_view_tests.rs"]
mod classic_view_tests;

/// The targets of the health queries the client has sent, as the selecting plugin heard them.
fn asked(c: &mut Client) -> Vec<String> {
    c.console("test.selects")
        .into_iter()
        .filter_map(|l| l.strip_prefix("asked\t").map(str::to_owned))
        .collect()
}

/// Under `interface`, the plugin takes the character into the world from the character list as
/// it arrives, then selects a drudge, another, and nothing, each answered by the server: the
/// client asks for each drudge's health once, as it is selected, and for none (id 0) once nothing
/// is, as it asks for the player's own selection under that interface. The modern interface, as
/// the final client's toolbar does, also tells the server to stop on the first drudge before it
/// asks about the second.
fn a_plugins_selection_asks_for_health(interface: Interface) {
    let (mut c, mut server) = in_world_with_drudges_and_a_lantern(interface, "selects");
    assert_eq!(
        asked(&mut c),
        Vec::<String>::new(),
        "{interface:?}: nothing selected yet"
    );
    for (command, answer) in [
        ("first", Some(DRUDGE)),
        ("second", Some(SECOND_DRUDGE)),
        ("none", None),
    ] {
        c.host()
            .run_command("test.selects", command)
            .expect("its command");
        c.frames(3);
        if let Some(drudge) = answer {
            server.full_health(&mut c.app, drudge);
            c.frames(3);
        }
    }
    let (first, second) = (DRUDGE.0.to_string(), SECOND_DRUDGE.0.to_string());
    let expected = if interface == Interface::Modern {
        vec![first, "0".to_owned(), second, "0".to_owned()]
    } else {
        vec![first, second, "0".to_owned()]
    };
    assert_eq!(
        asked(&mut c),
        expected,
        "{interface:?}: each drudge asked once as it was selected, and none once nothing was"
    );
    c.finish();
}

/// Behaviour: selection.query.what-the-client-asks-about-a-selected-thing-has-four-outcomes
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_modern_a_creature_a_plugin_selects_is_asked_for_its_health() {
    a_plugins_selection_asks_for_health(Interface::Modern);
}

/// Behaviour: selection.query.what-the-client-asks-about-a-selected-thing-has-four-outcomes
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_classic_a_creature_a_plugin_selects_is_asked_for_its_health() {
    a_plugins_selection_asks_for_health(Interface::Classic);
}

/// Behaviour: selection.query.what-the-client-asks-about-a-selected-thing-has-four-outcomes
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_horizon_a_creature_a_plugin_selects_is_asked_for_its_health() {
    a_plugins_selection_asks_for_health(Interface::Horizon);
}

/// Under `interface`, the plugin selects the lantern, then a drudge: the client asks nothing about
/// the lantern, a thing that is no creature, player or pet, and asks for the drudge's health once.
fn a_plugins_selection_of_an_item_asks_nothing(interface: Interface) {
    let (mut c, mut server) = in_world_with_drudges_and_a_lantern(interface, "selects-item");
    c.host()
        .run_command("test.selects", "lantern")
        .expect("its command");
    c.frames(3);
    assert_eq!(
        asked(&mut c),
        Vec::<String>::new(),
        "{interface:?}: the lantern is not asked about"
    );
    c.host()
        .run_command("test.selects", "first")
        .expect("its command");
    c.frames(3);
    server.full_health(&mut c.app, DRUDGE);
    c.frames(3);
    assert_eq!(
        asked(&mut c),
        vec![DRUDGE.0.to_string()],
        "{interface:?}: the drudge is asked about once"
    );
    c.finish();
}

/// Behaviour: selection.query.what-the-client-asks-about-a-selected-thing-has-four-outcomes
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_modern_an_item_a_plugin_selects_is_not_asked_for_its_health() {
    a_plugins_selection_of_an_item_asks_nothing(Interface::Modern);
}

/// Behaviour: selection.query.what-the-client-asks-about-a-selected-thing-has-four-outcomes
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_classic_an_item_a_plugin_selects_is_not_asked_for_its_health() {
    a_plugins_selection_of_an_item_asks_nothing(Interface::Classic);
}

/// Behaviour: selection.query.what-the-client-asks-about-a-selected-thing-has-four-outcomes
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_horizon_an_item_a_plugin_selects_is_not_asked_for_its_health() {
    a_plugins_selection_of_an_item_asks_nothing(Interface::Horizon);
}

/// Strength Other I, a creature spell cast at another.
const STRENGTH_OTHER: u32 = 1;

impl Server {
    /// The character's stance is magic, as the server says when it takes the character into it.
    fn magic_stance(&mut self, app: &mut CoreApp<NullHost>) {
        use dereth_protocol::qualities::{PrivateUpdate, QualitiesPrivateUpdateInt};
        const COMBAT_MODE: u32 = 0x28;
        const MAGIC: i32 = 8;
        self.message(
            app,
            Self::UI,
            &QualitiesPrivateUpdateInt(PrivateUpdate {
                sequence: 1,
                property_id: COMBAT_MODE,
                value: MAGIC,
            }),
        );
    }
}

/// A plugin that takes Kupo into the world as the account's characters arrive, casts Strength
/// Other I at the first drudge on its command, and says each chat line it hears with whose action
/// the line names: `own` its cast, `none` no action, `other` another.
const CASTS: &str = r#"
on("session.pregame", function()
	task.spawn(function()
		print("entry", pawait(session.select_character("Kupo")))
	end)
end)
local drudges = {}
on("world.object_created", function(e)
	if e.name == "Drudge" then
		table.insert(drudges, e.id)
	end
end)
local cast
commands.add("cast", "cast at the first drudge", function()
	cast = magic.cast(1, drudges[1]).id
end)
on("chat.line", function(e)
	local whose = e.action == nil and "none" or (e.action == cast and "own" or "other")
	print("line", e.type, e.text, whose)
end)
"#;
const CASTS_MANIFEST: &str = r#"id = "test.casts"
name = "Casts"
version = "1.0.0"
api = "0.9"
contexts = ["pregame", "world"]

[permissions]
"session.control" = "Logs Kupo in."
"act.interactive" = "Casts when asked."

[capabilities]
required = ["session.pregame"]
"#;

/// The client in the world as Kupo, under the modern interface alone, in magic stance beside a
/// drudge, with [`CASTS`] loaded.
fn casting_beside_a_drudge() -> (Client, Server) {
    use dereth_client_contract::pregame::GamePhase;
    use dereth_plugin_api::HostCapability as C;
    let (mut c, mut server) = Client::connecting_modern("casts");
    let mut config = HostConfig::new("dereth-desktop", vec![C::Core, C::SessionPregame]);
    config.limits.call_budget_ms = UNHURRIED_BUDGET_MS;
    let mut host = PluginHost::new(
        config,
        Box::new(dereth_plugin_lua::LuauEngine::dereth()),
        Box::new(dereth_plugin_host::StaticSource {
            packages: vec![Package {
                origin: "test.casts".to_owned(),
                files: [
                    ("plugin.toml".to_owned(), CASTS_MANIFEST.as_bytes().to_vec()),
                    ("main.lua".to_owned(), CASTS.as_bytes().to_vec()),
                ]
                .into_iter()
                .collect(),
            }],
        }),
        Box::new(MemoryStorage::default()),
    );
    host.load_all();
    c.install(host);
    server.character_list(&mut c.app);
    frames_until(&mut c, |c| phase(c) == GamePhase::EnteringWorld);
    server.ready(&mut c.app);
    c.frames(2);
    server.arrive(&mut c.app);
    frames_until(&mut c, |c| phase(c) == GamePhase::InWorld);
    server.drudge(&mut c.app, DRUDGE);
    server.magic_stance(&mut c.app);
    // The log-in's portal space holds the client busy until the world fades in, which a client
    // with no world drawn never sees: it is let go here, as the fade would.
    c.app.objects.world.magic.busy_count = 0;
    c.frames(3);
    (c, server)
}

/// The chat lines the plugin heard since `from`, each `<type>|<text>|<whose>`, but for the line
/// the log-in's portal space keeps printing in a client with no world drawn.
fn lines_heard(c: &mut Client, from: usize) -> Vec<String> {
    c.console("test.casts")[from..]
        .iter()
        .filter_map(|l| l.strip_prefix("line\t"))
        .filter(|l| !l.contains(dereth_client_runtime::teleport::PORTAL_SPACE_MESSAGE))
        .map(|l| l.replace('\t', "|"))
        .collect()
}

/// On the desktop client, a plugin's cast at a creature prints the spell bar's Casting line, and
/// the line reaches the plugin naming that cast; the player's own cast from the spell bar prints
/// the same line, naming no action.
///
/// Behaviour: plugins.chat.a-line-the-client-prints-for-a-plugins-action-names-the-action
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn on_the_desktop_a_plugins_casting_line_names_its_cast_and_the_players_names_none() {
    let (mut c, _server) = casting_beside_a_drudge();
    let before = c.console("test.casts").len();
    c.host()
        .run_command("test.casts", "cast")
        .expect("its command");
    c.frames(3);
    assert_eq!(
        lines_heard(&mut c, before),
        ["26|Casting Strength Other I|own"],
        "the plugin's cast: {:?}",
        c.console("test.casts")
    );
    let before = c.console("test.casts").len();
    let now = dereth_primitives::LocalTime(c.app.clock().local_time);
    let left = c.app.run_request(
        dereth_client_contract::UiRequest::CastSpell {
            spell_id: STRENGTH_OTHER,
        },
        now,
        &mut |_| {},
    );
    assert!(left.is_empty(), "the client carried the cast out: {left:?}");
    c.frames(3);
    assert_eq!(
        lines_heard(&mut c, before),
        ["26|Casting Strength Other I|none"],
        "the player's cast: {:?}",
        c.console("test.casts")
    );
    c.finish();
}

/// On the desktop client, the player's own cast from the spell bar with nothing selected, carried
/// out in the frame a plugin's cast goes out, prints its refusal naming no action, while the
/// plugin's Casting line names its cast.
///
/// Behaviour: plugins.chat.a-line-the-client-prints-for-a-plugins-action-names-the-action
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn on_the_desktop_the_players_line_in_the_frame_a_plugins_cast_goes_out_names_none() {
    let (mut c, _server) = casting_beside_a_drudge();
    let before = c.console("test.casts").len();
    c.app
        .submit_requests(vec![dereth_client_contract::UiRequest::CastSpell {
            spell_id: STRENGTH_OTHER,
        }]);
    c.host()
        .run_command("test.casts", "cast")
        .expect("its command");
    c.frames(3);
    assert_eq!(
        lines_heard(&mut c, before),
        [
            "26|You must select a suitable target before casting this spell|none",
            "26|Casting Strength Other I|own",
        ],
        "{:?}",
        c.console("test.casts")
    );
    c.finish();
}

/// The client's clock in the frame pace tests, in microseconds: the frame reads it, and the pacer
/// moves it on.
#[derive(Clone, Default)]
struct PaceClock(std::rc::Rc<std::cell::Cell<u64>>);

impl dereth_client_runtime::platform::clock::Clock for PaceClock {
    #[allow(clippy::cast_precision_loss)] // LINT-OK: a test's microseconds, exact in f64.
    fn monotonic_secs(&self) -> f64 {
        self.0.get() as f64 / 1e6
    }
    #[allow(clippy::cast_possible_truncation)] // LINT-OK: the millisecond counter wraps.
    fn tick_ms(&self) -> u32 {
        (self.0.get() / 1000) as u32
    }
    fn unix_time(&self) -> Option<std::time::Duration> {
        Some(std::time::Duration::from_secs(1_800_000_000))
    }
    fn utc_offset_secs(&self, _: i64) -> i32 {
        0
    }
}

/// The frame pace on [`PaceClock`]: each frame's own work takes two milliseconds of it, then the
/// frame limiter waits out the spacing it is asked for on it.
struct PacedOnTheClock {
    clock: PaceClock,
    limiter: dereth_client_runtime::platform::clock::FrameLimiter,
}

impl dereth_client_runtime::platform::clock::Pacer for PacedOnTheClock {
    fn frame_sleep(&mut self, spacing_us: u64) -> u64 {
        const FRAME_WORK_US: u64 = 2_000;
        let now = &self.clock.0;
        now.set(now.get() + FRAME_WORK_US);
        self.limiter
            .pace(spacing_us, &mut || now.get(), &mut |wait| {
                now.set(now.get() + wait);
            })
    }
}

/// The desktop's plugin host, counting the frames it runs.
#[derive(Debug)]
struct CountedHook {
    hook: PluginHook,
    steps: std::rc::Rc<std::cell::Cell<u64>>,
}

impl dereth_client_runtime::frame_hook::FrameHook for CountedHook {
    fn step(&mut self, frame: &mut dereth_client_runtime::frame_hook::HookFrame<'_>) {
        self.steps.set(self.steps.get() + 1);
        self.hook.step(frame);
    }
    fn wants_ticks(&self) -> bool {
        self.hook.wants_ticks()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// The client at its first screen on [`PaceClock`], paced as the desktop paces it, with the
/// plugin host over `packages` installed; its window is told what the window system tells it.
struct PacedClient {
    app: CoreApp<NullHost>,
    shell: ClientShell<NullHost>,
    clock: PaceClock,
    steps: std::rc::Rc<std::cell::Cell<u64>>,
}

/// How many frames ran, and how many of them were drawn, each a second of the client's clock.
#[derive(Debug, Clone, Copy)]
struct Rates {
    frames: f64,
    drawn: f64,
}

impl PacedClient {
    fn new(tag: &str, packages: Vec<Package>) -> Self {
        let state =
            std::env::temp_dir().join(format!("dereth-plugins-{tag}-{}", std::process::id()));
        let cfg = dereth_client_runtime::config::Config {
            headless: true,
            connect: false,
            sound: false,
            world: false,
            width: 800,
            height: 600,
            dat_dir: dereth_dat::testing::dat_dir(),
            preferences_file: state.join("prefs.ini"),
            ..Default::default()
        };
        let clock = PaceClock::default();
        let (read, paced) = (clock.clone(), clock.clone());
        let mut app = CoreApp::<NullHost>::bring_up_with_store(
            cfg,
            None,
            move |_| {
                Ok(dereth_client_runtime::app::Platform {
                    clock: Box::new(read),
                    pacer: Box::new(PacedOnTheClock {
                        clock: paced,
                        limiter: Default::default(),
                    }),
                    ..dereth_client_runtime::app::Platform::headless(800, 600)
                })
            },
            |_, _, _, _| {
                Ok(Box::new(
                    dereth_client_runtime::sim_present::SimPresentation::new(800, 600),
                ))
            },
        )
        .expect("real tables and a device-free presentation");
        let mut shell =
            ClientShell::with_window_events(app.window.raw_handle(), Default::default());
        app.start_shell(&mut shell).expect("real input and UI");
        let steps = std::rc::Rc::new(std::cell::Cell::new(0));
        app.install_frame_hook(Box::new(CountedHook {
            hook: PluginHook {
                host: plugin_host(packages),
            },
            steps: std::rc::Rc::clone(&steps),
        }));
        let mut c = Self {
            app,
            shell,
            clock,
            steps,
        };
        c.run(&[], 1.0);
        c
    }

    /// Whether a plugin is running and active.
    fn plugin_running(&self) -> bool {
        self.app
            .frame_hook()
            .and_then(|h| h.as_any().downcast_ref::<CountedHook>())
            .is_some_and(|h| h.hook.host.plugins().iter().any(|p| p.active))
    }

    /// The window system says `events`; then `secs` of the client's clock run, after the frame
    /// that takes them in. How many frames ran and were drawn a second over those.
    fn run(&mut self, events: &[HostEvent], secs: f64) -> Rates {
        for e in events {
            self.shell.queue_window_event(e.clone());
        }
        assert!(self.app.frame(&mut self.shell));
        let (start, steps, drawn) = (
            self.clock.0.get(),
            self.steps.get(),
            self.app.frames_drawn(),
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // LINT-OK: a test's few seconds, in microseconds.
        let end = start + (secs * 1e6) as u64;
        while self.clock.0.get() < end {
            assert!(self.app.frame(&mut self.shell));
        }
        #[allow(clippy::cast_precision_loss)] // LINT-OK: a test's counts and microseconds.
        let (ran, frames, drawn) = (
            (self.clock.0.get() - start) as f64 / 1e6,
            (self.steps.get() - steps) as f64,
            (self.app.frames_drawn() - drawn) as f64,
        );
        Rates {
            frames: frames / ran,
            drawn: drawn / ran,
        }
    }
}

/// Behaviour: frame.pace.while-a-plugin-runs-the-client-ticks-thirty-times-a-second-and-draws-at-its-limit
/// With a plugin running, the window in the background runs at least thirty frames a second and
/// draws about ten of them, the background limit's pace; minimized, it still runs thirty and
/// draws none.
///
/// Falsified by frames paced by the window's limit alone, ten a second in the background, which
/// is all a plugin got before; or by every tick drawn.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn in_the_background_a_running_plugin_ticks_thirty_times_a_second_and_the_window_draws_ten() {
    let mut c = PacedClient::new("ticks", vec![package("test.ticks", "", "")]);
    assert!(c.plugin_running(), "the plugin runs");
    let back = c.run(&[HostEvent::Focused(false)], 10.0);
    assert!(back.frames >= 29.5, "{back:?}: thirty frames a second");
    assert!(
        (9.5..=10.2).contains(&back.drawn),
        "{back:?}: about ten of them drawn"
    );
    let minimized = c.run(
        &[HostEvent::Resized {
            width: 0,
            height: 0,
        }],
        10.0,
    );
    assert!(
        minimized.frames >= 29.5,
        "{minimized:?}: thirty frames a second"
    );
    assert!(minimized.drawn == 0.0, "{minimized:?}: none drawn");
}

/// Behaviour: frame.pace.while-a-plugin-runs-the-client-ticks-thirty-times-a-second-and-draws-at-its-limit
/// With no plugin running, the window in the background runs and draws the same frames, about
/// ten a second, as the original client did.
///
/// Falsified by a client that ticks thirty times a second with no plugin to tick for.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn in_the_background_with_no_plugin_running_every_frame_is_drawn_about_ten_a_second() {
    let mut c = PacedClient::new("no-ticks", Vec::new());
    assert!(!c.plugin_running(), "no plugin runs");
    let back = c.run(&[HostEvent::Focused(false)], 10.0);
    assert!(
        (9.5..=10.2).contains(&back.frames),
        "{back:?}: about ten frames a second"
    );
    assert!(
        (back.frames - back.drawn).abs() < f64::EPSILON,
        "{back:?}: every one drawn"
    );
}

/// Behaviour: frame.pace.while-a-plugin-runs-the-client-ticks-thirty-times-a-second-and-draws-at-its-limit
/// With a plugin running, the active window draws every frame it runs: as fast as its frames go
/// with no limit, and sixty a second under a limit of sixty.
///
/// Falsified by a running plugin that leaves frames of the active window undrawn, or holds it to
/// the tick.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn in_the_active_window_a_running_plugin_leaves_every_frame_drawn() {
    use dereth_client_contract::options::frame_rate;
    let mut c = PacedClient::new("active", vec![package("test.ticks", "", "")]);
    assert!(c.plugin_running(), "the plugin runs");
    let active = c.run(&[HostEvent::Focused(true)], 5.0);
    assert!(
        active.frames > 100.0,
        "{active:?}: as fast as the frames go"
    );
    assert!(
        (active.frames - active.drawn).abs() < f64::EPSILON,
        "{active:?}: every one drawn"
    );
    frame_rate::register();
    assert!(store::set_value(
        frame_rate::MAX_FRAME_RATE,
        PrefValue::Int(60)
    ));
    let sixty = c.run(&[], 5.0);
    assert!(
        (59.0..=60.5).contains(&sixty.frames),
        "{sixty:?}: sixty frames a second"
    );
    assert!(
        (sixty.frames - sixty.drawn).abs() < f64::EPSILON,
        "{sixty:?}: every one drawn"
    );
}

/// Under every interface a plugin asks the player for a key in the host's own prompt and gives it
/// to an action, which then has it in the key map in use; a key given to one of its commands runs
/// the command; and Esc cancels the prompt.
/// Behaviour: plugins.bindings.under-every-interface-a-key-the-player-presses-in-the-hosts-prompt-goes-where-the-plugin-gives-it
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_every_interface_a_key_the_player_presses_in_the_hosts_prompt_goes_where_the_plugin_gives_it(
) {
    let mut c = Client::new("binds");
    c.install(plugin_host(vec![package_at_0_10("test.binds", BINDS)]));
    c.frames(3);
    for interface in [Interface::Horizon, Interface::Classic, Interface::Modern] {
        c.choose(interface);
        let before = c.console("test.binds").len();
        c.run("test.binds", "keys");
        let Some(q) = c.host().question() else {
            panic!("{interface:?}: no prompt: {:?}", c.console("test.binds"));
        };
        assert_eq!(q.title, "Press a key", "{interface:?}");
        c.press(F6);
        assert!(
            c.host().question().is_none(),
            "{interface:?}: the prompt is down"
        );
        c.frames(3);
        let said = c.console("test.binds")[before..].to_vec();
        assert_eq!(said.len(), 4, "{interface:?}: {said:?}");
        assert!(said[0].starts_with("pressed ") && said[0].len() > "pressed ".len());
        let name = said[0]["pressed ".len()..].to_owned();
        assert_eq!(said[2], "bound true", "{interface:?}");
        assert!(
            said[3]
                .split(' ')
                .nth(1)
                .is_some_and(|k| k.split(',').any(|k| k == name)),
            "{interface:?}: {said:?}"
        );
        assert!(
            c.keys_on("UseQuickSlot_5")
                .iter()
                .any(|k| k.control.offset() == 0x40),
            "{interface:?}: F6 is on the fifth shortcut"
        );

        let before = c.console("test.binds").len();
        c.run("test.binds", "cmdkey");
        c.press(F9);
        c.frames(3);
        assert_eq!(
            c.console("test.binds")[before..],
            ["go bound true"],
            "{interface:?}"
        );
        c.press(F9);
        c.frames(2);
        assert_eq!(
            c.console("test.binds")[before + 1..],
            ["go 1"],
            "{interface:?}: F9 ran /go 1"
        );

        let before = c.console("test.binds").len();
        c.run("test.binds", "keys");
        c.press(ESCAPE);
        c.frames(3);
        assert_eq!(
            c.console("test.binds")[before..],
            ["cancelled"],
            "{interface:?}: Esc cancelled the prompt"
        );
    }
    c.finish();
}

/// Under every interface a key a plugin gives goes into the file of that interface's own key map.
/// While the file is read-only the chat says once that the keys cannot be saved, naming it,
/// however many keys follow, and the file is left as it is.
/// Behaviour: plugins.bindings.a-key-a-plugin-gives-is-saved-in-the-shown-interfaces-key-map-or-the-player-is-told-once
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_key_a_plugin_gives_is_saved_in_the_shown_interfaces_key_map_or_the_player_is_told_once() {
    let mut c = Client::new("unsaved");
    c.install(plugin_host(vec![package_at_0_10("test.binds", BINDS)]));
    c.frames(3);
    std::fs::create_dir_all(&c.state).expect("the settings folder");
    for (interface, file) in [
        (
            Interface::Horizon,
            crate::input::horizon_scheme::HORIZON_KEYMAP_FILE,
        ),
        (Interface::Classic, crate::input::CLASSIC_KEYMAP_FILE),
        (Interface::Modern, crate::input::DEFAULT_KEYMAP_FILE),
    ] {
        c.choose(interface);
        let path = c.state.join(file);
        std::fs::write(&path, "left as it is").expect("a key map file");
        let writable = std::fs::metadata(&path).expect("its flags").permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&path, read_only).expect("made read-only");
        let before = c.told_of_unsaved_keys().len();
        c.run("test.binds", "keys");
        c.press(F6);
        c.frames(3);
        c.run("test.binds", "cmdkey");
        c.press(F9);
        c.frames(3);
        let told = c.told_of_unsaved_keys()[before..].to_vec();
        let left = std::fs::read_to_string(&path).expect("the file");
        std::fs::set_permissions(&path, writable).expect("made writable");
        assert_eq!(
            told,
            [format!(
                "Your keys can't be saved: the key map {file} is read-only."
            )],
            "{interface:?}"
        );
        assert_eq!(left, "left as it is", "{interface:?}");

        c.run("test.binds", "cmdkey");
        c.press(F7);
        c.frames(3);
        let input = c.shell.shared.input.as_ref().expect("the input");
        assert!(
            std::fs::read_to_string(&path).expect("the file")
                == input.manager.keymap.to_keymap_text(),
            "{interface:?}: {file} holds the keys in use"
        );
        assert_eq!(
            c.told_of_unsaved_keys().len(),
            before + 1,
            "{interface:?}: nothing to say of a key that was saved"
        );
    }
    c.finish();
}

/// While the host's prompt for a key is up, the key pressed reaches nothing else: a plugin's
/// hotkey on it does not run. The plugin reads that the key would be taken from that hotkey, and
/// once given to an action the hotkey has it no longer.
/// Behaviour: plugins.bindings.a-key-pressed-in-the-hosts-prompt-reaches-nothing-else-and-comes-off-a-hotkey-that-had-it
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_key_pressed_in_the_hosts_prompt_reaches_nothing_else_and_comes_off_a_hotkey_that_had_it() {
    let mut c = Client::new("binds-hotkey");
    c.install(plugin_host(vec![
        package("test.keys", KEYS, ""),
        package_at_0_10("test.binds", BINDS),
    ]));
    c.frames(3);
    c.run("test.binds", "keys");
    c.ctrl_f5();
    c.frames(3);
    assert!(
        c.console("test.keys").is_empty(),
        "the hotkey did not run: {:?}",
        c.console("test.keys")
    );
    let said = c.console("test.binds");
    assert_eq!(
        said.get(1).map(String::as_str),
        Some("check taken hk"),
        "{said:?}"
    );
    assert_eq!(
        said.get(2).map(String::as_str),
        Some("bound true"),
        "{said:?}"
    );
    c.ctrl_f5();
    assert!(
        c.console("test.keys").is_empty(),
        "the hotkey has the key no longer"
    );
    c.finish();
}

/// Under the modern and the Horizon interface, the Enter that sends a command typed in the chat
/// line, which brings up the host's prompt for a key, is not the key the prompt takes: let go
/// after the prompt is up, it was pressed before it, and the prompt takes the next key the player
/// presses and lets go of.
/// Behaviour: plugins.bindings.the-hosts-prompt-takes-only-a-key-pressed-while-it-is-up
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn the_enter_that_sends_a_typed_command_is_not_the_key_its_prompt_takes() {
    let mut c = Client::new("binds-enter");
    c.install(plugin_host(vec![package_at_0_10("test.binds", BINDS)]));
    c.frames(3);
    for interface in [Interface::Horizon, Interface::Modern] {
        c.choose(interface);
        let before = c.console("test.binds").len();
        // Enter opens the chat line and `/keys` is typed in it; Enter goes down again and sends
        // it, which brings the prompt up while the key is still down.
        c.press(ENTER);
        for (key, text) in [
            (Key::new(0xBF, 0x35), "/"),
            (Key::new(0x4B, 0x25), "k"),
            (Key::new(0x45, 0x12), "e"),
            (Key::new(0x59, 0x15), "y"),
            (Key::new(0x53, 0x1F), "s"),
        ] {
            c.event(HostEvent::KeyboardInput {
                key,
                pressed: true,
                text: Some(text.into()),
            });
            c.frame();
            c.key(key, false);
            c.frame();
        }
        c.key(ENTER, true);
        c.frames(3);
        assert!(
            c.host().question().is_some(),
            "{interface:?}: the prompt is up: {:?}",
            c.console("test.binds")
        );
        c.key(ENTER, false);
        c.frames(2);
        assert!(
            c.host().question().is_some(),
            "{interface:?}: letting go of Enter answered nothing: {:?}",
            c.console("test.binds")[before..].to_vec()
        );
        c.press(F6);
        c.frames(3);
        let said = c.console("test.binds")[before..].to_vec();
        assert_eq!(said.len(), 4, "{interface:?}: {said:?}");
        assert!(
            c.keys_on("UseQuickSlot_5")
                .iter()
                .any(|k| k.control.offset() == 0x40),
            "{interface:?}: F6 is on the fifth shortcut: {said:?}"
        );
        assert!(
            !c.keys_on("UseQuickSlot_5")
                .iter()
                .any(|k| k.control.offset() == 0x1C),
            "{interface:?}: Enter is not: {said:?}"
        );
    }
    c.finish();
}

/// A plugin reads a key by the name the shown interface's key page gives it: under the classic
/// interface, that page's own name, where the modern one names the same key the game's way.
/// Behaviour: plugins.bindings.a-key-is-named-as-the-shown-interfaces-key-page-names-it
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_key_is_named_as_the_shown_interfaces_key_page_names_it() {
    let mut c = Client::new("binds-names");
    c.install(plugin_host(vec![package_at_0_10("test.binds", BINDS)]));
    c.frames(3);
    let mut named = Vec::new();
    for interface in [Interface::Classic, Interface::Modern] {
        c.choose(interface);
        let before = c.console("test.binds").len();
        c.run("test.binds", "keys");
        c.press(SPACE);
        c.frames(3);
        let said = c.console("test.binds")[before..].to_vec();
        let name = said
            .first()
            .and_then(|l| l.strip_prefix("pressed "))
            .unwrap_or_else(|| panic!("{interface:?}: {said:?}"))
            .to_owned();
        assert!(
            said.last().is_some_and(|l| l
                .split(' ')
                .nth(1)
                .is_some_and(|k| k.split(',').any(|k| k == name))),
            "{interface:?}: bindings.of names it as the capture did: {said:?}"
        );
        named.push(name);
    }
    assert_eq!(
        named[0],
        dereth_classic_ui::keybindings::key_name(0x20),
        "the classic key page's name"
    );
    assert_ne!(
        named[0], named[1],
        "the modern interface names it otherwise"
    );
    c.finish();
}

/// Under every interface, a key on one action, captured for another, reads as taken from the first
/// by the check, and the bind says it took it from there: the two agree, and the first action has
/// the key no longer. (A key on the first shortcut, given to the third.)
/// Behaviour: plugins.bindings.under-every-interface-the-check-and-the-bind-agree-on-what-a-key-is-taken-from
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn under_every_interface_the_check_and_the_bind_agree_on_what_a_key_is_taken_from() {
    let mut c = Client::new("binds-move");
    c.install(plugin_host(vec![package_at_0_10("test.moves", MOVES)]));
    c.frames(3);
    let one = |k: &dereth_input::ControlChord| k.control.offset() == 0x02 && k.meta_mode == 0;
    // The fixed panels play with the modern interface's own keys.
    for interface in Interface::ALL.into_iter().filter(|i| i.windows_of() == *i) {
        c.choose(interface);
        assert!(
            c.keys_on("UseQuickSlot_1").iter().any(one),
            "{interface:?}: 1 is on the first shortcut"
        );
        let before = c.console("test.moves").len();
        c.run("test.moves", "third");
        c.press(ONE);
        c.frames(3);
        let said = c.console("test.moves")[before..].to_vec();
        assert_eq!(
            said.get(..2),
            Some(
                &[
                    "check taken UseQuickSlot_1".to_owned(),
                    "bind true UseQuickSlot_1".to_owned()
                ][..]
            ),
            "{interface:?}: {said:?}"
        );
        assert!(
            !c.keys_on("UseQuickSlot_1").iter().any(one),
            "{interface:?}: the first shortcut has 1 no longer"
        );
        assert!(
            c.keys_on("UseQuickSlot_3").iter().any(one),
            "{interface:?}: the third has it"
        );
    }
    c.finish();
}

/// A plugin's error line (chat type `0x1A`) shows in the game's status line in the middle of the
/// view, as the game's own errors do, under the modern and the classic interface; the main chat
/// window leaves it out, as it leaves out the game's. (Horizon shows that type at the top of the
/// screen from the chat lines it reads, a plugin's among them: its own test.)
/// Behaviour: plugins.chat.a-plugins-error-line-shows-in-the-status-line-under-the-modern-and-classic-interface
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads retail and classic interface data"
)]
fn a_plugins_error_line_shows_in_the_status_line_under_the_modern_and_classic_interface() {
    let mut c = Client::new("errs");
    c.install(plugin_host(vec![package("test.errs", ERRS, "")]));
    c.frames(3);
    for interface in [Interface::Modern, Interface::Classic] {
        c.choose(interface);
        let before = c.app.ui_context().hud().stats.spew_lines;
        c.run("test.errs", "err");
        c.frames(2);
        assert_eq!(
            c.app.ui_context().hud().stats.spew_lines - before,
            1,
            "{interface:?}: the status line took it"
        );
    }
    c.finish();
}
