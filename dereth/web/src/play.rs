//! The playable client: the client shell's application and front end -- the modern UI, the scene
//! drawing, the input pipeline -- on the browser's host ([`WebHost`]). The data files come in
//! already open, the graphics device is the one the page prepared (`dereth_render::wgpu`), the
//! window is the canvas, and the connection is the runtime's socket-free endpoint fed by the page's
//! WebSocket (a server's own endpoint, or `dereth-web-relay` on the player's machine).
//!
//! The page queues its events here in the shell's terms ([`HostEvent`]), calls
//! [`Play::frame`] once an animation frame, and carries [`Play::receive`] and
//! [`Play::take_messages`] to and from the WebSocket. Everything between is the client shell's.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use dereth_client_runtime::app::Platform;
use dereth_client_runtime::config::Config;
use dereth_client_runtime::net::ClientNetwork;
use dereth_dat::RetailDatStore;
use dereth_primitives::LocalTime;

use crate::frame;
use crate::host::clock::{FramePaced, SystemClock};
use crate::host::dialog::SystemDialog;
use crate::host::window::{
    key_code_from_dom, key_from_key_code, HostEvent, Page, PageSize, WebWindow, WindowEvents,
};
use crate::host::WebHost;

/// The client shell's application, on the browser's host.
pub type App = dereth_client_shell::app::App<WebHost>;

/// The server as the client addresses it. The WebSocket's far end alone knows where the server is
/// and sends only there, so the client needs its ports and not its address: a host name, which a
/// browser cannot look up, is given the loopback address with its port kept.
fn nominal_host(host: &str) -> String {
    let spec = dereth_client_net::socket::parse_host_spec(host, 9000);
    if spec.host.parse::<std::net::Ipv4Addr>().is_ok() {
        host.to_string()
    } else {
        format!("127.0.0.1:{}", spec.port)
    }
}

/// A cursor image for the page: RGBA rows and the point within it that is the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub hot_x: u32,
    pub hot_y: u32,
}

/// The playable client, connected over the page's WebSocket.
pub struct Play {
    app: App,
    events: WindowEvents,
    page: Rc<Page>,
    server: IpAddr,
    frames: u64,
    /// How many players the world last said it has, until the page takes it.
    world_players: Rc<std::cell::Cell<Option<u32>>>,
    /// The cursor [`Play::cursor_change`] last returned.
    cursor_shown: Option<(dereth_primitives::DataId, i32, i32)>,
    /// The reading of what the world's server publishes.
    published: crate::published::Reading,
}

impl std::fmt::Debug for Play {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Play")
            .field("server", &self.server)
            .field("frames", &self.frames)
            .finish_non_exhaustive()
    }
}

/// Where the page holds the data files: a name only, never opened, because the store is already
/// open.
const DATS_HELD_BY_THE_PAGE: &str = "dats-held-by-the-page";

/// The configuration a world's words give (`world_args`: what the launcher puts on the desktop
/// client's command line about the world, `--era`, `--era-features`, `--heritages`, `--world-base`,
/// `--logon-version`, `--world-profile`), read with the desktop client's own parser, with the
/// world's overlay kept in `overlay` (a folder in the browser's storage) when there is one.
///
/// # Errors
/// Words the parser refuses, as it would refuse them on the desktop's command line.
pub fn world_config(world_args: &[String], overlay: Option<PathBuf>) -> Result<Config, String> {
    let mut cfg = Config {
        dat_dir: PathBuf::from(DATS_HELD_BY_THE_PAGE),
        connect: false,
        overlay_dat_dir: overlay,
        ..Config::default()
    };
    cfg.apply_args(world_args).map_err(|e| e.to_string())?;
    Ok(cfg)
}

impl Play {
    /// Bring the client up over `store` in a `width` by `height` canvas on a page of `page`
    /// ([`Self::set_page`]) whose render scale starts at `render_scale` percent (the front
    /// page's choice; [`Self::render_scale`]), on the device `dereth_render::wgpu::install`
    /// prepared, and start logging in to `host` as `account`.
    /// `world_args` are what the launcher tells the desktop client about the world on its command
    /// line (its era and systems, the set its world is drawn from, its logon version and rules;
    /// [`world_config`]), `overlay` the folder in the browser's storage the world's overlay is
    /// kept in, when one is kept, and `server` the WebSocket address the worker plays over.
    ///
    /// # Errors
    /// A startup step the client treats as fatal, no prepared device, words about the world the
    /// parser refuses, or a host the connection refuses.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        store: Arc<RetailDatStore>,
        host: &str,
        account: &str,
        password: &str,
        sequence: u32,
        width: u32,
        height: u32,
        page: PageSize,
        render_scale: u32,
        world_args: &[String],
        overlay: Option<PathBuf>,
        server: &str,
    ) -> Result<Self, String> {
        let preferences_file = crate::settings::preferences_file();
        let mut cfg = Config {
            account: account.to_lowercase(),
            account_as_typed: account.to_string(),
            host: host.to_string(),
            // Never opened: the store is already open.
            dat_dir: PathBuf::from(DATS_HELD_BY_THE_PAGE),
            // The WebSocket is the connection, attached below; bring-up must not open a socket.
            connect: false,
            headless: false,
            frames: None,
            width,
            height,
            preferences_file: preferences_file.clone(),
            // A player whose settings name no interface starts in the new player's, as on the
            // desktop.
            new_player_interface: Some(dereth_client_contract::options::interface::NEW_PLAYER),
            overlay_dat_dir: overlay,
            ..Config::default()
        };
        // The saved profile, read where the host keeps the client's files, as the desktop client
        // reads it before anything else starts; then the words about the world over it, as the
        // desktop client reads its command line over its profile.
        cfg.apply_preferences(&dereth_client_runtime::config::Preferences::load(
            &preferences_file,
        ));
        cfg.apply_args(world_args).map_err(|e| e.to_string())?;
        let logon_version = cfg.logon_version.clone();
        // What the world publishes, read from its status; for a world with none, the place
        // package of its era once a relay it plays through says it serves one.
        let published = crate::published::Reading::new(
            cfg.world_status.as_deref(),
            server,
            cfg.era.unwrap_or_default(),
        );
        // The world is built where the server puts the player, so it waits for world entry, as
        // the desktop client's does when it connects. The profile's scene policy, with the
        // browser's one difference: the WebSocket is not the runtime's socket connection, so the
        // connected client's streaming budget is asked for explicitly (it keeps the portal tunnel
        // animating). A device that cannot compose landscape surfaces or splat them (WebGL 2)
        // says so, and the scene composes them on the CPU.
        let mut scene = cfg.scene_config();
        scene.stream_budget = Some(std::time::Duration::from_millis(4));
        // The host's answers the runtime cannot compute itself, as the desktop bring-up installs
        // them.
        dereth_client_shell::hud::install_platform::<WebHost>();
        <WebHost as dereth_client_shell::platform::host::Host>::install_default_output();
        let page = Page::new(page, (width, height), render_scale);
        let window_page = Rc::clone(&page);
        let events = WindowEvents::default();
        let world_players = Rc::new(std::cell::Cell::new(None));
        let mut app = App::bring_up_with_store(
            cfg,
            Some(store),
            Rc::clone(&events),
            move |_| {
                Ok(Platform {
                    window: Box::new(WebWindow::new(window_page)),
                    clock: Box::new(SystemClock::new()),
                    pacer: Box::new(FramePaced),
                    dialog: Box::new(SystemDialog),
                })
            },
            |_, client_w, client_h, cfg| {
                let mut renderer = dereth_client_shell::gpu::Renderer::new(
                    None, client_w, client_h,
                )
                .map_err(|e| dereth_client_runtime::app::StartupError::Device {
                    cause: format!("graphics engine: {e}"),
                })?;
                renderer.set_gamma(cfg.render.screen_brightness);
                renderer.set_presentation_sync(false, cfg.display.sync_to_refresh);
                tracing::info!("graphics backend on {}", renderer.adapter_name());
                Ok(Box::new(renderer))
            },
        )
        .map_err(|e| e.to_string())?;
        // A world whose data the client refuses at the start is never connected to: the page
        // says why where the player chose it.
        if let Some(why) = app.world_refused() {
            return Err(why.to_owned());
        }
        app.start_shell().map_err(|e| e.to_string())?;
        app.defer_static_scene(scene);
        let mut net = ClientNetwork::new(&nominal_host(host), 9000, account, password, sequence)
            .map_err(|e| e.to_string())?;
        // Before the first login request goes: a world whose server wants another logon version
        // is sent that one, as the desktop client sends it.
        net.set_logon_version(&logon_version);
        let server = net.logon_addr().ip();
        let told = Rc::clone(&world_players);
        app.on_world_players(Box::new(move |players| told.set(Some(players))));
        app.attach_relay_network(net)
            .map_err(|_| "the client already has a connection".to_string())?;
        // The page has the focus when the client starts; a window that has not been told so is
        // minimised to the runtime, which paces it at ten frames a second.
        events.borrow_mut().push(HostEvent::Focused(true));
        // Nothing is held, and no button down, from an earlier run on the page.
        crate::host::pointer::with_page_lock(|lock| *lock = Default::default());
        Ok(Self {
            app,
            events,
            page,
            server,
            frames: 0,
            world_players,
            cursor_shown: None,
            published,
        })
    }

    fn net(&mut self) -> Option<&mut ClientNetwork> {
        self.app.replay_network_mut()
    }

    /// One message from the WebSocket, delivered at the application's current time.
    pub fn receive(&mut self, message: &[u8]) {
        let now = LocalTime(self.app.clock().local_time);
        let server = self.server;
        if let (Some((port, datagram)), Some(net)) = (frame::decode(message), self.net()) {
            net.feed(datagram, SocketAddr::new(server, port), now);
        }
    }

    /// One whole frame of the client, drawn. `false` when the client has shut itself down. A
    /// canvas that fills the page and has not yet followed a change of the page's size or of the
    /// render scale does first: the client is told its window was resized.
    pub fn frame(&mut self) -> bool {
        if let Some((width, height)) = self.page.follow() {
            self.event(HostEvent::Resized { width, height });
        }
        self.frames += 1;
        self.app.frame()
    }

    /// This frame's turn at reading what the world's server publishes (its portal table and its
    /// places), for the client's map and its journeys: the answers the worker has (`next`, an
    /// empty one when it has no more), each document taken in at the client's next frame; then
    /// the request for the worker to start now, by its number and address. See
    /// [`crate::published`].
    pub fn published_step(&mut self, next: impl FnMut() -> String) -> Option<(u32, String)> {
        if !self.published.reading() {
            return None;
        }
        let now = self.app.clock().local_time;
        self.published
            .step(now, next, &self.app.published, &self.app.hinted)
    }

    /// A text message from the server's WebSocket: only a relay's place notice means anything
    /// ([`crate::published::Reading::text`]).
    pub fn receive_text(&mut self, message: &str) {
        self.published.text(message);
    }

    /// How many players the world said it has at login, once each time it says so.
    pub fn take_world_players(&mut self) -> Option<u32> {
        self.world_players.take()
    }

    /// Everything the connection wants sent, framed for the WebSocket.
    pub fn take_messages(&mut self) -> Vec<Vec<u8>> {
        self.net().map_or_else(Vec::new, |net| {
            net.take_outgoing()
                .into_iter()
                .map(|(bytes, to)| frame::encode(to.port(), &bytes))
                .collect()
        })
    }

    /// The client's cleanup, in its order: the keymap and the preferences saved, the connection
    /// closed and the interface taken down. Log off first ([`Self::log_off`]) and send what that
    /// queues: the cleanup's own goodbye goes out with the connection it closes.
    pub fn shut_down(mut self) -> dereth_client_runtime::shutdown::CleanupLog {
        crate::plugins::flush(&mut self.app);
        self.app.shutdown()
    }

    /// Run `packages` as plugins, from the next frame on.
    pub fn install_plugins(
        &mut self,
        packages: Vec<dereth_client_sdk::plugins::Package>,
        extras: crate::plugins::Extras,
    ) {
        crate::plugins::install(&mut self.app, packages, extras);
    }

    /// The session's will, framed for the WebSocket: the log-off's datagrams, for its far end to
    /// send if the page goes away before it can log off. The same until the connections change.
    pub fn will(&mut self) -> Vec<u8> {
        let goodbye = self.net().map(|n| n.goodbye()).unwrap_or_default();
        let datagrams: Vec<(u16, Vec<u8>)> = goodbye
            .into_iter()
            .map(|(bytes, to)| (to.port(), bytes))
            .collect();
        frame::encode_will(&datagrams)
    }

    /// Log off; the goodbye is in the next [`Self::take_messages`].
    pub fn log_off(&mut self) {
        if let Some(net) = self.net() {
            net.log_off_server();
        }
    }

    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The size the client draws at: the canvas's drawing buffer. In full screen it is the page's
    /// own pixels at the render scale; else the size the client chose (800 by 600 for the screens
    /// before the world under the modern and classic interfaces, and the display preference out of
    /// full screen in the world). The page scales the canvas to fit and maps the pointer by it.
    #[must_use]
    pub fn client_size(&self) -> (u32, u32) {
        self.app.present.size()
    }

    /// Queue one host event for the next frame.
    pub fn event(&mut self, event: HostEvent) {
        self.events.borrow_mut().push(event);
    }

    /// The pointer moved to `(x, y)` in canvas pixels.
    pub fn pointer_move(&mut self, x: f64, y: f64) {
        self.pointer_move_by(x, y, (0.0, 0.0), None);
    }

    /// The pointer moved to `(x, y)` in canvas pixels, the mouse by `movement` (canvas pixels),
    /// with the buttons `buttons` down when the page says (its `buttons` bits). While the client
    /// holds the pointer for a camera drag the movement is the mouse's
    /// ([`crate::host::pointer`]), and a button the page never said was let go of is let go of.
    pub fn pointer_move_by(&mut self, x: f64, y: f64, movement: (f64, f64), buttons: Option<u16>) {
        let events =
            crate::host::pointer::with_page_lock(|lock| lock.moved((x, y), movement, buttons));
        for event in events {
            self.event(event);
        }
    }

    /// Pointer button `button` (the page's numbering: 0 left, 1 middle, 2 right, 3 back,
    /// 4 forward) went down or up.
    pub fn pointer_button(&mut self, button: u16, pressed: bool) {
        crate::host::pointer::with_page_lock(|lock| lock.button(button, pressed));
        let button = crate::host::pointer::page_button(button);
        self.event(HostEvent::MouseInput { button, pressed });
    }

    /// Whether the page is to lock the pointer to the canvas (`Some(true)`) or unlock it
    /// (`Some(false)`) for a camera drag, once each time the client's hold changes.
    #[must_use]
    pub fn pointer_lock_request(&self) -> Option<bool> {
        crate::host::pointer::with_page_lock(crate::host::pointer::PageLock::take_request)
    }

    /// The wheel turned `notches` detents, away from the player positive.
    pub fn wheel(&mut self, notches: f32) {
        self.event(HostEvent::MouseWheel { notches });
    }

    /// The key the page's `KeyboardEvent.code` names went down or up, typing `text`. `false` for a
    /// key the client's tables do not know, which the page may then keep for itself.
    pub fn key(&mut self, code: &str, pressed: bool, text: Option<String>) -> bool {
        let Some(key) = key_code_from_dom(code).and_then(key_from_key_code) else {
            return false;
        };
        self.event(HostEvent::KeyboardInput { key, pressed, text });
        true
    }

    /// Alt went down or up.
    pub fn alt(&mut self, held: bool) {
        self.event(HostEvent::ModifiersChanged { alt: held });
    }

    /// The canvas gained or lost the focus.
    pub fn focus(&mut self, gained: bool) {
        self.event(HostEvent::Focused(gained));
    }

    /// The page is now `page`, in the device's own pixels. A canvas that fills the page follows it
    /// at the next frame.
    pub fn set_page(&mut self, page: PageSize) {
        self.page.set(page);
    }

    /// The share of the page's pixels the client draws while it fills the page, in percent: the
    /// front page's choice at first, and the one a Client Options page made after, which the page
    /// keeps for the next visit.
    #[must_use]
    pub fn render_scale(&self) -> u32 {
        dereth_client_contract::options::render_scale::percent()
    }

    /// The cursor the interface last set, when it differs from the last one this returned: its
    /// image as RGBA rows and its hotspot, for the page to show over the canvas.
    pub fn cursor_change(&mut self) -> Option<CursorImage> {
        let (did, hot_x, hot_y) = self.app.ui()?.ui.last_cursor?;
        if self.cursor_shown == Some((did, hot_x, hot_y)) {
            return None;
        }
        self.cursor_shown = Some((did, hot_x, hot_y));
        let image = dereth_scene::textures::TextureStore::new(&self.app.store)
            .bgra8(did)
            .ok()?;
        Some(CursorImage {
            width: image.width,
            height: image.height,
            rgba: image
                .pixels
                .iter()
                .flat_map(|[b, g, r, a]| [*r, *g, *b, *a])
                .collect(),
            hot_x: u32::try_from(hot_x).unwrap_or(0),
            hot_y: u32::try_from(hot_y).unwrap_or(0),
        })
    }

    /// The patch stream the client is reading over a second WebSocket to the server, by its
    /// number; 0 when it reads none. The page closes a connection it holds for any other.
    #[must_use]
    pub fn patch_stream(&self) -> u32 {
        self.app
            .bulk_feed
            .as_ref()
            .map_or(0, dereth_client_runtime::bulk_patch::BulkFeed::id)
    }

    /// Once for each stream: the hello the page sends when the stream's connection opens.
    pub fn take_patch_hello(&mut self) -> Option<Vec<u8>> {
        self.app
            .bulk_feed
            .as_mut()?
            .take_open()
            .map(|(_, hello)| hello)
    }

    /// The stream numbered `id`, if the client still reads it.
    fn patch_feed(&mut self, id: u32) -> Option<&mut dereth_client_runtime::bulk_patch::BulkFeed> {
        self.app.bulk_feed.as_mut().filter(|f| f.id() == id)
    }

    /// One message from the connection of the stream numbered `id`.
    pub fn patch_bytes(&mut self, id: u32, bytes: &[u8]) {
        if let Some(f) = self.patch_feed(id) {
            f.push(bytes);
        }
    }

    /// What the page is to grant the server on the stream numbered `id` now, if anything.
    pub fn take_patch_grant(&mut self, id: u32) -> Option<u32> {
        self.patch_feed(id)?.take_grant()
    }

    /// The connection of the stream numbered `id` closed, or could not open, for `reason`.
    pub fn patch_closed(&mut self, id: u32, reason: &str) {
        if let Some(f) = self.patch_feed(id) {
            f.closed(reason);
        }
    }

    /// Why the client ended, as the player is told, when it ended on an error: a data record the
    /// world sent that it could not save, read or write. The page shows it where the player chose
    /// the world.
    #[must_use]
    pub fn ended_with(&self) -> Option<String> {
        self.app
            .ended_on_record()
            .map(|(ending, _)| ending.message())
    }

    /// The application, for a caller that reads its state.
    #[must_use]
    pub fn app(&self) -> &App {
        &self.app
    }

    /// The application, mutably.
    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the launcher says about a world is read as the desktop client reads its command line:
    /// the era and systems, the set the world is drawn from, the logon version and the rules.
    #[test]
    fn the_words_about_a_world_are_read_as_the_desktop_client_reads_its_command_line() {
        use dereth_primitives::{ContainerEra, EraId};
        let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let cfg = world_config(
            &words(&[
                "--world-base",
                "modern",
                "--era",
                "infiltration",
                "--era-features",
                "trade=false",
                "--logon-version",
                "c118",
                "--world-profile",
                "classicace-customdm",
            ]),
            Some(PathBuf::from("overlays/127.0.0.1-19960")),
        )
        .unwrap();
        assert_eq!(cfg.era, Some(EraId::Infiltration));
        assert_eq!(cfg.era_features.get("trade"), Some(false));
        assert_eq!(cfg.world_base, Some(ContainerEra::Modern));
        assert_eq!(cfg.logon_version, "c118");
        assert_eq!(
            cfg.overlay_dat_dir,
            Some(PathBuf::from("overlays/127.0.0.1-19960"))
        );
        assert!(!cfg.connect, "the page's WebSocket is the connection");
        let plain = world_config(&[], None).unwrap();
        assert_eq!((plain.era, plain.logon_version.as_str()), (None, "1802"));
        assert!(world_config(&words(&["--era-features", "trade"]), None).is_err());
        assert!(world_config(&words(&["--world-profile", "nobody"]), None).is_err());
    }

    /// An address is kept as given; a name keeps its port and is addressed at loopback, and a
    /// name without a port is at the default one.
    #[test]
    fn a_named_server_keeps_its_port_and_not_its_name() {
        assert_eq!(nominal_host("10.0.0.5:9010"), "10.0.0.5:9010");
        assert_eq!(nominal_host("play.example.org:9010"), "127.0.0.1:9010");
        assert_eq!(nominal_host("play.example.org"), "127.0.0.1:9000");
    }
}
