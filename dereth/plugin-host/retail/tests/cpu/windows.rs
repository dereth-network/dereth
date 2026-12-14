//! The plugins' windows over the retail client, with a fake graphics device and a fake client
//! behind the hooks: a test plugin's window drawn at the end of each frame with the client's device,
//! the device left as the client set it; and the mouse over the window the window's, the rest the
//! client's, a click on its button answered in the chat and a drag on its title bar moving it.

use std::collections::BTreeMap;
use std::sync::Mutex;

use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
use dereth_client_sdk::plugins::Package;
use dereth_plugin_host_retail::capture;
use dereth_plugin_host_retail::draw::{d3d, Device, Saved, Texture, TextureDesc, Vertex};
use dereth_plugin_host_retail::hooks::{
    on_frame, on_line_typed, on_message, on_sent, Client, Hooks,
};
use dereth_plugin_host_retail::table::Table;
use dereth_plugin_host_retail::ui::{on_event, Event, Routed, TestInput};
use serde_json::Value;

use crate::common::{in_world, screen};

/// Everything a device holds that the drawing touches.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub render: BTreeMap<u32, u32>,
    pub stage: BTreeMap<(u32, u32), u32>,
    pub sampler: BTreeMap<(u32, u32), u32>,
    pub format: u32,
    /// The client's own programs are set.
    pub shaders: bool,
    pub viewport: (u32, u32),
    pub textures: BTreeMap<u32, Option<usize>>,
}

/// A graphics device that keeps its state as Direct3D 9 does, and notes what was done to it.
#[derive(Debug, Default)]
pub struct FakeDevice {
    pub identity: usize,
    pub lost: bool,
    pub size: (u32, u32),
    pub state: State,
    /// The saved copies, by handle.
    saved: BTreeMap<usize, State>,
    next: usize,
    pub in_scene: bool,
    pub scenes: usize,
    /// Triangles drawn, and how many of them were drawn outside a scene or with nothing saved.
    pub triangles: usize,
    pub stray: usize,
    /// The textures made and not let go of, every texture made, and every texture let go of
    /// (a texture is let go of by itself, whichever device made it).
    pub live: BTreeMap<usize, TextureDesc>,
    pub made: Vec<TextureDesc>,
    pub released: Vec<usize>,
    /// Calls that changed the device's state.
    pub changes: usize,
    /// Triangles drawn this frame, and how many had been when the frame was last read back (and
    /// whether the host's scene was closed and the state put back by then).
    pub frame_triangles: usize,
    pub read_after: Option<(usize, bool)>,
    /// The depth buffer the device draws with, as it answers: width, height and format.
    pub depth: Option<(u32, u32, u32)>,
    /// Triangles drawn tested against the depth (its test on, passing at equal or nearer), and
    /// the last vertices drawn.
    pub depth_tested: usize,
    pub last: Vec<Vertex>,
    /// A frame and a depth buffer the device draws into, where a test gives one: each triangle
    /// filled where its pixels' middles fall, tested against the depth as the state says.
    pub raster: Option<Raster>,
    /// The world-to-view and view-to-clip transforms the client left, where a test gives them.
    pub view: Option<[f32; 16]>,
    /// The scissor rectangle (left, top, right, bottom), as last set.
    pub scissor: Option<(i32, i32, i32, i32)>,
    pub projection: Option<[f32; 16]>,
}

/// A frame of pixels (`0xAARRGGBB`) and its depth, row by row.
#[derive(Debug, Clone, Default)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub color: Vec<u32>,
    pub depth: Vec<f32>,
}

impl Raster {
    /// A frame of `color` everywhere, its depth `depth(x, y)`.
    pub fn new(width: u32, height: u32, color: u32, depth: impl Fn(u32, u32) -> f32) -> Self {
        let mut d = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                d.push(depth(x, y));
            }
        }
        Self {
            width,
            height,
            color: vec![color; (width * height) as usize],
            depth: d,
        }
    }

    /// Triangle `t` filled where its pixels' middles fall, each pixel's depth tested when `test`.
    /// Cut to `clip` (left, top, right, bottom) where one is given.
    fn fill_in(&mut self, t: &[Vertex], test: bool, clip: Option<(i32, i32, i32, i32)>) {
        let side = |a: &Vertex, b: &Vertex, x: f32, y: f32| {
            (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)
        };
        let (lo_x, hi_x) = (
            t.iter().map(|v| v.x).fold(f32::MAX, f32::min),
            t.iter().map(|v| v.x).fold(f32::MIN, f32::max),
        );
        let (lo_y, hi_y) = (
            t.iter().map(|v| v.y).fold(f32::MAX, f32::min),
            t.iter().map(|v| v.y).fold(f32::MIN, f32::max),
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (x0, x1, y0, y1) = (
            lo_x.max(0.0) as u32,
            (hi_x.max(0.0).ceil() as u32 + 1).min(self.width),
            lo_y.max(0.0) as u32,
            (hi_y.max(0.0).ceil() as u32 + 1).min(self.height),
        );
        for y in y0..y1 {
            for x in x0..x1 {
                #[allow(clippy::cast_precision_loss)]
                let (px, py) = (x as f32, y as f32);
                let (a, b, c) = (
                    side(&t[0], &t[1], px, py),
                    side(&t[1], &t[2], px, py),
                    side(&t[2], &t[0], px, py),
                );
                let inside =
                    (a >= 0.0 && b >= 0.0 && c >= 0.0) || (a <= 0.0 && b <= 0.0 && c <= 0.0);
                let i = (y * self.width + x) as usize;
                #[allow(clippy::cast_possible_wrap)] // a frame's pixels
                let cut = clip.is_some_and(|(l, tp, r, b)| {
                    let (x, y) = (x as i32, y as i32);
                    x < l || x >= r || y < tp || y >= b
                });
                if inside && !cut && (!test || t[0].z <= self.depth[i]) {
                    self.color[i] = t[0].color;
                }
            }
        }
    }
}

impl FakeDevice {
    fn new(identity: usize) -> Self {
        // Each device's handles are its own.
        Self {
            identity,
            size: (800, 600),
            next: identity * 1_000_000 + 1,
            ..Self::default()
        }
    }

    /// The client's own drawing: states of its own, its picture bound, its programs set.
    fn client_draws(&mut self) {
        self.frame_triangles = 0;
        let s = &mut self.state;
        s.render.insert(d3d::rs::ZENABLE, 1);
        s.render.insert(d3d::rs::ZWRITEENABLE, 1);
        s.render.insert(d3d::rs::CULLMODE, 3);
        s.render.insert(d3d::rs::ALPHABLENDENABLE, 0);
        s.render.insert(d3d::rs::SRCBLEND, 2);
        s.render.insert(d3d::rs::LIGHTING, 1);
        s.render.insert(d3d::rs::FOGENABLE, 1);
        s.stage.insert((0, d3d::tss::COLOROP), 7);
        s.sampler.insert((0, d3d::samp::MAGFILTER), 3);
        s.format = 0x152;
        s.shaders = true;
        s.viewport = (640, 480);
        s.textures.insert(0, Some(9_999));
    }

    fn saving(&self) -> bool {
        !self.saved.is_empty()
    }

    fn change(&mut self) {
        self.changes += 1;
    }
}

/// The fake device as the drawing reaches it.
#[derive(Debug)]
pub struct Dev<'a>(pub &'a mut FakeDevice);

impl Device for Dev<'_> {
    fn identity(&self) -> usize {
        self.0.identity
    }
    fn ready(&mut self) -> bool {
        !self.0.lost
    }
    fn target_size(&mut self) -> Option<(u32, u32)> {
        Some(self.0.size)
    }
    fn save(&mut self) -> Option<Saved> {
        let d = &mut *self.0;
        let h = d.next;
        d.next += 1;
        d.saved.insert(h, d.state.clone());
        Some(Saved(h))
    }
    fn restore(&mut self, saved: Saved) {
        if let Some(s) = self.0.saved.remove(&saved.0) {
            self.0.state = s;
        }
    }
    fn begin_scene(&mut self) -> bool {
        if self.0.in_scene {
            return false;
        }
        self.0.in_scene = true;
        self.0.scenes += 1;
        true
    }
    fn end_scene(&mut self) {
        self.0.in_scene = false;
    }
    fn render_state(&mut self, state: u32, value: u32) {
        self.0.change();
        self.0.state.render.insert(state, value);
    }
    fn stage_state(&mut self, stage: u32, state: u32, value: u32) {
        self.0.change();
        self.0.state.stage.insert((stage, state), value);
    }
    fn sampler_state(&mut self, sampler: u32, state: u32, value: u32) {
        self.0.change();
        self.0.state.sampler.insert((sampler, state), value);
    }
    fn vertex_format(&mut self, format: u32) {
        self.0.change();
        self.0.state.format = format;
    }
    fn no_shaders(&mut self) {
        self.0.change();
        self.0.state.shaders = false;
    }
    fn viewport(&mut self, width: u32, height: u32) {
        self.0.change();
        self.0.state.viewport = (width, height);
    }
    fn texture(&mut self, stage: u32, texture: Option<Texture>) {
        self.0.change();
        self.0.state.textures.insert(stage, texture.map(|t| t.0));
    }
    fn triangles(&mut self, vertices: &[Vertex]) {
        let n = vertices.len() / 3;
        let r = &self.0.state.render;
        if r.get(&d3d::rs::ZENABLE) == Some(&1)
            && r.get(&d3d::rs::ZFUNC) == Some(&d3d::CMP_LESSEQUAL)
        {
            self.0.depth_tested += n;
        }
        self.0.last = vertices.to_vec();
        let test = self.0.state.render.get(&d3d::rs::ZENABLE) == Some(&1);
        let clip = (self.0.state.render.get(&d3d::rs::SCISSORTESTENABLE) == Some(&1))
            .then_some(self.0.scissor)
            .flatten();
        if let Some(r) = self.0.raster.as_mut() {
            for t in vertices.chunks(3) {
                r.fill_in(t, test, clip);
            }
        }
        self.0.triangles += n;
        self.0.frame_triangles += n;
        if !self.0.in_scene || !self.0.saving() {
            self.0.stray += n;
        }
    }
    fn create_texture(&mut self, desc: TextureDesc, bgra: &[u8]) -> Option<Texture> {
        assert!(bgra.len() >= desc.width as usize * desc.height as usize * 4);
        let d = &mut *self.0;
        let h = d.next;
        d.next += 1;
        d.live.insert(h, desc);
        d.made.push(desc);
        Some(Texture(h))
    }
    fn release_texture(&mut self, texture: Texture) {
        assert!(
            !self.0.released.contains(&texture.0),
            "a texture let go of twice"
        );
        self.0.live.remove(&texture.0);
        self.0.released.push(texture.0);
    }
    fn depth_buffer(&mut self) -> Option<(u32, u32, u32)> {
        self.0.depth
    }
    fn scissor(&mut self, rect: (i32, i32, i32, i32)) {
        self.0.scissor = Some(rect);
    }
    fn scissor_now(&mut self) -> Option<(i32, i32, i32, i32)> {
        self.0.scissor
    }
    fn transform(&mut self, kind: u32) -> Option<[f32; 16]> {
        match kind {
            d3d::TS_VIEW => self.0.view,
            d3d::TS_PROJECTION => self.0.projection,
            _ => None,
        }
    }
    fn render_state_now(&mut self, state: u32) -> Option<u32> {
        Some(self.0.state.render.get(&state).copied().unwrap_or(0))
    }
    fn stage_state_now(&mut self, stage: u32, state: u32) -> Option<u32> {
        Some(
            self.0
                .state
                .stage
                .get(&(stage, state))
                .copied()
                .unwrap_or(0),
        )
    }
    fn read_target(&mut self) -> Result<(u32, u32, Vec<u8>), String> {
        if let Some(r) = &self.0.raster {
            let bytes = r.color.iter().flat_map(|c| c.to_le_bytes()).collect();
            return Ok((r.width, r.height, bytes));
        }
        let d = &mut *self.0;
        d.read_after = Some((d.frame_triangles, !d.in_scene && !d.saving()));
        let (w, h) = d.size;
        Ok((w, h, frame_picture(w, h)))
    }
}

/// What the fake device's frame holds: a colour of its own at each pixel, blue first.
pub fn frame_picture(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            #[allow(clippy::cast_possible_truncation)]
            out.extend_from_slice(&[(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8, 255]);
        }
    }
    out
}

/// A client with the game on screen, its chat, and its graphics device.
#[derive(Debug)]
pub struct Screen<'a> {
    pub hooks: &'a Mutex<Option<Hooks>>,
    pub screen: Option<u32>,
    pub chat: Vec<String>,
    pub device: FakeDevice,
    /// The client has no device (yet).
    pub no_device: bool,
    /// Where the client has the player's body.
    pub body: Option<dereth_client_sdk::primitives::Position>,
    /// The world's part of the screen, where a test gives it.
    pub viewport: Option<(f32, f32, f32, f32)>,
    /// The client's radar, where a test gives it.
    pub radar: Option<dereth_plugin_host_retail::radar_marks::RadarPanel>,
    /// The client's map, where a test gives it.
    pub map: Option<dereth_plugin_host_retail::map_marks::MapPanel>,
}

impl Client for Screen<'_> {
    fn screen(&self) -> Option<u32> {
        self.screen
    }
    fn print(&mut self, text: &str, _chat_type: i32) -> bool {
        self.chat.push(text.to_owned());
        true
    }
    fn say(&mut self, text: &str) {
        on_line_typed(self.hooks, text);
    }
    fn enter(&mut self, _character: u32) {}
    fn leave(&mut self, _now: bool) {}
    fn end_client(&mut self) {}
    fn selected(&self) -> Option<u32> {
        None
    }
    fn select(&mut self, _id: u32) {}
    fn use_object(&mut self, _id: u32) {}
    fn examine(&mut self, _id: u32) {}
    fn split_slider(&self) -> Option<(u32, u32)> {
        None
    }
    fn put_in(&mut self, _item: u32, _container: u32, _slot: u32) {}
    fn drop_item(&mut self, _item: u32) {}
    fn merge(&mut self, _from: u32, _to: u32) {}
    fn close_vendor(&mut self) {}
    fn set_combat_mode(&mut self, _mode: u32) {}
    fn attack(&mut self, _height: u32, _power: f32) {}
    fn stop_attack(&mut self) {}
    fn cast(&mut self, _spell: u32) {}
    fn stance(&self) -> Option<u32> {
        None
    }
    fn body(&self) -> (Option<dereth_client_sdk::primitives::Position>, bool) {
        (self.body, false)
    }
    fn radar(&mut self) -> Option<dereth_plugin_host_retail::radar_marks::RadarPanel> {
        self.radar
    }
    fn map(&mut self) -> Option<dereth_plugin_host_retail::map_marks::MapPanel> {
        self.map
    }
    fn game_viewport(&mut self) -> Option<(f32, f32, f32, f32)> {
        self.viewport
    }
    fn turn_to(&mut self, _degrees: f32) {}
    fn set_heading(&mut self, _degrees: f32) {}
    fn set_autorun(&mut self, _on: bool) {}
    fn hold_motion(&mut self, _motion: u32, _on: bool) {}
    fn hold_walk(&mut self, _on: bool) {}
    fn camera_control(&mut self, _control: u32, _on: bool) {}
    fn charge_jump(&mut self) {}
    fn jump(&mut self) {}
    fn put_down_jump(&mut self) {}
    fn player_options(&self) -> Option<(u32, u32)> {
        None
    }
    fn set_option(&mut self, _option: u32, _on: bool) {}
    fn open_vendor(&self) -> Option<u32> {
        None
    }
    fn show_panel(&mut self, _panel: u32, _shown: bool) {}
    fn next_action_number(&mut self) -> u32 {
        0
    }
    fn send_action(&mut self, _bytes: &[u8]) -> bool {
        false
    }
    fn return_action_number(&mut self) {}
    fn device(&mut self) -> Option<Box<dyn Device + '_>> {
        if self.no_device {
            return None;
        }
        Some(Box::new(Dev(&mut self.device)))
    }
}

/// The window's plugin and its window.
const PLUGIN: &str = "network.dereth.window";
/// What its button says in the chat.
const HELLO: &str = "Hello from Dereth's window, inside the retail client.";

/// A place or size in a snapshot, in pixels.
#[allow(clippy::cast_possible_truncation)]
fn px(v: &Value, key: &str) -> Option<f32> {
    v[key].as_f64().map(|v| v as f32)
}

/// A run of frames, a twentieth of a second apart.
pub struct Run<'a> {
    pub hooks: &'a Mutex<Option<Hooks>>,
    pub client: Screen<'a>,
    pub time: f64,
}

impl<'a> Run<'a> {
    pub fn new(hooks: &'a Mutex<Option<Hooks>>, table: &Table) -> Self {
        let mut device = FakeDevice::new(1);
        device.client_draws();
        Self {
            hooks,
            client: Screen {
                hooks,
                screen: Some(in_world(table)),
                chat: Vec::new(),
                device,
                no_device: false,
                body: None,
                viewport: None,
                radar: None,
                map: None,
            },
            time: 0.0,
        }
    }

    /// One frame, the client having drawn its own first.
    pub fn frame(&mut self) {
        self.time += 0.05;
        self.client.device.client_draws();
        on_frame(self.hooks, &mut self.client, self.time);
    }

    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// What the windows showed at the last frame.
    pub fn snapshot(&self) -> Value {
        let mut held = self.hooks.lock().expect("the hooks");
        held.as_mut().expect("hooks").windows().0.snapshot()
    }

    /// The window's place, `(x, y, w, h)`, as last drawn.
    pub fn window(&self) -> Option<(f32, f32, f32, f32)> {
        let snap = self.snapshot();
        let w = snap["windows"]
            .as_array()?
            .iter()
            .find(|w| w["plugin"] == PLUGIN)?
            .clone();
        let n = |k: &str| px(&w, k);
        Some((n("x")?, n("y")?, n("w")?, n("h")?))
    }

    /// The widest place a press acts on inside the window: its button (the close box is
    /// narrower).
    pub fn button(&self) -> (f32, f32) {
        let (x, y, w, h) = self.window().expect("the window is drawn");
        let snap = self.snapshot();
        let inside = |c: &Value| {
            let n = |k: &str| px(c, k).unwrap_or(-1.0);
            c["kind"] == "press"
                && n("x") >= x
                && n("y") >= y
                && n("x") + n("w") <= x + w
                && n("y") + n("h") <= y + h
        };
        let c = snap["controls"]
            .as_array()
            .expect("controls")
            .iter()
            .filter(|c| inside(c))
            .max_by(|a, b| a["w"].as_f64().partial_cmp(&b["w"].as_f64()).unwrap())
            .expect("a button in the window")
            .clone();
        let n = |k: &str| px(&c, k).expect("a place");
        (n("x") + n("w") / 2.0, n("y") + n("h") / 2.0)
    }

    pub fn event(&self, e: Event) -> Routed {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ms = (self.time * 1000.0) as u32;
        on_event(self.hooks, e, ms)
    }

    /// The window opened by its command, as the player would type it, and drawn.
    pub fn open_window(&mut self) {
        self.frames(2);
        self.client.say("/dereth");
        self.frames(3);
        assert!(self.window().is_some(), "{:#}", self.snapshot());
    }
}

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

/// A presentation request: `width`×`height`, windowed or exclusive full screen, with a refresh
/// rate and a way of waiting for the refresh.
fn request(
    width: u32,
    height: u32,
    windowed: bool,
    refresh: u32,
    interval: u32,
) -> dereth_plugin_host_retail::fullscreen::Request {
    let mut r = [0u32; dereth_plugin_host_retail::fullscreen::WORDS];
    r[0] = width;
    r[1] = height;
    r[2] = 22; // a back buffer of 32 bits a pixel
    r[3] = 1;
    r[6] = 1;
    r[8] = u32::from(windowed);
    r[9] = 1;
    r[10] = 75;
    r[12] = refresh;
    r[13] = interval;
    r
}

/// A device that refuses exclusive full screen as an invalid call and takes every windowed
/// request, keeping each request it is asked.
fn refusing_device(
    asked: &std::cell::RefCell<Vec<dereth_plugin_host_retail::fullscreen::Request>>,
) -> impl FnMut(&dereth_plugin_host_retail::fullscreen::Request) -> i32 + '_ {
    move |r| {
        asked.borrow_mut().push(*r);
        if r[8] == 0 {
            dereth_plugin_host_retail::fullscreen::INVALID_CALL
        } else {
            0
        }
    }
}

/// Where the system refuses exclusive full screen, the full-screen fallback asks again windowed
/// at the same size (no refresh rate of its own, a way of waiting a window may have, everything
/// else as asked) and gives the client the windowed answer; every later exclusive request goes
/// windowed at once. A windowed request is passed on as asked.
/// Behaviour: plugins.retail.the-full-screen-fallback-goes-windowed-where-exclusive-full-screen-is-refused
#[test]
fn the_full_screen_fallback_asks_again_windowed_where_exclusive_full_screen_is_refused() {
    use dereth_plugin_host_retail::fullscreen::{windowed, Fallback};
    let asked = std::cell::RefCell::new(Vec::new());
    let mut f = Fallback::new(true, false);
    // Windowed: as asked, nothing said.
    let w = request(800, 600, true, 0, 0);
    assert_eq!(f.present(&w, refusing_device(&asked)), (0, None));
    assert_eq!(asked.take(), [w]);
    // Exclusive, refused: asked again windowed, the windowed answer the client's.
    let x = request(1920, 1080, false, 60, 8);
    let (hr, line) = f.present(&x, refusing_device(&asked));
    assert_eq!(hr, 0);
    assert_eq!(
        line.as_deref(),
        Some("full-screen fallback: exclusive full screen at 1920x1080 was refused, so windowed at 1920x1080")
    );
    let mut expected = x;
    expected[8] = 1;
    expected[12] = 0;
    expected[13] = 1;
    assert_eq!(asked.take(), [x, expected]);
    assert_eq!(windowed(&x), expected);
    // The ways of waiting a window may have are kept.
    for interval in [0, 1, 0x8000_0000] {
        assert_eq!(
            windowed(&request(1920, 1080, false, 60, interval))[13],
            interval
        );
    }
    // Later: windowed at once, said no more at the same size, and said at another.
    let (hr, line) = f.present(&x, refusing_device(&asked));
    assert_eq!((hr, line), (0, None));
    assert_eq!(asked.take(), [expected]);
    let y = request(1024, 768, false, 0, 0);
    let (hr, line) = f.present(&y, refusing_device(&asked));
    assert_eq!(hr, 0);
    assert_eq!(
        line.as_deref(),
        Some("full-screen fallback: windowed at 1024x768 in place of exclusive full screen")
    );
    assert_eq!(asked.take(), [windowed(&y)]);
}

/// The fallback changes only a refusal of exclusive full screen as an invalid call: a device lost
/// for now or any other failure is the device's answer, untouched, for the client's own retries
/// and messages. With the fix off, a refusal is the client's, and said once.
/// Behaviour: plugins.retail.the-full-screen-fallback-goes-windowed-where-exclusive-full-screen-is-refused
#[test]
fn the_full_screen_fallback_leaves_every_other_answer_and_is_nothing_when_off() {
    use dereth_plugin_host_retail::fullscreen::{Fallback, INVALID_CALL};
    const DEVICE_LOST: i32 = 0x8876_0868_u32 as i32;
    const OUT_OF_MEMORY: i32 = 0x8876_017C_u32 as i32;
    let x = request(1920, 1080, false, 60, 1);
    for answer in [DEVICE_LOST, OUT_OF_MEMORY, 0] {
        let mut f = Fallback::new(true, false);
        let mut calls = 0;
        let got = f.present(&x, |_| {
            calls += 1;
            answer
        });
        assert_eq!((got, calls), ((answer, None), 1), "{answer:#x}");
    }
    // A windowed request refused is refused: never asked again.
    let mut f = Fallback::new(true, false);
    let mut calls = 0;
    let w = request(1920, 1080, true, 0, 1);
    let got = f.present(&w, |_| {
        calls += 1;
        INVALID_CALL
    });
    assert_eq!((got, calls), ((INVALID_CALL, None), 1));
    // Off: the refusal is the client's, said once, never asked again windowed.
    let asked = std::cell::RefCell::new(Vec::new());
    let mut f = Fallback::new(false, false);
    let (hr, line) = f.present(&x, refusing_device(&asked));
    assert_eq!(hr, INVALID_CALL);
    assert_eq!(
        line.as_deref(),
        Some("full-screen fallback: exclusive full screen at 1920x1080 was refused, and the fix is off")
    );
    assert_eq!(f.present(&x, refusing_device(&asked)), (INVALID_CALL, None));
    assert_eq!(asked.take(), [x, x]);
}

/// A test's refusal (`--refuse-exclusive`) never asks the device for exclusive full screen: every
/// such request is refused as an invalid call, as a system that refuses it would; the fallback
/// then goes windowed, or, with the fix off, the client has its refusal.
/// Behaviour: plugins.retail.the-full-screen-fallback-goes-windowed-where-exclusive-full-screen-is-refused
#[test]
fn a_tests_refusal_never_asks_the_device_for_exclusive_full_screen() {
    use dereth_plugin_host_retail::fullscreen::{Fallback, INVALID_CALL};
    let x = request(1024, 768, false, 0, 0);
    for on in [true, false] {
        let asked = std::cell::RefCell::new(Vec::new());
        let mut f = Fallback::new(on, true);
        let first = f.present(&x, refusing_device(&asked)).0;
        let second = f.present(&x, refusing_device(&asked)).0;
        assert!(asked.borrow().iter().all(|r| r[8] != 0), "on {on}");
        if on {
            assert_eq!((first, second, asked.borrow().len()), (0, 0, 2));
        } else {
            assert_eq!((first, second), (INVALID_CALL, INVALID_CALL));
            assert!(asked.borrow().is_empty());
        }
    }
}

/// A display `w`×`h` and a 3D view `vw`×`vh` at `x`,`y`.
fn seen(
    w: i32,
    h: i32,
    x: i32,
    y: i32,
    vw: i32,
    vh: i32,
) -> dereth_plugin_host_retail::viewfit::Seen {
    dereth_plugin_host_retail::viewfit::Seen {
        display: (w, h),
        view: dereth_plugin_host_retail::viewfit::ViewBox {
            x,
            y,
            width: vw,
            height: vh,
        },
    }
}

/// The view fit keeps the 3D view a display shrink took, with the display's size then, and puts
/// it back when the display is that size again; once the view is back, nothing is kept.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn the_view_fit_keeps_the_view_a_display_shrink_took_and_puts_it_back_when_the_display_grows() {
    use dereth_plugin_host_retail::viewfit::{Act, ViewFit};
    let mut f = ViewFit::new(None);
    let full = seen(1920, 1080, 0, 0, 1920, 900);
    assert_eq!(f.seen(full, 0.0).act, Act::Nothing);
    // The display shrinks, the view with it: the view as it was is kept.
    let out = f.seen(seen(800, 600, 0, 0, 800, 420), 0.5);
    assert!(out.kept_changed);
    assert_eq!(
        out.said,
        ["view fit: the display went from 1920x1080 to 800x600 and the 3D view with it; 1920x900 at 0,0 is kept to put back"]
    );
    assert_eq!(
        f.kept().map(|k| (k.display, k.view)),
        Some(((1920, 1080), full.view))
    );
    // Still small: nothing to do.
    assert_eq!(
        f.seen(seen(800, 600, 0, 0, 800, 420), 1.0).act,
        Act::Nothing
    );
    // The display grows back, the view stays small: the client's own laying out is waited for,
    // then the view put back.
    let stays = seen(1920, 1080, 0, 0, 800, 420);
    assert_eq!(f.seen(stays, 1.5).act, Act::Nothing);
    assert_eq!(f.seen(stays, 3.0).act, Act::Nothing);
    let out = f.seen(stays, 4.0);
    assert_eq!(out.act, Act::PutBack(full.view));
    // Back: said, and nothing kept.
    let out = f.seen(full, 4.5);
    assert_eq!(out.act, Act::Nothing);
    assert!(out.kept_changed);
    assert_eq!(
        out.said,
        ["view fit: the 3D view is back at 1920x900 at 0,0"]
    );
    assert_eq!(f.kept(), None);
    // A display shrink the view fits within keeps nothing; nor does a display growing with the
    // view.
    let mut f = ViewFit::new(None);
    f.seen(seen(1920, 1080, 0, 0, 640, 480), 0.0);
    let out = f.seen(seen(1024, 768, 0, 0, 640, 480), 0.5);
    assert!(!out.kept_changed && f.kept().is_none());
    let out = f.seen(seen(1920, 1080, 0, 0, 1920, 900), 1.0);
    assert!(!out.kept_changed && f.kept().is_none());
    // A view the client grows only part of the way with the display is still put back.
    let mut f = ViewFit::new(None);
    f.seen(full, 0.0);
    f.seen(seen(800, 600, 0, 0, 800, 420), 0.5);
    let partway = seen(1920, 1080, 0, 0, 1200, 700);
    assert_eq!(f.seen(partway, 1.0).act, Act::Nothing);
    let out = f.seen(partway, 3.5);
    assert_eq!(
        (out.act, out.kept_changed),
        (Act::PutBack(full.view), false)
    );
}

/// A view the player sized is the player's: a change of the view with no display change around
/// it keeps nothing, and lets a kept size go; a view nobody shrank is never put anywhere.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn the_view_fit_leaves_a_view_the_player_sized_alone() {
    use dereth_plugin_host_retail::viewfit::{Act, ViewFit, WITH_THE_DISPLAY};
    let mut f = ViewFit::new(None);
    f.seen(seen(1920, 1080, 0, 0, 1920, 900), 0.0);
    let out = f.seen(seen(1920, 1080, 100, 50, 900, 600), 0.5);
    assert_eq!((out.act, out.kept_changed), (Act::Nothing, false));
    assert_eq!(f.kept(), None);
    // Kept after a shrink, then sized by the player well after the display changed: let go.
    let mut f = ViewFit::new(None);
    f.seen(seen(1920, 1080, 0, 0, 1920, 900), 0.0);
    f.seen(seen(800, 600, 0, 0, 800, 420), 0.5);
    assert!(f.kept().is_some());
    let later = 0.5 + WITH_THE_DISPLAY + 1.0;
    let out = f.seen(seen(800, 600, 0, 0, 700, 300), later);
    assert!(out.kept_changed);
    assert_eq!(
        out.said,
        ["view fit: the player sized the 3D view to 700x300 at 0,0, so the kept size is let go"]
    );
    assert_eq!(f.kept(), None);
    assert_eq!(
        f.seen(seen(1920, 1080, 0, 0, 700, 300), later + 1.0).act,
        Act::Nothing
    );
}

/// A view kept from an earlier login is put back at the first look once the display is its size,
/// not while it is smaller; one that will not go back is tried a few times, then left until the
/// next login.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn the_view_fit_puts_a_kept_view_back_at_a_login_and_gives_up_after_its_tries() {
    use dereth_plugin_host_retail::viewfit::{Act, Kept, ViewFit, TRIES};
    let full = seen(1920, 1080, 0, 0, 1920, 900);
    let kept = Kept {
        display: full.display,
        view: full.view,
    };
    let small = seen(1920, 1080, 0, 0, 800, 420);
    let mut f = ViewFit::new(Some(kept));
    assert_eq!(
        f.seen(seen(1280, 720, 0, 0, 800, 420), 0.0).act,
        Act::Nothing
    );
    let mut f = ViewFit::new(Some(kept));
    let mut acts = Vec::new();
    let mut said = Vec::new();
    for k in 0..6 {
        let out = f.seen(small, f64::from(k));
        acts.push(out.act);
        said.extend(out.said);
    }
    let tries = usize::try_from(TRIES).unwrap();
    assert!(acts[..tries].iter().all(|a| *a == Act::PutBack(full.view)));
    assert!(acts[tries..].iter().all(|a| *a == Act::Nothing));
    assert_eq!(
        said,
        ["view fit: the 3D view would not go back to 1920x900 at 0,0 after 3 tries; given up until the next login"]
    );
}

/// The player's file keeps each character's kept view, read back as written; what doesn't read
/// is left out.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn the_view_fits_file_keeps_each_characters_view() {
    use dereth_plugin_host_retail::viewfit::{kept_text, read_kept, Kept};
    let mut all = BTreeMap::new();
    for (name, s) in [
        ("+Kestrel", seen(1920, 1080, 0, 0, 1920, 900)),
        ("Other One", seen(2560, 1440, 10, 20, 1500, 1000)),
    ] {
        all.insert(
            name.to_owned(),
            Kept {
                display: s.display,
                view: s.view,
            },
        );
    }
    assert_eq!(read_kept(&kept_text(&all)), all);
    let mut text = kept_text(&all);
    text.push_str("\n[\"Broken\"]\ndisplay = [1]\nview = [0, 0, 1, 1]\n");
    assert_eq!(read_kept(&text), all);
    assert!(read_kept("not a file of the view fit {").is_empty());
}

/// Switched on, the host puts the 3D view back after a display shrink it saw, through the view's
/// own resizing and moving, keeps the view for the character in the player's file meanwhile, and
/// puts a view kept so back at the next login; switched off, it never looks.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn switched_on_the_host_puts_the_3d_view_back_after_a_display_shrink_and_at_the_next_login() {
    use dereth_plugin_host_retail::viewfit::{read_kept, FILE};
    let table = Table::built_in().expect("the table");
    let folder =
        std::env::temp_dir().join(format!("dereth-retail-view-fit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let full = seen(1920, 1080, 0, 0, 1920, 900);
    let small = seen(1920, 1080, 0, 0, 800, 420);
    let run = |on: bool,
               first: dereth_plugin_host_retail::viewfit::Seen,
               steps: &[dereth_plugin_host_retail::viewfit::Seen]| {
        let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
        {
            let mut h = hooks.lock().unwrap();
            let h = h.as_mut().unwrap();
            h.keep_in(folder.clone());
            h.view_fit(on);
        }
        let mut client = crate::common::Fake::new(&hooks);
        let at = {
            use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
            Position::new(
                CellId(0xA9B4_0019),
                Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
            )
        };
        let (mut t, _) = crate::common::enter_world(&hooks, &mut client, &table, at);
        let name = hooks
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .game()
            .summary()
            .player
            .map(|(_, n)| n)
            .expect("the player's name");
        let mut kept_after = Vec::new();
        for s in std::iter::once(first).chain(steps.iter().copied()) {
            client.view = Some(s);
            t += 0.6;
            on_frame(&hooks, &mut client, t);
            // Looked at twice a second: not again in the next four tenths.
            let before = client.view_looks.get();
            for _ in 0..4 {
                t += 0.1;
                on_frame(&hooks, &mut client, t);
            }
            assert_eq!(client.view_looks.get(), before);
            t += 0.6;
            on_frame(&hooks, &mut client, t);
            let text = std::fs::read_to_string(folder.join(FILE)).unwrap_or_default();
            kept_after.push(read_kept(&text).contains_key(&name));
        }
        if !on {
            assert_eq!(client.view_looks.get(), 0, "never looked at, off");
        }
        let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
        (client.fitted, kept_after, log, name)
    };
    // A shrink, then the display back with the view left small: the view kept meanwhile, then,
    // once the client has had its time to lay it out itself, put back and let go.
    let (fitted, kept, log, name) = run(
        true,
        full,
        &[seen(800, 600, 0, 0, 800, 420), small, small, full],
    );
    assert_eq!(fitted, [full.view]);
    assert_eq!(kept, [false, true, true, true, false]);
    let said: Vec<&str> = log
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("view fit:"))
        .collect();
    assert_eq!(
        said,
        [
            "view fit: the display went from 1920x1080 to 800x600 and the 3D view with it; 1920x900 at 0,0 is kept to put back",
            "view fit: the 3D view put back to 1920x900 at 0,0",
            "view fit: the 3D view is back at 1920x900 at 0,0",
        ]
    );
    // The next login, with the view kept and the client giving it back small: put back.
    let kept_view = dereth_plugin_host_retail::viewfit::Kept {
        display: full.display,
        view: full.view,
    };
    std::fs::write(
        folder.join(FILE),
        dereth_plugin_host_retail::viewfit::kept_text(&[(name, kept_view)].into_iter().collect()),
    )
    .unwrap();
    let (fitted, _, log, _) = run(true, small, &[]);
    assert_eq!(fitted, [full.view]);
    assert!(
        log.iter()
            .any(|l| l == "view fit: the 3D view is back at 1920x900 at 0,0"),
        "{log:?}"
    );
    assert!(
        !log.iter().any(|l| l.contains("the player sized")),
        "{log:?}"
    );
    // Off: never looked at, the kept view left as it is.
    std::fs::write(
        folder.join(FILE),
        dereth_plugin_host_retail::viewfit::kept_text(
            &[("x".to_owned(), kept_view)].into_iter().collect(),
        ),
    )
    .unwrap();
    let (fitted, _, log, _) = run(false, full, &[seen(800, 600, 0, 0, 800, 420), small]);
    assert!(fitted.is_empty());
    assert!(!log.iter().any(|l| l.starts_with("view fit:")));
    let _ = std::fs::remove_dir_all(&folder);
}

/// The live run's timeline: the display changed inside a frame, so the look that frame sees the
/// new display with the view not yet laid out again, and the view follows at the next look. The
/// shrink is still the display's: the view as it was before the display changed is kept. Then the
/// client lays the view out again itself when the display grows back, and once more puts it back
/// small at the next login, where the host puts it back.
/// Behaviour: plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw
#[test]
fn a_shrink_whose_view_follows_a_look_after_the_display_is_still_kept() {
    use dereth_plugin_host_retail::viewfit::{Act, ViewFit};
    let full = seen(1024, 768, 0, 0, 1024, 768);
    let mut f = ViewFit::new(None);
    let mut t = 0.0;
    let mut look = |f: &mut ViewFit, s| {
        t += 0.5;
        f.seen(s, t)
    };
    for _ in 0..20 {
        assert_eq!(look(&mut f, full).act, Act::Nothing);
    }
    // The frame the display changed in: the new display, the view as it was.
    let out = look(&mut f, seen(800, 600, 0, 0, 1024, 768));
    assert!(!out.kept_changed);
    // The next look: the view laid out for the smaller display.
    let out = look(&mut f, seen(800, 600, 0, 0, 800, 600));
    assert!(out.kept_changed, "{out:?}");
    assert_eq!(
        out.said,
        ["view fit: the display went from 1024x768 to 800x600 and the 3D view with it; 1024x768 at 0,0 is kept to put back"]
    );
    for _ in 0..16 {
        look(&mut f, seen(800, 600, 0, 0, 800, 600));
    }
    // The display back: the client lays the view out again itself, a look later.
    look(&mut f, seen(1024, 768, 0, 0, 800, 600));
    let out = look(&mut f, full);
    assert_eq!(
        out.said,
        ["view fit: the 3D view is at 1024x768 at 0,0 again by itself"]
    );
    assert!(out.kept_changed && f.kept().is_none());
    // The second shrink, the same way; then a login where the client gives the view back small.
    look(&mut f, seen(800, 600, 0, 0, 1024, 768));
    look(&mut f, seen(800, 600, 0, 0, 800, 600));
    let kept = f.kept().expect("kept again");
    // Two display changes before the view follows: kept as it was before the first.
    let mut g = ViewFit::new(None);
    g.seen(full, 0.0);
    g.seen(seen(900, 700, 0, 0, 1024, 768), 0.5);
    g.seen(seen(800, 600, 0, 0, 1024, 768), 1.0);
    g.seen(seen(800, 600, 0, 0, 800, 600), 1.5);
    assert_eq!(
        g.kept().map(|k| (k.display, k.view)),
        Some(((1024, 768), full.view))
    );
    let mut at_login = ViewFit::new(Some(kept));
    assert_eq!(
        at_login.seen(seen(1024, 768, 0, 0, 800, 600), 100.0).act,
        Act::PutBack(full.view)
    );
}

/// A plugin that points the arrow at a camp in Holtburg on its command.
fn points_the_arrow() -> Package {
    let manifest = r#"
id = "test.arrow"
name = "Arrow"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.arrow"]
"#;
    let main = r#"
commands.add("arrow", "", function()
    markers.arrow:set{ position = { ns = 42.5, ew = 33.8 }, label = "Camp", color = 0x00FF00 }
end)
commands.add("arrowoff", "", function() markers.clear() end)
"#;
    Package {
        origin: "arrow".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// A place in Holtburg, facing north.
fn in_holtburg() -> dereth_client_sdk::primitives::Position {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    )
}

/// The client starts drawing its interface over its finished view of the world: its own scene
/// open, its own state set.
fn under_interface(run: &mut Run<'_>) {
    run.client.device.client_draws();
    run.client.device.in_scene = true;
    dereth_plugin_host_retail::ui::on_scene_drawn(run.hooks, &mut run.client, run.time);
    assert!(run.client.device.in_scene, "the client's scene was closed");
    run.client.device.in_scene = false;
}

/// The plugins' arrow is drawn under the client's interface, as the client starts drawing it:
/// with the client's device, in the client's own scene, with the device's state saved and put
/// back, and with no depth test (it is no part of the world). Nothing is drawn there while no
/// plugin has set an arrow, and the host's log tells once what depth buffer the world was drawn
/// with.
/// Behaviour: plugins.retail.the-plugins-arrow-is-drawn-under-the-retail-clients-interface
#[test]
fn a_plugins_arrow_is_drawn_under_the_clients_interface_and_leaves_its_state_as_it_was() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![points_the_arrow()]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    run.client.body = Some(in_holtburg());
    run.client.device.depth = Some((800, 600, 75));
    let client_state = {
        let mut d = FakeDevice::new(0);
        d.client_draws();
        d.state
    };
    run.frames(3);
    let before = run.client.device.triangles;
    under_interface(&mut run);
    assert_eq!(
        run.client.device.triangles, before,
        "drawn with no arrow set"
    );
    run.client.say("/arrow");
    run.frames(2);
    let before = run.client.device.triangles;
    under_interface(&mut run);
    let d = &run.client.device;
    assert!(d.triangles > before, "the arrow was not drawn");
    assert_eq!(d.stray, 0, "triangles drawn outside a scene or unsaved");
    assert_eq!(
        d.depth_tested, 0,
        "the arrow was tested against the world's depth"
    );
    assert_eq!(d.state, client_state, "the device's state was not put back");
    under_interface(&mut run);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let told: Vec<&String> = log
        .iter()
        .filter(|l| l.starts_with("scene-drawn:"))
        .collect();
    assert_eq!(
        told,
        ["scene-drawn: the world's depth buffer is 800x600 (format 75) on a 800x600 frame: valid"],
        "told once: {log:?}"
    );
    // With a test's depth probe too, then with the arrow taken down and the probe alone: the
    // client's state put back each time, the probe's states read back as they were.
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    under_interface(&mut run);
    assert_eq!(run.client.device.state, client_state);
    run.client.say("/arrowoff");
    run.frames(2);
    let before = run.client.device.triangles;
    under_interface(&mut run);
    let d = &run.client.device;
    // The band and the control, and the ladder of its look at what it did.
    assert_eq!(d.triangles, before + 4 + 126, "the probe alone");
    assert_eq!(
        d.state, client_state,
        "the probe alone left the state changed"
    );
    assert_eq!(d.stray, 0);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let back = log
        .iter()
        .filter(|l| *l == "scene-drawn: the depth probe put every state it sets back (18 read)")
        .count();
    assert_eq!(back, 2, "with the arrow and without: {log:?}");
}

/// A test's depth probe is drawn under the interface: its band as far off as the world goes, tested
/// against the world's depth (on, passing at equal or nearer), across the whole width of the
/// screen, and its control square with no depth test; the device's state put back. Without the
/// probe, nothing is drawn there against the depth. A device without a depth buffer is told of.
/// Behaviour: plugins.retail.the-plugins-arrow-is-drawn-under-the-retail-clients-interface
#[test]
fn a_tests_depth_probe_is_drawn_against_the_worlds_depth_under_the_interface() {
    use dereth_plugin_host_retail::draw::{CONTROL_COLOR, PROBE_COLOR, PROBE_DEPTH};
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut run = Run::new(&hooks, &table);
    run.frames(2);
    under_interface(&mut run);
    assert_eq!(run.client.device.depth_tested, 0);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    // A frame after its first, which looks at what it did: the band and the control alone.
    under_interface(&mut run);
    let before = run.client.device.depth_tested;
    under_interface(&mut run);
    let d = &run.client.device;
    assert_eq!(
        d.depth_tested - before,
        2,
        "the probe's band, against the depth"
    );
    assert_eq!(d.stray, 0);
    let band: Vec<&Vertex> = d.last.iter().filter(|v| v.color == PROBE_COLOR).collect();
    assert!(band.is_empty(), "the control is drawn last");
    assert!(d
        .last
        .iter()
        .all(|v| v.color == CONTROL_COLOR && v.z == 0.0));
    let client_state = {
        let mut c = FakeDevice::new(0);
        c.client_draws();
        c.state
    };
    assert_eq!(d.state, client_state);
    let _ = PROBE_DEPTH;
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l == "scene-drawn: no depth buffer under the interface, on a 800x600 frame"),
        "{log:?}"
    );
    // The probe alone, with no arrow drawn: every state it set read back as the client left it.
    assert!(
        log.iter()
            .any(|l| l == "scene-drawn: the depth probe put every state it sets back (18 read)"),
        "{log:?}"
    );
    // Read again only when the depth buffer changes or the arrow comes or goes.
    under_interface(&mut run);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(!log.iter().any(|l| l.contains("depth probe")), "{log:?}");
}

/// The depth probe looks at what it drew through the device: the frame read back before and after
/// it tells that the control was drawn and where along its middle the band was drawn and where the
/// world hid it, and a ladder of single pixels at set depths tells what depth the world was drawn
/// at there. With the sky at the farthest depth the band shows over the sky and the ground hides
/// it; with the sky drawn nearer than the band, the band is hidden everywhere, and the ladder says
/// how near.
/// Behaviour: plugins.retail.the-plugins-arrow-is-drawn-under-the-retail-clients-interface
#[test]
fn the_depth_probe_says_where_it_drew_and_what_depth_the_world_was_drawn_at() {
    let seen = |sky: f32| {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
        let mut run = Run::new(&hooks, &table);
        // The top half of the frame sky, the bottom half ground near by.
        run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, y| {
            if y < 300 {
                sky
            } else {
                0.3
            }
        }));
        run.frames(2);
        hooks
            .lock()
            .expect("the hooks")
            .as_mut()
            .expect("hooks")
            .probe_depth(true);
        under_interface(&mut run);
        dereth_plugin_host_retail::hooks::take_log(&hooks)
            .into_iter()
            .find(|l| l.starts_with("scene-drawn: depth probe:"))
            .expect("the probe's line")
    };
    assert_eq!(seen(1.0), "scene-drawn: depth probe: the control drawn; the band drawn at 3 of 9 places (133,180 drawn, 400,180 drawn, 666,180 drawn, 133,300 hidden, 400,300 hidden, 666,300 hidden, 133,420 hidden, 400,420 hidden, 666,420 hidden); the world's depth there (0.9999): 133,180 at 1, 400,180 at 1, 666,180 at 1, 133,300 nearer than 0.5, 400,300 nearer than 0.5, 666,300 nearer than 0.5, 133,420 nearer than 0.5, 400,420 nearer than 0.5, 666,420 nearer than 0.5");
    assert_eq!(seen(0.9995), "scene-drawn: depth probe: the control drawn; the band drawn at 0 of 9 places (133,180 hidden, 400,180 hidden, 666,180 hidden, 133,300 hidden, 400,300 hidden, 666,300 hidden, 133,420 hidden, 400,420 hidden, 666,420 hidden); the world's depth there (0.9999): 133,180 0.999 to 0.9999, 400,180 0.999 to 0.9999, 666,180 0.999 to 0.9999, 133,300 nearer than 0.5, 400,300 nearer than 0.5, 666,300 nearer than 0.5, 133,420 nearer than 0.5, 400,420 nearer than 0.5, 666,420 nearer than 0.5");
}

/// The host's log names each state the depth probe left changed, with its value before and after:
/// a state not put back is never silent.
#[test]
fn a_state_the_depth_probe_left_changed_is_named_in_the_log() {
    use dereth_plugin_host_retail::draw::probe_states_line;
    let before: Vec<u32> = (0..18).collect();
    let mut after = before.clone();
    assert_eq!(
        probe_states_line(&before, &after),
        "scene-drawn: the depth probe put every state it sets back (18 read)"
    );
    after[2] = 99;
    after[12] = 7;
    assert_eq!(
        probe_states_line(&before, &after),
        "scene-drawn: the depth probe left states changed: render 23 2 then 99, stage 0 1 12 then 7"
    );
}

/// A camera at `at` (its block's frame) looking north, level, as the client hands its transforms to
/// the device (its axes' rows, a place going as `(x, z, y)`), and the client's perspective (60°, a
/// tenth of a metre to 4,000 metres) on an 800 by 600 viewport.
fn camera_at(at: (f32, f32, f32)) -> ([f32; 16], [f32; 16]) {
    let (px, py, pz) = (at.0, at.2, at.1);
    #[rustfmt::skip]
    let view = [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        -px, -py, -pz, 1.0,
    ];
    let (zn, zf) = (0.1f32, 4000.0f32);
    // 1 / tan(30°): a field of view of 60°.
    let h = 1.732_050_8_f32;
    let w = h / (800.0 / 600.0);
    let q = zf / (zf - zn);
    #[rustfmt::skip]
    let clip = [
        w, 0.0, 0.0, 0.0,
        0.0, h, 0.0, 0.0,
        0.0, 0.0, q, 1.0,
        0.0, 0.0, -q * zn, 0.0,
    ];
    (view, clip)
}

/// A plugin that puts a marker at each place `places` names (`cell x y z`, on top or not) on its
/// command, each red.
fn marks(places: &[(u32, f32, f32, f32, bool)]) -> Package {
    let manifest = r#"
id = "test.marks"
name = "Marks"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let mut main = String::from("commands.add(\"mark\", \"\", function()\n");
    for &(cell, x, y, z, top) in places {
        main.push_str(&format!(
            "    markers.world:add{{ position = {{ cell = {cell}, x = {x}, y = {y}, z = {z} }}, color = 0xFF0000, on_top = {top} }}\n"
        ));
    }
    main.push_str("end)\n");
    Package {
        origin: "marks".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The plugins' markers in the world are drawn where the client's camera sees their places, tested
/// against the depth the world was drawn with: a near one behind a nearer wall is hidden, unless
/// it is marked to be drawn over the world; and a far one, a town kilometres off, held to the depth
/// of the mark's bound, shows over a sky drawn at that very depth (the comparison passes at equal).
/// Behaviour: plugins.retail.the-plugins-marks-in-the-world-are-drawn-in-the-retail-clients-view
#[test]
fn a_far_mark_shows_over_the_sky_and_a_near_mark_behind_a_wall_is_hidden() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    use dereth_plugin_host_retail::world_view::{WorldView, MARK_FAR};
    const HOME: u32 = 0xA9B4_0019;
    const FAR: u32 = 0xA9C0_0001;
    let eye = (70.0, 30.0, 96.0);
    let (view, clip) = camera_at(eye);
    let me = Position::new(
        CellId(HOME),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    );
    let v = WorldView::new(view, clip, (0.0, 0.0, 800.0, 600.0), &me).expect("a camera");
    let bound = v.depth_at(MARK_FAR);
    let wall = v.depth_at(20.0);
    let place = |cell: u32, x: f32, y: f32, z: f32| {
        Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
    };
    // A town twelve blocks north, high over the horizon; a mark thirty metres ahead below the eye,
    // behind a wall twenty metres off; the same, drawn over the world.
    let town = (FAR, 70.0, 30.0, 400.0, false);
    let near = (HOME, 70.0, 60.0, 93.0, false);
    let over = (HOME, 75.0, 60.0, 93.0, true);
    let seen = |sky: f32| {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(
            Hooks::with_packages(&table, None, vec![marks(&[town, near, over])]).expect("hooks"),
        ));
        let mut run = Run::new(&hooks, &table);
        run.client.body = Some(me);
        run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
        run.client.device.view = Some(view);
        run.client.device.projection = Some(clip);
        // The sky over the horizon, the wall under it.
        run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, y| {
            if y < 300 {
                sky
            } else {
                wall
            }
        }));
        run.frames(3);
        run.client.say("/mark");
        run.frames(2);
        under_interface(&mut run);
        let r = run.client.device.raster.clone().expect("the frame");
        let at = |p: &Position| {
            let s = v.on_screen(p).expect("in front");
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (x, y) = (s.x.round() as u32, s.y.round() as u32);
            r.color[(y * r.width + x) as usize]
        };
        (
            at(&place(town.0, town.1, town.2, town.3)),
            at(&place(near.0, near.1, near.2, near.3)),
            at(&place(over.0, over.1, over.2, over.3)),
        )
    };
    const RED: u32 = 0xFFFF_0000;
    const BACK: u32 = 0xFF20_4060;
    // A sky at the mark's bound exactly: the town shows; the near mark is hidden by the wall; the
    // one over the world shows.
    assert_eq!(seen(bound), (RED, BACK, RED));
    // A sky nearer than the bound hides the town.
    assert_eq!(seen(bound - 0.0001).0, BACK);
}

/// A plugin's line, ring and floating text are drawn where the camera sees them, each stretch of a
/// line or a ring a band of its width tested against the world's depth, and the text at its
/// place's depth: in front of the world, all of it shows.
/// Behaviour: plugins.retail.the-plugins-marks-in-the-world-are-drawn-in-the-retail-clients-view
#[test]
fn a_plugins_line_ring_and_text_are_drawn_against_the_worlds_depth() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    let manifest = r#"
id = "test.shapes"
name = "Shapes"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
commands.add("shapes", "", function()
    local here = { cell = 0xA9B40019, x = 70, y = 50, z = 94 }
    draw.ring{ position = here, radius = 3, color = 0x00FF00 }
    draw.line{ position = here, to_position = { cell = 0xA9B40019, x = 80, y = 60, z = 94 }, color = 0x0000FF, width = 4 }
    draw.text{ position = here, label = "Camp", height = 2 }
end)
"#;
    let package = Package {
        origin: "shapes".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    run.client.body = Some(Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    ));
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, _| 1.0));
    run.frames(3);
    run.client.say("/shapes");
    run.frames(2);
    let before = run.client.device.depth_tested;
    under_interface(&mut run);
    let d = &run.client.device;
    // The ring's 32 stretches and the line's one, two triangles each, and the text's glyphs.
    assert!(d.depth_tested - before >= 66, "{}", d.depth_tested - before);
    let r = d.raster.as_ref().expect("the frame");
    let count = |c: u32| r.color.iter().filter(|&&p| p == c).count();
    assert!(count(0xFF00_FF00) > 0, "the ring");
    assert!(count(0xFF00_00FF) > 0, "the line");
    assert_eq!(d.stray, 0);
}

/// A test program stops the depth probe's drawing through the test socket, and starts it again:
/// stopped, neither its band nor its control square is drawn and it looks at nothing, so a
/// picture shows the world and the marks as a player sees them.
/// Behaviour: none (a test path of the host's own: the depth probe, switched through the test socket)
#[test]
fn a_test_program_stops_and_restarts_the_depth_probes_drawing() {
    use std::io::{BufRead, BufReader, Write};
    let table = Table::built_in().expect("the table");
    let dir = std::env::temp_dir().join(format!(
        "dereth-retail-host-probe-drawn-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    run.frames(2);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream = BufReader::new(
        std::net::TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"),
    );
    stream
        .get_ref()
        .set_nonblocking(true)
        .expect("non-blocking");
    let mut ask = |run: &mut Run<'_>, request: Value| -> Value {
        let mut line = request.to_string();
        line.push('\n');
        stream.get_mut().write_all(line.as_bytes()).expect("sent");
        let mut answer = String::new();
        for _ in 0..200 {
            run.frame();
            if matches!(stream.read_line(&mut answer), Ok(n) if n > 0) && answer.ends_with('\n') {
                return serde_json::from_str(&answer).expect("JSON");
            }
        }
        panic!("no answer");
    };
    // What a frame of the sky shows under the interface: the pixels drawn on it.
    const BACK: u32 = 0xFF20_4060;
    let drawn = |run: &mut Run<'_>| {
        run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
        under_interface(run);
        let r = run.client.device.raster.as_ref().expect("the frame");
        r.color.iter().filter(|&&c| c != BACK).count()
    };
    assert!(drawn(&mut run) > 0, "the probe draws");
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let a = ask(
        &mut run,
        serde_json::json!({ "token": token, "op": "depth_probe", "drawn": false }),
    );
    assert_eq!(a, serde_json::json!({ "ok": true }));
    run.frame();
    assert_eq!(drawn(&mut run), 0, "nothing drawn");
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l == "the depth probe not drawn, as the test asked"),
        "{log:?}"
    );
    assert!(!log.iter().any(|l| l.contains("depth probe:")), "{log:?}");
    let a = ask(
        &mut run,
        serde_json::json!({ "token": token, "op": "depth_probe", "drawn": true }),
    );
    assert_eq!(a, serde_json::json!({ "ok": true }));
    run.frame();
    assert!(drawn(&mut run) > 0, "drawn again");
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l.starts_with("scene-drawn: depth probe:")),
        "it looks at once: {log:?}"
    );
    let a = ask(
        &mut run,
        serde_json::json!({ "token": token, "op": "depth_probe" }),
    );
    assert_eq!(a["ok"], serde_json::json!(false), "{a}");
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test's look at the plugins' markers in the world (with the depth probe asked for, its band
/// not drawn): for each, where its dot fell, whether the world hid it, its depth and the world's
/// depth there, read back from the frame; a marker behind the camera or outside the view is told
/// as off the screen, so a hidden one is never mistaken for one out of view.
/// Behaviour: plugins.retail.the-plugins-marks-in-the-world-are-drawn-in-the-retail-clients-view
#[test]
fn a_tests_look_says_which_markers_were_drawn_hidden_or_off_the_screen() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    let manifest = r#"
id = "test.looked"
name = "Looked"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
commands.add("look", "", function()
    local function at(x, y, z) return { cell = 0xA9B40019, x = x, y = y, z = z } end
    markers.world:add{ position = { cell = 0xA9C00001, x = 70, y = 30, z = 400 }, label = "Town", color = 0xFF0000 }
    markers.world:add{ position = at(70, 60, 93), label = "Near", color = 0xFF0000 }
    markers.world:add{ position = at(75, 60, 93), label = "Over", color = 0xFF0000, on_top = true }
    markers.world:add{ position = at(70, 10, 93), label = "Behind", color = 0xFF0000 }
    markers.world:add{ position = at(170, 31, 96), label = "Aside", color = 0xFF0000 }
end)
"#;
    let package = Package {
        origin: "looked".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    let me = Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    );
    let v = dereth_plugin_host_retail::world_view::WorldView::new(
        view,
        clip,
        (0.0, 0.0, 800.0, 600.0),
        &me,
    )
    .expect("a camera");
    let (sky, wall) = (
        v.depth_at(dereth_plugin_host_retail::world_view::MARK_FAR),
        v.depth_at(20.0),
    );
    run.client.body = Some(me);
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, y| {
        if y < 300 {
            sky
        } else {
            wall
        }
    }));
    run.frames(2);
    {
        let mut held = hooks.lock().expect("the hooks");
        let h = held.as_mut().expect("hooks");
        h.probe_depth(true);
        h.windows().0.probe_drawn(false);
    }
    run.client.say("/look");
    run.frames(2);
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    under_interface(&mut run);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let line = |label: &str| {
        log.iter()
            .find(|l| l.starts_with(&format!("scene-drawn: mark {label}: ")))
            .unwrap_or_else(|| panic!("{label}: {log:?}"))
            .clone()
    };
    assert!(line("Town").contains(": drawn at "), "{}", line("Town"));
    assert!(
        line("Town").ends_with(&format!(
            "its depth {sky}, the world's depth there {sky} to 0.999"
        )),
        "{}",
        line("Town")
    );
    // The wall at 20 m, between the ladder's 0.99 and the mark's own depth at 30 m.
    let near = v
        .on_screen(&Position::new(
            CellId(0xA9B4_0019),
            Frame::new(Vec3::new(70.0, 60.0, 93.0), Quat::IDENTITY),
        ))
        .expect("in front")
        .z;
    assert!(
        line("Near").ends_with(&format!(
            "its depth {near}, the world's depth there 0.99 to {near}"
        )),
        "{}",
        line("Near")
    );
    assert!(line("Near").contains(": hidden at "), "{}", line("Near"));
    assert!(line("Over").contains(": drawn at "), "{}", line("Over"));
    assert_eq!(
        line("Behind"),
        "scene-drawn: mark Behind: off screen, behind the camera"
    );
    assert!(
        line("Aside").starts_with("scene-drawn: mark Aside: off screen, at "),
        "{}",
        line("Aside")
    );
    assert!(
        !log.iter().any(|l| l.contains("depth probe:")),
        "the band not drawn: {log:?}"
    );
    // Looked at again only when their number changes, or a few seconds on.
    under_interface(&mut run);
    let again = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(!again.iter().any(|l| l.contains(": mark ")), "{again:?}");
}

/// A plugin that puts a blip on the radar at each place `places` names (`cell x y z colour`) on
/// its command.
fn blips(places: &[(u32, f32, f32, f32, u32)]) -> Package {
    let manifest = r#"
id = "test.blips"
name = "Blips"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.radar"]
"#;
    let mut main = String::from("commands.add(\"blips\", \"\", function()\n");
    for &(cell, x, y, z, color) in places {
        main.push_str(&format!(
            "    markers.radar:add{{ position = {{ cell = {cell}, x = {x}, y = {y}, z = {z} }}, color = {color} }}\n"
        ));
    }
    main.push_str("end)\n");
    Package {
        origin: "blips".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.into_bytes()),
        ]
        .into_iter()
        .collect(),
    }
}

/// The plugins' blips are drawn on the client's radar where the radar would draw its own: from
/// the middle of its field of blips, read from the radar's element on the screen, by its radius
/// in pixels over its range (75 metres outdoors, 25 inside, by the player's cell), heading-up,
/// the sum cut toward zero; left out at or past a metre inside the range; dimmed to 65% when 5
/// metres or more above or below the player; and none while the radar is not shown.
/// Behaviour: plugins.retail.the-plugins-blips-are-drawn-on-the-retail-clients-radar
#[test]
fn a_plugins_blips_go_on_the_clients_radar_as_its_own_do() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    use dereth_plugin_host_retail::radar_marks::RadarPanel;
    const HOME: u32 = 0xA9B4_0019;
    const RED: u32 = 0xFF_0000;
    const GREEN: u32 = 0x00_FF00;
    const BLUE: u32 = 0x00_00FF;
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(
            &table,
            None,
            vec![blips(&[
                // 15 m right and 30 m ahead.
                (HOME, 85.0, 60.0, 94.0, RED),
                // 15 m ahead and 10 m up: dimmed.
                (HOME, 70.0, 45.0, 104.0, GREEN),
                // 74.5 m ahead: past a metre inside the range.
                (HOME, 70.0, 104.5, 94.0, BLUE),
            ])],
        )
        .expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let at = |cell: u32, heading: f32| {
        Position::new(
            CellId(cell),
            Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(heading)),
        )
    };
    let radar = RadarPanel {
        left: 680,
        top: 10,
        centre: (60.0, 60.0),
        radius: 50,
        shown: true,
    };
    run.client.body = Some(at(HOME, 0.0));
    run.client.radar = Some(radar);
    run.frames(3);
    run.client.say("/blips");
    run.frames(2);
    const BACK: u32 = 0xFF00_0000;
    // The colours drawn this frame at each pixel that is not the background, by place.
    let seen = |run: &mut Run<'_>| {
        run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
        run.frame();
        let r = run.client.device.raster.take().expect("the frame");
        let mut out = BTreeMap::new();
        for (i, &c) in r.color.iter().enumerate() {
            if c != BACK && [RED, GREEN, BLUE, 0xA5_00, 0xA5_0000].contains(&(c & 0xFF_FFFF)) {
                let i = u32::try_from(i).expect("a pixel");
                out.insert((i % r.width, i / r.width), c & 0xFF_FFFF);
            }
        }
        out
    };
    // A blip is 3 by 3 about its pixel.
    let blip = |out: &BTreeMap<(u32, u32), u32>, (x, y): (u32, u32), c: u32| {
        (x - 1..=x + 1).all(|x| (y - 1..=y + 1).all(|y| out.get(&(x, y)) == Some(&c)))
    };
    // Outdoors, facing north: 75 m to the radar's 50 pixels.
    let out = seen(&mut run);
    assert!(blip(&out, (680 + 70, 10 + 40), RED), "{out:?}");
    assert!(blip(&out, (680 + 60, 10 + 50), 0xA5_00), "dimmed: {out:?}");
    assert!(!out.values().any(|&c| c == BLUE), "past the range: {out:?}");
    assert_eq!(out.len(), 18, "two blips: {out:?}");
    // With a test's depth probe, an account of the radar and each blip, once.
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
    run.frames(2);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let told: Vec<String> = log
        .iter()
        .filter(|l| l.starts_with("radar: ") && !l.starts_with("radar: look: "))
        .cloned()
        .collect();
    assert_eq!(
        told,
        [
            "radar: shown at 680,10, its field's middle 60,60 and radius 50 pixels, its range 75 m",
            "radar: blip (no label) at 750,50, 33.5 m off, colour FF0000",
            "radar: blip (no label) at 740,60, 15.0 m off, colour 00A500",
            "radar: blip (no label) left out, 74.5 m off",
        ]
    );
    // And a look at each as drawn, read back from the frame: two drawn, one off the radar.
    let looked: Vec<String> = log
        .iter()
        .filter(|l| l.starts_with("radar: look: "))
        .cloned()
        .collect();
    assert_eq!(
        looked,
        [
            "radar: look: blip (no label) drawn at 750,50",
            "radar: look: blip (no label) drawn at 740,60",
            "radar: look: blip (no label) off the radar, 74.5 m off",
        ]
    );
    // Facing east: what is ahead and to the right is now to the left and ahead.
    run.client.body = Some(at(HOME, 90.0));
    let out = seen(&mut run);
    assert!(blip(&out, (680 + 40, 10 + 50), RED), "{out:?}");
    // Inside a building: 25 m to the same 50 pixels; the 33.5 m one is out.
    run.client.body = Some(at(0xA9B4_0105, 0.0));
    let out = seen(&mut run);
    assert!(blip(&out, (680 + 60, 10 + 30), 0xA5_00), "{out:?}");
    assert_eq!(out.len(), 9, "one blip: {out:?}");
    // The radar not shown, or not found: none.
    run.client.body = Some(at(HOME, 0.0));
    run.client.radar = Some(RadarPanel {
        shown: false,
        ..radar
    });
    assert!(seen(&mut run).is_empty());
    run.client.radar = None;
    assert!(seen(&mut run).is_empty());
}

/// A plugin's path and its batch are drawn through the world where the client's camera sees them,
/// tested against the depth the world was drawn with: over open ground both are drawn, behind a
/// wall nearer than them neither is, and a batch marked to be drawn over the world is drawn over
/// the wall too. A test's look says, at a few places of each, whether it stands in front of the
/// world there, its depth and the world's depth there, and whether its pixel changed.
/// Behaviour: plugins.retail.the-plugins-paths-and-batches-are-drawn-through-the-retail-clients-view
#[test]
fn a_plugins_path_and_batch_are_drawn_through_the_world_and_hidden_behind_it() {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    let manifest = r#"
id = "test.ways"
name = "Ways"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
local function at(x, y, z) return { cell = 0xA9B40019, x = x, y = y, z = z } end
commands.add("ways", "", function(on_top)
    local points = {}
    for i = 0, 40 do points[#points + 1] = at(70, 40 + i * 0.5, 93) end
    draw.path{ points = points, look = "ribbon", width = 1, height = 0.5, from_player = false, color = 0xFF0000 }
    draw.batch{
        triangles = { { points = { at(60, 50, 93), at(64, 50, 93), at(62, 56, 93) }, color = 0xFF00FF00 } },
        on_top = on_top == "on_top",
    }
end)
"#;
    let package = Package {
        origin: "ways".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    let me = Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    );
    let v = dereth_plugin_host_retail::world_view::WorldView::new(
        view,
        clip,
        (0.0, 0.0, 800.0, 600.0),
        &me,
    )
    .expect("a camera");
    run.client.body = Some(me);
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.frames(2);
    {
        let mut held = hooks.lock().expect("the hooks");
        let h = held.as_mut().expect("hooks");
        h.probe_depth(true);
        h.windows().0.probe_drawn(false);
    }
    const BACK: u32 = 0xFF20_4060;
    // What the look says of each, over the world at `depth` everywhere.
    let looked = |run: &mut Run<'_>, depth: f32| {
        run.client.device.raster = Some(Raster::new(800, 600, BACK, move |_, _| depth));
        let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
        under_interface(run);
        let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
        let line = |what: &str| {
            log.iter()
                .find(|l| {
                    l.starts_with(&format!("scene-drawn: {what}: in front of the world at "))
                        || l.starts_with(&format!("scene-drawn: {what}: drawn over the world at "))
                })
                .unwrap_or_else(|| panic!("{what}: {log:?}"))
                .clone()
        };
        assert!(
            log.iter().any(|l| l.starts_with("scene-drawn: bands: ")
                && l.contains(" triangles, worked out and drawn in ")),
            "{log:?}"
        );
        (line("path 1 of test.ways"), line("batch of test.ways"))
    };
    run.client.say("/ways");
    run.frames(2);
    let all = |l: &str| {
        let (n, of) = l
            .split(" world at ")
            .nth(1)
            .and_then(|r| r.split_once(" of "))
            .expect("counts");
        let of = of.split(' ').next().expect("of");
        (n.parse::<u32>().unwrap(), of.parse::<u32>().unwrap())
    };
    // Over open ground: both drawn at every place looked at, the path its width across.
    let (path, batch) = looked(&mut run, 1.0);
    let (n, of) = all(&path);
    assert!(of >= 3 && n == of && !path.contains(" behind,"), "{path}");
    let r = run.client.device.raster.as_ref().expect("the frame");
    let across = (300..500)
        .filter(|&x| r.color[(381 * r.width + x) as usize] != BACK)
        .count();
    // A metre across about 15 m off: some 35 pixels.
    assert!((20..60).contains(&across), "{across}");
    let (n, of) = all(&batch);
    assert!(of >= 1 && n == of, "{batch}");
    // Behind a wall 5 m off: neither. (Looked at again once their number is the same: a few
    // seconds on.)
    let wall = v.depth_at(5.0);
    run.time += 6.0;
    let (path, batch) = looked(&mut run, wall);
    assert_eq!(all(&path).0, 0, "{path}");
    assert!(
        !path.contains(" drawn,") && !path.contains(" drawn)"),
        "{path}"
    );
    assert_eq!(all(&batch).0, 0, "{batch}");
    // The batch over the world: drawn over the wall.
    run.client.say("/ways on_top");
    run.frames(2);
    run.time += 6.0;
    let (path, batch) = looked(&mut run, wall);
    assert_eq!(all(&path).0, 0, "{path}");
    let (n, of) = all(&batch);
    assert!(n == of && of >= 1, "{batch}");
}

/// A test's look at what is drawn through the world comes when it comes (a journey's way as faint
/// as it starts), once more when it has faded in, and then every few seconds; not in between.
/// Behaviour: plugins.retail.the-plugins-paths-and-batches-are-drawn-through-the-retail-clients-view
#[test]
fn a_tests_look_at_the_bands_comes_again_once_they_have_faded_in() {
    let manifest = r#"
id = "test.faded"
name = "Faded"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
commands.add("path", "", function()
    local points = {}
    for i = 0, 40 do points[#points + 1] = { cell = 0xA9B40019, x = 70, y = 40 + i * 0.5, z = 93 } end
    draw.path{ points = points, look = "ribbon", from_player = false }
end)
"#;
    let package = Package {
        origin: "faded".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    run.client.body = Some(in_holtburg());
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, _| 1.0));
    run.frames(2);
    {
        let mut held = hooks.lock().expect("the hooks");
        let h = held.as_mut().expect("hooks");
        h.probe_depth(true);
        h.windows().0.probe_drawn(false);
    }
    run.client.say("/path");
    run.frames(2);
    // Whether a look came at `t` seconds after the path did.
    let start = run.time;
    let looked_at = |run: &mut Run<'_>, t: f64| {
        let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
        run.time = start + t;
        under_interface(run);
        dereth_plugin_host_retail::hooks::take_log(&hooks)
            .iter()
            .any(|l| l.starts_with("scene-drawn: bands: "))
    };
    let looks: Vec<(f64, bool)> = [0.0, 0.3, 0.7, 1.0, 3.0, 5.8, 6.0]
        .into_iter()
        .map(|t| (t, looked_at(&mut run, t)))
        .collect();
    assert_eq!(
        looks,
        [
            (0.0, true),
            (0.3, false),
            (0.7, true),
            (1.0, false),
            (3.0, false),
            (5.8, true),
            (6.0, false),
        ]
    );
}

/// The plugins' points and lines go on the client's map where the map would put its own markers:
/// across the area its markers go on, read from the map, by the place's map coordinates, north up,
/// from where the map's markers are held on the screen; a point indoors is off the map; and none
/// is drawn while the map is not shown. A test's look reads each point and each line's middle back
/// from the frame.
/// Behaviour: plugins.retail.the-plugins-map-marks-are-drawn-on-the-retail-clients-map
#[test]
fn a_plugins_points_and_line_go_on_the_clients_map_as_its_own_markers_do() {
    use dereth_plugin_host_retail::map_marks::MapPanel;
    let manifest = r#"
id = "test.mapped"
name = "Mapped"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.map"]
"#;
    let main = r#"
commands.add("mapped", "", function()
    markers.map:add{ points = { { ns = 42.5, ew = 33.8 } }, label = "Holtburg", color = 0xFF0000 }
    markers.map:add{ points = { { ns = 0, ew = 0 }, { ns = -20, ew = 20 } }, line = true, label = "Route", color = 0x00FF00 }
    markers.map:add{ points = { { cell = 0x7F0401AD, x = 12, y = -28, z = 0 } }, label = "Below", color = 0x0000FF }
end)
"#;
    let package = Package {
        origin: "mapped".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    let mut run = Run::new(&hooks, &table);
    let map = MapPanel {
        origin: (500, 100),
        area: (6, 8, 247, 258),
        shown: true,
    };
    run.client.body = Some(in_holtburg());
    run.client.map = Some(map);
    run.frames(2);
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    run.client.say("/mapped");
    run.frames(2);
    const BACK: u32 = 0xFF20_4060;
    let colour_at = |run: &Run<'_>, (x, y): (u32, u32)| {
        let r = run.client.device.raster.as_ref().expect("the frame");
        r.color[(y * r.width + x) as usize] & 0xFF_FFFF
    };
    run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    // Looked at again a few seconds on, with the frame to read.
    run.time += 6.0;
    run.frame();
    // Holtburg at 166, 73 in the area; the route's ends at the world's middle (127, 133) and 20
    // south 20 east (150, 157), its middle between them.
    assert_eq!(colour_at(&run, (500 + 166, 100 + 81)), 0xFF_0000);
    assert_eq!(colour_at(&run, (500 + 127, 100 + 133)), 0x00_FF00);
    assert_eq!(colour_at(&run, (500 + 150, 100 + 157)), 0x00_FF00);
    let looked: Vec<String> = dereth_plugin_host_retail::hooks::take_log(&hooks)
        .into_iter()
        .filter(|l| l.starts_with("map: look: "))
        .collect();
    assert_eq!(
        looked,
        [
            "map: look: Holtburg point 1 drawn at 666,181",
            "map: look: Route point 1 drawn at 627,233",
            "map: look: Route line 1 drawn at 638,245",
            "map: look: Route point 2 drawn at 650,257",
            "map: look: Below point 1 off the map",
        ]
    );
    // The map not shown, or not found: nothing on it.
    for map in [
        Some(MapPanel {
            shown: false,
            ..map
        }),
        None,
    ] {
        run.client.map = map;
        run.client.device.raster = Some(Raster::new(800, 600, BACK, |_, _| 1.0));
        run.frame();
        let r = run.client.device.raster.as_ref().expect("the frame");
        assert!(
            !r.color.iter().any(|&c| c & 0xFF_FFFF == 0xFF_0000),
            "{map:?}"
        );
    }
}

/// A plugin's path of the contract's most points (4,096, 2 km), handed over packed (a list of
/// numbers for each field of a point), is taken in the plugin's own call and drawn from the
/// character on: the drawing's work is the path's reach, not its length. With a test's depth
/// probe the host's log says what the frame with the command cost. The test's host runs its
/// plugins unhurried: how long the call takes against its budget is the live run's to show, never
/// a test's on a loaded machine.
/// Behaviour: plugins.retail.the-plugins-paths-and-batches-are-drawn-through-the-retail-clients-view
#[test]
fn a_packed_path_of_the_most_points_is_taken_and_drawn_for_its_reach_alone() {
    let manifest = r#"
id = "test.long"
name = "Long"
version = "0.1.0"
api = "0.7"
contexts = ["pregame", "world"]

[capabilities]
required = ["overlay.world"]
"#;
    let main = r#"
commands.add("long", "", function()
    local cell, x, y, z = {}, {}, {}, {}
    for i = 1, 4096 do
        cell[i], x[i], y[i], z[i] = 0xA9B40019, 70, 31 + i * 0.5, 94
    end
    draw.path{ points = { cell = cell, x = x, y = y, z = z }, look = "ribbon" }
    print("long: taken")
end)
"#;
    let package = Package {
        origin: "long".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    };
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![package]).expect("hooks"),
    ));
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .unhurried();
    let mut run = Run::new(&hooks, &table);
    let (view, clip) = camera_at((70.0, 30.0, 96.0));
    run.client.body = Some(in_holtburg());
    run.client.viewport = Some((0.0, 0.0, 800.0, 600.0));
    run.client.device.view = Some(view);
    run.client.device.projection = Some(clip);
    run.client.device.raster = Some(Raster::new(800, 600, 0xFF20_4060, |_, _| 1.0));
    run.frames(2);
    // With a test's depth probe the host tells what the frame with the command cost.
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(true);
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    run.client.say("/long");
    run.frames(2);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    assert!(
        log.iter()
            .any(|l| l.starts_with("plugins: the host's frame with /long took ")),
        "{log:?}"
    );
    assert!(
        run.client.chat.iter().any(|l| l == "[Long] long: taken"),
        "{:?}",
        run.client.chat
    );

    // The host keeps the whole path and resolves of it what lies within its reach ahead.
    let kept: Vec<usize> = {
        let mut held = hooks.lock().expect("the hooks");
        let (_, host, _) = held.as_mut().expect("hooks").windows();
        host.expect("a host")
            .plugins()
            .overlays()
            .markers
            .iter()
            .map(|m| m.path.len())
            .collect()
    };
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        (2..=200).contains(&kept[0]),
        "{kept:?} places of 4,096 drawn"
    );
    // Drawn: some hundreds of triangles for its 30 metres, not thousands for its 2 km (the test's
    // probe put away, so that only the path is counted).
    hooks
        .lock()
        .expect("the hooks")
        .as_mut()
        .expect("hooks")
        .probe_depth(false);
    let before = run.client.device.triangles;
    under_interface(&mut run);
    let drawn = run.client.device.triangles - before;
    assert!((10..1_000).contains(&drawn), "{drawn} triangles");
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

mod keys {
    //! The player's keys as the plugins reach them (`bindings`), on the retail client's own key map,
    //! over a fake client's: the plugin contract's own cases for key bindings and for plugin command
    //! keys run as their expectations say; the host's key prompt takes the next key the player
    //! presses before the game hears it, never the release of a key pressed before; a key is given
    //! the way the game's key page gives one; the game's key page open holds every change off; and
    //! the host's handler of every key is never left set.

    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use dereth_client_sdk::contract::actions::names::action_for_enum_name;
    use dereth_client_sdk::plugins::Package;
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    use dereth_plugin_host_retail::hooks::{
        on_frame, on_key_press, on_line_typed, on_typed, take_log, Hooks,
    };
    use dereth_plugin_host_retail::keys::{
        Catalogue, Catcher, Device, Press, Row, CTRL, DO_NOTHING,
    };
    use dereth_plugin_host_retail::table::Table;

    use crate::common::{enter_world, Fake, FakeKeys};

    /// The shortcut bar's input map, and the movement keys', which share keys with it.
    const QUICKSLOTS: u32 = 0x1000_000C;
    const MOVEMENT: u32 = 4;
    /// Keys' places on the keyboard.
    const ESC: u32 = 0x01;
    const FIVE: u32 = 0x06;
    const SIX: u32 = 0x07;
    const SEVEN: u32 = 0x08;
    const W: u32 = 0x11;
    const F5: u32 = 0x3F;
    const F6: u32 = 0x40;
    const CONTROL: u32 = 0x1D;

    fn action(name: &str) -> u32 {
        action_for_enum_name(name).expect("a known action").0
    }

    /// The action map the tests' client has: the shortcuts 5 to 7 a player may give keys, in the
    /// shortcut bar's map, which shares keys with the movement keys', whose Walk Forward the player
    /// may not change.
    fn catalogue() -> Catalogue {
        let rows = ["UseQuickSlot_5", "UseQuickSlot_6", "UseQuickSlot_7"]
            .into_iter()
            .map(|n| Row {
                name: n.to_owned(),
                action: action(n),
                map: QUICKSLOTS,
            })
            .collect();
        let sharing = BTreeMap::from([
            (QUICKSLOTS, vec![QUICKSLOTS, MOVEMENT]),
            (MOVEMENT, vec![MOVEMENT, QUICKSLOTS]),
        ]);
        Catalogue::new(rows, sharing, &[MOVEMENT])
    }

    /// The client's keys: 5 and 6 on their shortcuts, W on Walk Forward.
    fn keymap() -> FakeKeys {
        let mut k = FakeKeys::default();
        k.maps.insert(
            QUICKSLOTS,
            vec![
                (FakeKeys::key(FIVE, 0), action("UseQuickSlot_5")),
                (FakeKeys::key(SIX, 0), action("UseQuickSlot_6")),
            ],
        );
        k.maps.insert(
            MOVEMENT,
            vec![(FakeKeys::key(W, 0), action("MovementForward"))],
        );
        k.sharing.insert(QUICKSLOTS, vec![QUICKSLOTS, MOVEMENT]);
        k.sharing.insert(MOVEMENT, vec![MOVEMENT, QUICKSLOTS]);
        k
    }

    /// The hooks of a client whose key map was found, running `packages`, the action map read.
    fn hooks_with(packages: Vec<Package>) -> Hooks {
        let table = Table::built_in().expect("the table");
        let mut h = Hooks::with_packages(&table, None, packages).expect("hooks");
        h.keys_found(true);
        h.use_key_catalogue(catalogue());
        h
    }

    /// A plugin case of the contract's own, from its folder.
    fn case(name: &str) -> Package {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../docs/plugins/conformance/core")
            .join(name);
        dereth_plugin_host_retail::host::package_in(&dir).expect(name)
    }

    /// The console lines a case expects, from its expectations, as the chat shows them: a tab between
    /// the parts as a space, and nothing after the last.
    fn expected_console(name: &str) -> Vec<String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../docs/plugins/conformance/core")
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

    /// What the plugins printed in the chat since `from`, each without the plugin's name before it;
    /// the host's own lines (a plugin loaded) left out.
    fn printed(client: &Fake<'_>, from: usize) -> Vec<String> {
        client.chat[from..]
            .iter()
            .filter(|l| !l.starts_with("[Plugins]"))
            .filter_map(|l| l.split_once("] ").map(|(_, rest)| rest.to_owned()))
            .collect()
    }

    /// A tests' world: the character in it, the client's key map found.
    struct World<'a> {
        hooks: &'a Mutex<Option<Hooks>>,
        client: Fake<'a>,
        t: f64,
    }

    impl<'a> World<'a> {
        fn enter(hooks: &'a Mutex<Option<Hooks>>, table: &Table) -> Self {
            let mut client = Fake::new(hooks);
            client.keymap = Some(keymap());
            let at = Position::new(
                CellId(0xA9B4_0019),
                Frame::new(Vec3::new(80.0, 20.0, 94.0), Quat::IDENTITY),
            );
            let (t, _) = enter_world(hooks, &mut client, table, at);
            Self { hooks, client, t }
        }

        /// `n` frames, a tenth of a second apart.
        fn frames(&mut self, n: u32) {
            for _ in 0..n {
                self.t += 0.1;
                self.client.time = self.t;
                on_frame(self.hooks, &mut self.client, self.t);
            }
        }

        /// A line typed in the chat bar, as the player enters it.
        fn say(&mut self, line: &str) {
            assert!(on_line_typed(self.hooks, line), "{line} is a plugin's");
            self.frames(6);
        }

        /// The player's key at `offset`, pressed and let go with `held` held round it, through the
        /// client's own key path, a second after the last step and a second before the next.
        fn key(&mut self, offset: u32, held: &[u32]) {
            self.frames(10);
            for &h in held {
                self.client_key(h, true);
            }
            self.client_key(offset, true);
            self.client_key(offset, false);
            for &h in held.iter().rev() {
                self.client_key(h, false);
            }
            self.frames(10);
        }

        fn client_key(&mut self, offset: u32, down: bool) {
            use dereth_plugin_host_retail::hooks::Client as _;
            // The window hands a key to the plugins' command keys first.
            let press = Press {
                device: Device::Keyboard,
                offset,
                meta: 0,
                down,
            };
            if !on_key_press(self.hooks, press, false) {
                self.client.test_key(offset, down);
            }
        }

        fn keys(&mut self) -> &mut FakeKeys {
            self.client.keymap.as_mut().expect("its key map")
        }
    }

    /// The contract's case for key bindings, run as its steps say against the client's own key map,
    /// prints what its expectations say: the keys read by name, nothing asked or given without the
    /// player's gesture, the prompt's key with a token, what it would be taken from, the key given and
    /// taken off, a key the game keeps refused, and Esc cancelling. The client's key map ends as the
    /// key page would leave it: 6 on the fifth shortcut and off the sixth, 5 bound to nothing; each
    /// change told to the key page's rows, and the host's handler set once for each prompt and let go.
    /// Behaviour: plugins.retail.a-plugin-reads-and-changes-the-players-keys-on-the-clients-own-key-map
    #[test]
    fn the_contracts_key_bindings_case_runs_as_its_expectations_say_on_the_clients_own_key_map() {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(hooks_with(vec![case("bindings")])));
        let mut w = World::enter(&hooks, &table);
        let from = 0;
        w.frames(10);
        w.say("/keys");
        w.key(SIX, &[]);
        w.key(W, &[]);
        w.key(ESC, &[]);
        w.frames(20);
        assert_eq!(printed(&w.client, from), expected_console("bindings"));
        let k = w.keys();
        assert_eq!(
            k.maps[&QUICKSLOTS],
            [
                (FakeKeys::key(SIX, 0), action("UseQuickSlot_5")),
                (FakeKeys::key(FIVE, 0), DO_NOTHING),
            ]
        );
        assert_eq!(
            k.refreshed,
            [FakeKeys::key(SIX, 0), FakeKeys::key(FIVE, 0)],
            "each change is told to the key page's rows"
        );
        assert_eq!(
            k.catches.iter().filter(|&&on| on).count(),
            3,
            "one set for each prompt"
        );
        assert_eq!(k.catcher, Some(Catcher::Nobody), "and let go after");
        assert!(
            k.to_game.is_empty(),
            "no key reached the game: {:?}",
            k.to_game
        );
    }

    /// The contract's case for plugin command keys, run as its steps say, prints what its
    /// expectations say: a key given to a command runs it as the player typing it would (a gesture),
    /// the action that had the key reads it as taken, and taken off again it runs nothing. The key the
    /// command has is kept from the client, its release too, and the client's key map still gives the
    /// game's action its key: only the host stands in front of it.
    /// Behaviour: plugins.retail.a-key-given-to-a-plugins-command-runs-it-and-the-game-never-hears-it
    #[test]
    fn the_contracts_command_keys_case_runs_as_its_expectations_say_and_the_game_never_hears_the_key(
    ) {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(hooks_with(vec![case("command-keys")])));
        let mut w = World::enter(&hooks, &table);
        w.frames(10);
        w.say("/give");
        w.key(F5, &[]);
        // F5 now runs the command: kept from the client, its release too.
        w.key(F5, &[]);
        w.key(ESC, &[]);
        w.say("/give2");
        w.key(FIVE, &[]);
        w.key(F5, &[]);
        w.frames(20);
        assert_eq!(printed(&w.client, 0), expected_console("command-keys"));
        let k = w.keys();
        // The last F5, given to no command any more, went on to the game; the first never did.
        assert_eq!(k.to_game, [(F5, true), (F5, false)]);
        assert_eq!(
            k.of(action("UseQuickSlot_5"), QUICKSLOTS),
            [FakeKeys::key(FIVE, 0)],
            "the game's own key map keeps its key"
        );
        let held = hooks.lock().expect("the hooks");
        let commands = held.as_ref().expect("the hooks").keys().command_keys();
        assert_eq!(commands.len(), 1);
        assert_eq!(
            commands.values().next().expect("one")[0].key,
            FakeKeys::key(FIVE, 0)
        );
    }

    /// A plugin that asks for a key on `/cap` and tells what it got, gives it to the action named
    /// after `/bind`, reads an action's keys on `/of`, and asks what giving the key to an action would
    /// do on `/check`.
    fn asker() -> Package {
        let manifest = "id = \"test.keys\"\nname = \"Keys\"\nversion = \"0.1.0\"\napi = \"0.10\"\n\
                        [permissions]\n\"act.interactive\" = \"Gives your keys when you ask.\"\n";
        let main = "local token\n\
                    commands.add(\"cap\", \"\", function()\n\
                      task.spawn(function()\n\
                        local k = await(bindings.capture())\n\
                        if k then token = k.token print(\"pressed\", k.key) else print(\"cancelled\") end\n\
                      end)\n\
                    end)\n\
                    commands.add(\"bind\", \"\", function(args)\n\
                      task.spawn(function()\n\
                        local ok, r = pawait(bindings.bind(args, token))\n\
                        print(\"bind\", ok, type(r) == \"table\" and table.concat(r, \",\") or tostring(r))\n\
                      end)\n\
                    end)\n\
                    commands.add(\"of\", \"\", function(args) print(\"of\", table.concat(bindings.of(args), \",\")) end)\n\
                    commands.add(\"check\", \"\", function(args) print(\"check\", bindings.check(args, token).state) end)\n";
        Package {
            origin: "keys".to_owned(),
            files: [
                ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
                ("main.lua".to_owned(), main.as_bytes().to_vec()),
            ]
            .into_iter()
            .collect(),
        }
    }

    /// Only a key pressed after the prompt is up is the player's answer: the release of a key held
    /// from before (the Enter that typed the command, say) is passed over, and the next key pressed
    /// and let go is taken, with the keys held as it went down. Meanwhile the game hears no key and
    /// no character is typed; once the key is taken both reach the client again.
    /// Behaviour: plugins.retail.the-key-prompt-takes-the-players-next-key-before-the-game-hears-it
    #[test]
    fn the_prompt_takes_the_next_key_pressed_not_the_release_of_one_held_from_before() {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(hooks_with(vec![asker()])));
        let mut w = World::enter(&hooks, &table);
        w.frames(10);
        // 7 goes down before the prompt, and the game hears it.
        w.client_key(SEVEN, true);
        w.say("/cap");
        assert_eq!(
            w.keys().catcher,
            Some(Catcher::Host),
            "the prompt has every key"
        );
        assert!(on_typed(&hooks), "and keeps typed characters");
        // Its release, while the prompt is up, is not the answer.
        w.client_key(SEVEN, false);
        w.frames(4);
        assert!(!w.client.chat.iter().any(|l| l.contains("pressed")));
        w.key(F6, &[CONTROL]);
        assert!(
            w.client.chat.iter().any(|l| l.ends_with("pressed Ctrl+F6")),
            "{:?}",
            w.client.chat
        );
        assert_eq!(
            w.keys().to_game,
            [(SEVEN, true)],
            "the game heard only the press before"
        );
        assert_eq!(w.keys().catcher, Some(Catcher::Nobody));
        assert!(!on_typed(&hooks), "typed characters reach the client again");
        let log = take_log(&hooks).join("\n");
        assert!(
            log.contains("bindings: the player pressed Ctrl+F6 for a plugin"),
            "{log}"
        );
    }

    /// A key given to an action whose row already shows as many keys as a row of the key page holds
    /// takes the place of its first, which is bound to nothing; the key comes off what had it, in
    /// every map that shares keys; and the client is told each change for its key page's rows.
    /// Behaviour: plugins.retail.a-plugin-reads-and-changes-the-players-keys-on-the-clients-own-key-map
    #[test]
    fn a_key_given_to_a_full_row_takes_the_place_of_its_first_which_is_bound_to_nothing() {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(hooks_with(vec![asker()])));
        let mut w = World::enter(&hooks, &table);
        let five = action("UseQuickSlot_5");
        w.keys()
            .maps
            .get_mut(&QUICKSLOTS)
            .expect("the map")
            .extend([(FakeKeys::key(F5, 0), five), (FakeKeys::key(F6, 0), five)]);
        w.frames(10);
        w.say("/of UseQuickSlot_5");
        w.say("/cap");
        w.key(SIX, &[]);
        w.say("/bind UseQuickSlot_5");
        w.say("/of UseQuickSlot_5");
        w.say("/of UseQuickSlot_6");
        let lines = printed(&w.client, 0);
        let tail: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert!(
            tail.ends_with(&[
                "of 5,F5,F6",
                "pressed 6",
                "bind true UseQuickSlot_6",
                "of F5,F6,6",
                "of",
            ]),
            "{tail:?}"
        );
        assert_eq!(
            w.keys().maps[&QUICKSLOTS],
            [
                (FakeKeys::key(F5, 0), five),
                (FakeKeys::key(F6, 0), five),
                (FakeKeys::key(FIVE, 0), DO_NOTHING),
                (FakeKeys::key(SIX, 0), five),
            ]
        );
    }

    /// While the game's key page waits for a key of its own, the host's prompt waits for it to let
    /// go of the keys; and while the key page is on the screen no key is given or taken off, so the
    /// page can't undo it.
    /// Behaviour: plugins.retail.a-plugin-reads-and-changes-the-players-keys-on-the-clients-own-key-map
    #[test]
    fn the_prompt_waits_for_the_games_key_page_and_no_key_changes_while_the_page_is_open() {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(hooks_with(vec![asker()])));
        let mut w = World::enter(&hooks, &table);
        w.frames(10);
        w.keys().catcher = Some(Catcher::Other);
        w.say("/cap");
        assert_eq!(
            w.keys().catcher,
            Some(Catcher::Other),
            "the key page keeps the keys"
        );
        let log = take_log(&hooks).join("\n");
        assert!(
            log.contains("the key prompt waits: the game's key page is taking a key"),
            "{log}"
        );
        // The key page lets go; the prompt takes the keys.
        w.keys().catcher = Some(Catcher::Nobody);
        w.frames(2);
        assert_eq!(w.keys().catcher, Some(Catcher::Host));
        w.key(SIX, &[]);
        w.keys().page = true;
        w.say("/bind UseQuickSlot_5");
        assert!(
            printed(&w.client, 0)
                .iter()
                .any(|l| l == "bind false the game's key page is open"),
            "{:?}",
            printed(&w.client, 0)
        );
        assert_eq!(
            w.keys().of(action("UseQuickSlot_5"), QUICKSLOTS),
            [FakeKeys::key(FIVE, 0)]
        );
        w.keys().page = false;
        w.say("/bind UseQuickSlot_5");
        assert_eq!(
            w.keys().of(action("UseQuickSlot_5"), QUICKSLOTS),
            [FakeKeys::key(FIVE, 0), FakeKeys::key(SIX, 0)]
        );
    }

    /// The host's handler of every key, found set with no key asked for, is let go at the frame; and
    /// so it is when the host stops.
    /// Behaviour: plugins.retail.the-key-prompt-takes-the-players-next-key-before-the-game-hears-it
    #[test]
    fn the_hosts_handler_of_every_key_is_never_left_set() {
        let table = Table::built_in().expect("the table");
        let hooks = Mutex::new(Some(hooks_with(vec![asker()])));
        let mut w = World::enter(&hooks, &table);
        w.frames(4);
        w.keys().catcher = Some(Catcher::Host);
        w.frames(1);
        assert_eq!(w.keys().catcher, Some(Catcher::Nobody));
        let log = take_log(&hooks).join("\n");
        assert!(
            log.contains("the host's key handler was left set and is let go"),
            "{log}"
        );
    }

    /// A key given to a plugin's command does nothing while the player types into one of the
    /// client's lines, which hears it as text; and it is kept in the host's own folder, so a host
    /// started again runs the command on it.
    /// Behaviour: plugins.retail.a-key-given-to-a-plugins-command-runs-it-and-the-game-never-hears-it
    #[test]
    fn a_command_key_is_kept_across_starts_and_left_alone_while_the_player_types() {
        let folder =
            std::env::temp_dir().join(format!("dereth-retail-command-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let table = Table::built_in().expect("the table");
        let file = folder
            .join(dereth_plugin_host_retail::host::OWN_DIR)
            .join(dereth_plugin_host_retail::keys::COMMAND_KEYS_FILE);
        {
            let mut h = hooks_with(vec![case("command-keys")]);
            h.keep_in(folder.clone());
            let hooks = Mutex::new(Some(h));
            let mut w = World::enter(&hooks, &table);
            w.frames(10);
            w.say("/give");
            w.key(F5, &[]);
            w.frames(10);
            assert!(
                file.exists(),
                "the command keys are kept in {}",
                file.display()
            );
        }
        let mut h = hooks_with(vec![case("command-keys")]);
        h.keep_in(folder.clone());
        let hooks = Mutex::new(Some(h));
        let mut w = World::enter(&hooks, &table);
        w.frames(10);
        let f5 = |down| Press {
            device: Device::Keyboard,
            offset: F5,
            meta: 0,
            down,
        };
        // Typing in the chat bar: F5 is the client's.
        assert!(!on_key_press(&hooks, f5(true), true));
        assert!(!on_key_press(&hooks, f5(false), false));
        // Not typing: the command runs.
        let from = w.client.chat.len();
        assert!(on_key_press(&hooks, f5(true), false));
        assert!(on_key_press(&hooks, f5(false), false));
        w.frames(6);
        assert_eq!(printed(&w.client, from), ["go 2 true"]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Without the client's key map the host does not offer `bindings`, and says why.
    /// Behaviour: plugins.retail.a-plugin-reads-and-changes-the-players-keys-on-the-clients-own-key-map
    #[test]
    fn without_the_clients_key_map_bindings_is_not_offered() {
        let table = Table::built_in().expect("the table");
        let mut h = Hooks::with_packages(&table, None, Vec::new()).expect("hooks");
        h.keys_found(false);
        h.use_key_catalogue(catalogue());
        let hooks = Mutex::new(Some(h));
        let mut client = Fake::new(&hooks);
        on_frame(&hooks, &mut client, 0.0);
        let held = hooks.lock().expect("the hooks");
        let caps = &held
            .as_ref()
            .expect("the hooks")
            .host()
            .expect("the host")
            .plugins()
            .config()
            .capabilities;
        assert!(!caps.contains(&dereth_client_sdk::plugin_api::HostCapability::Bindings));
        drop(held);
        let log = take_log(&hooks).join("\n");
        assert!(
            log.contains("the client's key map was not all found: bindings is not offered"),
            "{log}"
        );
        let mut h = hooks_with(Vec::new());
        h.keys_found(true);
        let hooks = Mutex::new(Some(h));
        let mut client = Fake::new(&hooks);
        on_frame(&hooks, &mut client, 0.0);
        let held = hooks.lock().expect("the hooks");
        assert!(held.as_ref().and_then(Hooks::host).is_some_and(|h| h
            .plugins()
            .config()
            .capabilities
            .contains(&dereth_client_sdk::plugin_api::HostCapability::Bindings)));
        let _ = CTRL;
    }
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
