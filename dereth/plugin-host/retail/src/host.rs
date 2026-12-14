//! The host itself, apart from the hooks: the plugin host stepped one frame at a time, the lines it
//! prints, and the commands its plugins claim.
//!
//! Each frame shows the plugins the game as the caller keeps it ([`Seen`]): the session (its
//! phase and the account's characters), the world and the player. What they print is handed back
//! for the chat, what they ask of the session is handed back to be done, and a command one of them
//! claims is kept from the client and reaches it at the next frame.

use std::path::Path;

use dereth_client_sdk::contract::chat::interface::ChatMessage;
use dereth_client_sdk::contract::{GameView, UiRequest};
use dereth_client_sdk::model::cmd::CommandInterp;
use dereth_client_sdk::model::World;
use dereth_client_sdk::plugin_api::HostCapability;
use dereth_client_sdk::plugin_disk::{DirFiles, DirSource, DirStorage};
use dereth_client_sdk::plugin_lua::LuauEngine;
use dereth_client_sdk::plugin_wasm::WasmEngine;
use dereth_client_sdk::plugins::gamedata::PluginGameData;
use dereth_client_sdk::plugins::{
    HostConfig, MemoryStorage, Package, PluginHost, PluginStorage, StaticSource,
};
use dereth_client_sdk::runtime::frame_hook::{
    claim_line, CameraKey, ExtensionCommand, HookFrame, NavRequest, Outcome, Places, ScreenFacts,
    SessionFacts, SessionRequest, WireMessage,
};
use dereth_plugin_net::ThreadNet;

/// The settings folder's folders the host keeps: the player's plugins, the stores, the plugins'
/// data folders (as the desktop names its own).
pub const PLUGINS_DIR: &str = "plugins";

/// The folder in the settings folder that holds the host's own files: its log and a test's
/// endpoint file. The plugins' folders and stores are the settings folder's own, which Dereth's
/// own client shares.
pub const OWN_DIR: &str = "retail";
pub const STORE_DIR: &str = "plugin-store";
pub const DATA_DIR: &str = "plugin-data";

/// The user agent the plugins' HTTPS requests carry.
pub(crate) const USER_AGENT: &str = concat!("dereth-plugins/", env!("CARGO_PKG_VERSION"));

/// The host's name, as plugins read it (`host.name`).
pub const HOST_NAME: &str = "dereth-retail";

/// The plugins a start hands the host to run outright: a test's own (`--plugin`), none for a
/// player's. The host comes with no plugin of its own; a player's are the ones they installed or
/// put in the settings folder, which it finds there and offers ([`Host::kept_in`]).
///
/// # Errors
/// A test's plugin would not read.
pub fn named(
    settings: &dereth_retail_start::settings::HostSettings,
) -> Result<Vec<Package>, String> {
    settings
        .plugins
        .iter()
        .map(|dir| package_in(dir).map_err(|e| format!("a test's plugin: {e}")))
        .collect()
}

/// The plugin in folder `dir`: every file in it and below, by its path from `dir` (`/` between
/// the parts), as a test's own plugin is handed to the host.
///
/// # Errors
/// The folder or a file in it would not read.
pub fn package_in(dir: &std::path::Path) -> Result<Package, String> {
    let mut files = std::collections::BTreeMap::new();
    let mut folders = vec![String::new()];
    while let Some(rel) = folders.pop() {
        let at = dir.join(&rel);
        let entries = std::fs::read_dir(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", at.display()))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            if entry.path().is_dir() {
                folders.push(path);
            } else {
                let bytes = std::fs::read(entry.path())
                    .map_err(|e| format!("{}: {e}", entry.path().display()))?;
                files.insert(path, bytes);
            }
        }
    }
    Ok(Package {
        origin: dir.display().to_string(),
        files,
    })
}

/// A line for the chat window: its text and the chat type it shows as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub chat_type: i32,
}

/// What one frame gave: the lines to show, the verbs the plugins claim from now on when they
/// changed, what the plugins asked of the session (entering the world, logging off), in order, and
/// their actions.
#[derive(Debug, Default)]
pub struct Frame {
    pub lines: Vec<Line>,
    pub verbs: Option<Vec<String>>,
    pub session: Vec<SessionRequest>,
    /// The plugins' actions, for Dereth's interaction step.
    pub requests: Vec<UiRequest>,
    /// Each action's mark, in the same order: who asked for it, for what it leads to (a selection
    /// it makes is the plugin's).
    pub request_marks: Vec<Option<dereth_client_sdk::contract::feedback::RequestTag>>,
    /// The plugins' movements, in order.
    pub nav: Vec<NavRequest>,
    /// The plugins' camera controls, each pressed or let go, in order.
    pub camera: Vec<(CameraKey, bool)>,
    /// The plugins' requests of the travel (plans, routes, journeys), in order.
    pub travel: Vec<dereth_client_sdk::runtime::travel::TravelRequest>,
    /// The plugins' sounds, decoded, in order.
    pub sounds: Vec<dereth_client_sdk::runtime::frame_hook::HookSound>,
}

/// The game a frame shows the plugins: the session, the world and the player, where things are,
/// and what came since the last frame: chat lines, the server's word on the player's requests, the
/// messages themselves, and whether the player moved the character themselves.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub facts: &'a SessionFacts,
    pub world: &'a World,
    pub view: &'a dyn GameView,
    pub places: &'a dyn Places,
    pub world_name: Option<&'a str>,
    pub account: Option<&'a str>,
    pub chat: &'a [ChatMessage],
    pub outcomes: &'a [Outcome],
    pub messages: &'a [WireMessage],
    pub player_input: bool,
    /// The game's clock, the server's time as the client keeps it, where it was read.
    pub server_time: Option<f64>,
    /// The client's window, where it was read: its size, and whether it is the one in use.
    pub screen: Option<&'a ScreenFacts>,
    /// The plugins' travel: the world's portals and places, and the game's own places.
    pub travel: Option<&'a crate::travel::RetailTravel>,
}

impl std::fmt::Debug for Seen<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Seen")
            .field("facts", self.facts)
            .field("chat", &self.chat.len())
            .field("outcomes", &self.outcomes.len())
            .field("messages", &self.messages.len())
            .field("player_input", &self.player_input)
            .field("server_time", &self.server_time)
            .finish_non_exhaustive()
    }
}

/// The plugin host.
#[derive(Debug)]
pub struct Host {
    plugins: PluginHost,
    table: CommandInterp,
}

impl Host {
    /// The host's own configuration, with the client's camera (`ui.camera`) offered where the
    /// client's camera control was found, the plugins' arrow (`overlay.arrow`) where the client's
    /// drawing of its interface was hooked, which it is drawn under, their marks and shapes in
    /// the world (`overlay.world`) where the world's part of the screen was found as well, their
    /// blips on the radar (`overlay.radar`) where the client's radar was found, and their points
    /// and lines on the map (`overlay.map`), and the player's presses on it (`map.clicks`), where
    /// the client's map was found.
    #[must_use]
    pub fn config_with(
        camera: bool,
        under_interface: bool,
        world: bool,
        radar: bool,
        map: bool,
    ) -> HostConfig {
        let mut config = Self::config();
        if camera {
            config.capabilities.push(HostCapability::UiCamera);
        }
        // The arrow, drawn under the client's interface where its drawing was hooked; and the
        // marks and shapes in the world, where the world's part of the screen was found too.
        if under_interface {
            config.capabilities.push(HostCapability::OverlayArrow);
            if world {
                config.capabilities.push(HostCapability::OverlayWorld);
            }
        }
        // The blips on the client's radar, drawn over the interface where the radar was found.
        if radar {
            config.capabilities.push(HostCapability::OverlayRadar);
        }
        // The points and lines on the client's map, drawn over the interface where the map was
        // found.
        if map {
            config.capabilities.push(HostCapability::OverlayMap);
            // The plugins hear the player's presses on that map.
            config.capabilities.push(HostCapability::MapClicks);
        }
        config
    }

    /// The host's own configuration: its name, its version and what it offers.
    #[must_use]
    pub fn config() -> HostConfig {
        let mut config = HostConfig::new(
            HOST_NAME,
            vec![
                HostCapability::Core,
                HostCapability::SessionPregame,
                HostCapability::Messages,
                HostCapability::UiWindow,
                HostCapability::UiHud,
                // The plugins' windows of their own drawing, and typed text into them
                // ([`crate::immediate`]).
                HostCapability::UiImmediate,
                HostCapability::UiImmediateText,
                // The character's contracts as the client's own tracker keeps them, and the
                // server's quest list asked for in the chat.
                HostCapability::Quests,
                HostCapability::QuestsFlags,
                HostCapability::NavMoveto,
                // Routes walked through the plugins' own places (`nav.move_along`), and journeys
                // planned and carried out by the travel ([`crate::travel`]).
                HostCapability::NavJourney,
                // Walking routes, where a place is and a dungeon's rooms, planned over the land
                // read from the data files ([`crate::travel`]). Lines of sight, rays, straight
                // walks and places to stand answer that the host cannot tell: it keeps no world
                // of bodies to look through.
                HostCapability::NavPath,
                // The plugins' own HTTPS, off the client's thread ([`ThreadNet`]), for every
                // plugin this host loads.
                HostCapability::NetHttp,
                // Messages between the player's clients on this machine, over loopback
                // ([`crate::peers`]).
                HostCapability::PeersLocal,
                // The status board between the plugins this host runs.
                HostCapability::Status,
                // The shortcut bar: the player's from the character's description, and each
                // change the client sends as the player drops something on it or takes it off.
                HostCapability::Toolbar,
            ],
        );
        config.version = env!("CARGO_PKG_VERSION").to_owned();
        // Who changed the selection: the player, where the client selected while it handled the
        // player's press in the window's procedure; a plugin, where its action asked; else the
        // client itself.
        config.selection_source = true;
        config
    }

    /// A host running `packages`, loaded at its first frame.
    #[must_use]
    pub fn new(packages: Vec<Package>) -> Self {
        Self::with_config(packages, Self::config(), |p| p)
    }

    /// A host running `packages` under `config`, its plugin host given to `shape` before they
    /// load; it keeps nothing on disk.
    #[must_use]
    pub fn with_config(
        packages: Vec<Package>,
        config: HostConfig,
        shape: impl FnOnce(PluginHost) -> PluginHost,
    ) -> Self {
        Self::made(packages, config, Box::new(MemoryStorage::default()), shape)
    }

    /// A host running `packages` under `config`, keeping what it keeps on disk in the settings
    /// folder `folder`, as the desktop keeps its own: the plugins the player puts in its
    /// `plugins` folder found there (each off until the player enables it in the plugin panel),
    /// the plugins' stores and the host's own record of what the player enabled in
    /// `plugin-store`, and each plugin's data folder in `plugin-data/<id>`. With no folder it
    /// keeps nothing on disk and finds no plugins there. The plugins in `offered` (the launcher's
    /// installs) are found too, each enabled the first time the host sees it, as the desktop
    /// offers them.
    ///
    /// With `data`, the plugins read the game's data through it (`game.data`), from their first
    /// load on.
    #[must_use]
    pub fn kept_in(
        packages: Vec<Package>,
        config: HostConfig,
        folder: Option<&Path>,
        offered: &[std::path::PathBuf],
        data: Option<Box<dyn PluginGameData>>,
    ) -> Self {
        let offered = offered.to_vec();
        let with_data = |p: PluginHost| {
            let p = p.with_offered(Box::new(DirSource::new(offered)));
            match data {
                Some(d) => p.with_game_data(d),
                None => p,
            }
        };
        let Some(folder) = folder else {
            return Self::with_config(packages, config, with_data);
        };
        let found = folder.join(PLUGINS_DIR);
        let _ = std::fs::create_dir_all(&found);
        let storage = Box::new(DirStorage {
            root: folder.join(STORE_DIR),
        });
        Self::made(packages, config, storage, |p| {
            with_data(p)
                .with_files(Box::new(DirFiles {
                    root: folder.join(DATA_DIR),
                }))
                .with_found(Box::new(DirSource::new(vec![found])))
        })
    }

    fn made(
        packages: Vec<Package>,
        config: HostConfig,
        storage: Box<dyn PluginStorage>,
        shape: impl FnOnce(PluginHost) -> PluginHost,
    ) -> Self {
        // Lua plugins in Luau, compiled ones in the interpreter, as the desktop runs them.
        let mut plugins = shape(
            PluginHost::new(
                config,
                Box::new(LuauEngine::dereth()),
                Box::new(StaticSource { packages }),
                storage,
            )
            .with_engine(Box::new(WasmEngine::interpreted()))
            .with_net(Box::new(ThreadNet::new(USER_AGENT))),
        );
        // The windows are drawn over the client, and the toasts with them.
        plugins.set_windows_shown(true);
        plugins.load_all();
        Self {
            plugins,
            table: CommandInterp::new(),
        }
    }

    /// One frame at `now` (seconds on the caller's steady clock) over the game `seen`, with the
    /// commands claimed since the last one.
    pub fn frame(&mut self, now: f64, typed: &[ExtensionCommand], seen: Seen<'_>) -> Frame {
        let mut frame = HookFrame::new(
            seen.view,
            seen.world,
            &self.table,
            seen.server_time.unwrap_or(now),
            now,
            seen.chat,
            typed,
        )
        .with_screen(seen.screen)
        .with_outcomes(seen.outcomes)
        .with_messages(seen.messages)
        .with_session(seen.world_name, seen.account)
        .with_pregame(seen.facts)
        .with_places(seen.places);
        if let Some(t) = seen.travel {
            frame = frame
                .with_travel(t.status(), t.store())
                .with_world_places(t.places())
                .with_map_places(t.map_places());
        }
        let mut frame = frame
            // The player's own movement comes first; the server's control of the character is not
            // read from the client.
            .with_control(seen.player_input, false);
        self.plugins.step(&mut frame);
        let mut out = frame.into_output();
        let (requests, request_marks) = out.take_marked_requests().into_iter().unzip();
        Frame {
            lines: out
                .printed
                .into_iter()
                .map(|m| Line {
                    text: m.body,
                    chat_type: i32::from(m.ty),
                })
                .collect(),
            verbs: out.verbs,
            session: out.session,
            requests,
            request_marks,
            nav: out.nav,
            camera: out.camera,
            travel: out.travel,
            sounds: out.sounds,
        }
    }

    /// The plugin host.
    #[must_use]
    pub fn plugins(&self) -> &PluginHost {
        &self.plugins
    }

    /// Whether a plugin reads the messages, so the frame should carry them.
    #[must_use]
    pub fn wants_messages(&self) -> bool {
        self.plugins.wants_messages()
    }

    /// The plugin host, for the player's input on its windows.
    pub fn plugins_mut(&mut self) -> &mut PluginHost {
        &mut self.plugins
    }

    /// The plugin host, given up.
    #[must_use]
    pub fn into_plugins(self) -> PluginHost {
        self.plugins
    }
}

/// The commands the plugins claim, and the lines typed for them not yet handed to a frame: what
/// the client's thread reads when the player enters a line, apart from the host.
#[derive(Debug)]
pub struct Claims {
    verbs: Vec<String>,
    table: CommandInterp,
    typed: Vec<ExtensionCommand>,
}

impl Default for Claims {
    fn default() -> Self {
        Self {
            verbs: Vec::new(),
            table: CommandInterp::new(),
            typed: Vec::new(),
        }
    }
}

impl Claims {
    /// The verbs claimed from now on.
    pub fn set_verbs(&mut self, verbs: Vec<String>) {
        self.verbs = verbs;
    }

    /// A line entered in the chat bar: whether a plugin claims it, in which case the client is
    /// not to act on it. A claimed line reaches its plugin at the next frame. A verb that is one
    /// of the client's own commands is never claimed.
    pub fn claim(&mut self, line: &str) -> bool {
        match claim_line(line, &self.verbs, &self.table) {
            Some(c) => {
                self.typed.push(c);
                true
            }
            None => false,
        }
    }

    /// The claimed lines not yet handed to a frame, oldest first.
    pub fn take(&mut self) -> Vec<ExtensionCommand> {
        std::mem::take(&mut self.typed)
    }
}
