//! Behaviour: none (a host inside another program: its C interface driven as the Decal plugin drives it)
//!
//! The C interface as the Decal plugin uses it ([`Dll`]); the views and marks its ops describe,
//! kept as Decal would keep them ([`Surface`]); and a recorded session's messages handed over at
//! their own pace, with frames at the rate Dereth's conformance driver runs them ([`Replay`]).
#![allow(unsafe_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_client_sdk::net::client_session::testing::{Corpus, CorpusBlob, Direction};
use dereth_client_sdk::plugin_api::Value;
use dereth_decal_host::ffi;

/// Frames a second, as Dereth's conformance driver runs them.
pub const FRAME_RATE: f64 = 30.0;

/// The folder of this crate's test plugins.
#[must_use]
pub fn plugin_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/plugins")
        .join(name)
}

/// Settings for a run: the plugin folders given, every entry unhurried and no time counted against
/// a plugin's share of a frame (so nothing turns on how fast the machine is), frames only when the
/// run asks, the host named as Dereth's conformance driver names its own, and selecting as
/// Dereth's client does, with no game here to say what it selected.
#[must_use]
pub fn settings(plugins: &[PathBuf]) -> Value {
    Value::map()
        .with(
            "plugins",
            plugins
                .iter()
                .map(|p| Value::from(p.to_string_lossy().into_owned()))
                .collect::<Vec<_>>(),
        )
        .with("untimed", true)
        .with("entry_budget_ms", 10_000.0)
        .with("frames_when_asked", true)
        .with("name", "dereth-conformance")
        .with("selects_itself", true)
}

/// A host behind the C interface.
#[derive(Debug)]
pub struct Dll {
    h: *mut ffi::DerethHost,
}

/// The bytes the interface handed back, as JSON.
fn read_out(p: *const u8, len: usize) -> Value {
    assert!(!p.is_null(), "the interface answers");
    // SAFETY: the interface hands back `len` bytes at `p`, valid until the next call into it.
    let bytes = unsafe { std::slice::from_raw_parts(p, len) };
    Value::from_json(std::str::from_utf8(bytes).expect("UTF-8")).expect("JSON")
}

impl Dll {
    /// A host made from `settings`.
    ///
    /// # Panics
    /// When the interface makes none.
    #[must_use]
    pub fn new(settings: &Value) -> Self {
        let text = settings.to_json();
        // SAFETY: the settings' bytes, read during the call.
        let h = unsafe { ffi::dereth_host_new(text.as_ptr(), text.len()) };
        assert!(!h.is_null(), "the host is made from {text}");
        Self { h }
    }

    pub fn server(&mut self, blob: &[u8], now: f64) {
        // SAFETY: a live host and the blob's bytes.
        unsafe { ffi::dereth_host_server_message(self.h, blob.as_ptr(), blob.len(), now) }
    }

    pub fn client(&mut self, blob: &[u8], now: f64) {
        // SAFETY: a live host and the blob's bytes.
        unsafe { ffi::dereth_host_client_message(self.h, blob.as_ptr(), blob.len(), now) }
    }

    pub fn frame(&mut self, now: f64) {
        // SAFETY: a live host.
        unsafe { ffi::dereth_host_frame(self.h, now) }
    }

    pub fn place(&mut self, landcell: u32, x: f64, y: f64, z: f64, heading: f64) {
        // SAFETY: a live host.
        unsafe { ffi::dereth_host_place(self.h, landcell, x, y, z, heading) }
    }

    pub fn player_moved(&mut self) {
        // SAFETY: a live host.
        unsafe { ffi::dereth_host_player_moved(self.h) }
    }

    /// The object selected in the game, as Decal says (0 for none).
    pub fn selected(&mut self, id: u32) {
        // SAFETY: a live host.
        unsafe { ffi::dereth_host_selected(self.h, id) }
    }

    /// Whether the game's window is in front and its chat line open, as Decal says.
    pub fn game_state(&mut self, focused: bool, chat_open: bool) {
        // SAFETY: a live host.
        unsafe {
            ffi::dereth_host_game_state(self.h, i32::from(focused), i32::from(chat_open));
        }
    }

    /// The player's key bindings, as Decal reads them.
    pub fn bindings(&mut self, bindings: &Value) {
        let text = bindings.to_json();
        // SAFETY: a live host and the bindings' bytes.
        unsafe { ffi::dereth_host_bindings(self.h, text.as_ptr(), text.len()) }
    }

    /// Whether a plugin claims the typed line.
    pub fn typed(&mut self, line: &str) -> bool {
        // SAFETY: a live host and the line's bytes.
        unsafe { ffi::dereth_host_typed(self.h, line.as_ptr(), line.len()) == 1 }
    }

    pub fn view_event(&mut self, key: &str, control: &str, event: &str, value: Value) {
        let text = Value::map()
            .with("key", key)
            .with("control", control)
            .with("event", event)
            .with("value", value)
            .to_json();
        // SAFETY: a live host and the event's bytes.
        unsafe { ffi::dereth_host_view_event(self.h, text.as_ptr(), text.len()) }
    }

    /// The ops since the last call.
    pub fn ops(&mut self) -> Vec<Value> {
        let mut len = 0;
        // SAFETY: a live host and a writable length.
        let p = unsafe { ffi::dereth_host_ops(self.h, &mut len) };
        read_out(p, len).as_list().expect("a list of ops").to_vec()
    }

    pub fn report(&mut self) -> Value {
        let mut len = 0;
        // SAFETY: a live host and a writable length.
        let p = unsafe { ffi::dereth_host_report(self.h, &mut len) };
        read_out(p, len)
    }
}

impl Drop for Dll {
    fn drop(&mut self) {
        // SAFETY: the host this wrapper made, freed once.
        unsafe { ffi::dereth_host_free(self.h) }
    }
}

/// Decal's side of the ops: each view's controls and whether it shows, the marks, the lines
/// printed and hidden, and every other op in order.
#[derive(Debug, Default)]
pub struct Surface {
    pub views: BTreeMap<String, (bool, BTreeMap<String, Value>)>,
    pub marks: BTreeMap<String, Value>,
    pub printed: Vec<String>,
    pub hidden: Vec<String>,
    /// Every op but the views', the marks' and the lines', in order.
    pub calls: Vec<Value>,
}

impl Surface {
    pub fn apply(&mut self, ops: &[Value]) {
        for op in ops {
            let s = |k: &str| op.get(k).as_str().unwrap_or_default().to_owned();
            let controls = |v: &Value| -> Vec<(String, Value)> {
                v.get("controls")
                    .as_list()
                    .unwrap_or_default()
                    .iter()
                    .map(|c| {
                        (
                            c.get("name").as_str().unwrap_or_default().to_owned(),
                            c.clone(),
                        )
                    })
                    .collect()
            };
            match op.get("op").as_str().unwrap_or_default() {
                "view" => {
                    let open = op.get("open").as_bool().unwrap_or(false);
                    self.views
                        .insert(s("key"), (open, controls(op).into_iter().collect()));
                }
                "update" => {
                    if let Some(v) = self.views.get_mut(&s("key")) {
                        v.1.extend(controls(op));
                    }
                }
                "show" => {
                    if let Some(v) = self.views.get_mut(&s("key")) {
                        v.0 = op.get("open").as_bool().unwrap_or(false);
                    }
                }
                "dispose" => {
                    self.views.remove(&s("key"));
                }
                "mark" => {
                    self.marks.insert(s("key"), op.clone());
                }
                "unmark" => {
                    self.marks.remove(&s("key"));
                }
                "print" => self.printed.push(s("text")),
                "hide" => self.hidden.push(s("text")),
                _ => self.calls.push(op.clone()),
            }
        }
    }

    /// The control of view `key` that stands for node `node` (the one that takes `event`'s
    /// value), with its state.
    #[must_use]
    pub fn control(&self, key: &str, node: &str) -> Option<(String, Value)> {
        let (_, controls) = self.views.get(key)?;
        controls
            .iter()
            .find(|(name, c)| c.get("node").as_str() == Some(node) && !name.ends_with('l'))
            .map(|(n, c)| (n.clone(), c.clone()))
    }
}

/// A recorded session handed to a host through the C interface, both ways, at its own pace: frames
/// a fixed step apart from the recording's start, as the client's frames come and Dereth's
/// conformance driver runs them, each after every message that arrived before it.
#[derive(Debug)]
pub struct Replay {
    pub dll: Dll,
    pub surface: Surface,
    blobs: &'static [CorpusBlob],
    next: usize,
    /// The frame before which the server's word that the world is ready was handed over, until
    /// the recorded client enters on it.
    ready_at: Option<f64>,
    /// Until when the server's messages after the recorded client entered the world wait: they
    /// answer an entry the host makes only once its frames have taken in that word, a frame to
    /// receive it and the next to deliver it, as Dereth's driver holds them until it has entered.
    held_until: Option<f64>,
    /// The time of the last frame.
    pub now: f64,
    pub entered_at: f64,
}

/// `0xF7DF Login_EnterGame_ServerReady`, the server's word that the world is ready for the
/// character, and `0xF657 Login_SendEnterWorld`, the client's entry on it.
const ENTER_WORLD_READY: u32 = 0xF7DF;
const ENTER_WORLD: u32 = 0xF657;

fn at(b: &CorpusBlob) -> f64 {
    #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
    let micros = b.t_rel_micros as f64;
    micros / 1e6
}

impl Replay {
    /// `session`'s messages for a host made from `settings`; nothing is fed yet.
    #[must_use]
    pub fn new(settings: &Value, session: &str) -> Self {
        Self {
            dll: Dll::new(settings),
            surface: Surface::default(),
            blobs: &Corpus::shared(session).blobs,
            next: 0,
            ready_at: None,
            held_until: None,
            now: 0.0,
            entered_at: 0.0,
        }
    }

    /// A host with no recording: frames only.
    #[must_use]
    pub fn frames_only(settings: &Value) -> Self {
        Self {
            dll: Dll::new(settings),
            surface: Surface::default(),
            blobs: &[],
            next: 0,
            ready_at: None,
            held_until: None,
            now: 0.0,
            entered_at: 0.0,
        }
    }

    fn take_ops(&mut self) {
        let ops = self.dll.ops();
        self.surface.apply(&ops);
    }

    /// One frame at the current time.
    pub fn frame(&mut self) {
        self.dll.frame(self.now);
        self.take_ops();
    }

    /// The next frame, a step on.
    fn next_frame(&mut self) {
        self.now += 1.0 / FRAME_RATE;
        self.frame();
    }

    fn frames_until(&mut self, t: f64) {
        while self.now + 1.0 / FRAME_RATE <= t {
            self.next_frame();
        }
    }

    /// One recorded message handed over, after the frames before it; the host's frames take it
    /// in, as the client's take what arrived since the last.
    fn feed(&mut self, b: &CorpusBlob) {
        if b.dir == Direction::ServerToClient {
            if let Some(until) = self.held_until.take() {
                while self.now + 1e-9 < until {
                    self.next_frame();
                }
            }
        }
        self.frames_until(at(b));
        match b.dir {
            Direction::ServerToClient => {
                if b.opcode == ENTER_WORLD_READY {
                    self.ready_at = Some(self.now);
                }
                self.dll.server(&b.payload, self.now);
            }
            Direction::ClientToServer => {
                if b.opcode == ENTER_WORLD {
                    self.held_until = self.ready_at.take().map(|t| t + 2.0 / FRAME_RATE);
                }
                self.dll.client(&b.payload, self.now);
            }
        }
        self.take_ops();
    }

    fn in_world(&mut self) -> bool {
        self.dll.report().get("phase").as_str() == Some("in_world")
    }

    /// The recording up to the first frame that finds the character in the world.
    ///
    /// # Panics
    /// When the recording never reaches the world.
    pub fn login(&mut self) {
        while !self.in_world() {
            match self.blobs.get(self.next) {
                Some(b) if at(b) < self.now + 1.0 / FRAME_RATE => {
                    self.next += 1;
                    self.feed(b);
                }
                Some(_) => self.next_frame(),
                None => {
                    // The recording ended first: the next frame takes its last messages.
                    self.next_frame();
                    break;
                }
            }
        }
        assert!(self.in_world(), "the recording reaches the world");
        self.entered_at = self.now;
    }

    /// `secs` more of the recording, frames between its messages.
    pub fn advance(&mut self, secs: f64) {
        let until = self.now + secs;
        while let Some(b) = self.blobs.get(self.next).filter(|b| at(b) <= until) {
            self.next += 1;
            self.feed(b);
        }
        self.frames_until(until);
    }

    /// Seconds since the character entered the world.
    #[must_use]
    pub fn since_entry(&self) -> f64 {
        self.now - self.entered_at
    }

    /// The player types `line`; a frame runs. Answers whether a plugin claimed it.
    pub fn type_line(&mut self, line: &str) -> bool {
        let claimed = self.dll.typed(line);
        self.frame();
        claimed
    }

    /// An event on a view's control; a frame runs.
    pub fn view_event(&mut self, key: &str, control: &str, event: &str, value: Value) {
        self.dll.view_event(key, control, event, value);
        self.frame();
    }

    /// A plugin's console lines.
    pub fn console(&mut self, plugin: &str) -> Vec<String> {
        self.dll
            .report()
            .get("plugins")
            .as_list()
            .unwrap_or_default()
            .iter()
            .find(|p| p.get("id").as_str() == Some(plugin))
            .map(|p| {
                p.get("console")
                    .as_list()
                    .unwrap_or_default()
                    .iter()
                    .map(|l| l.as_str().unwrap_or_default().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A plugin's status word, or `absent`.
    pub fn status(&mut self, plugin: &str) -> String {
        self.dll
            .report()
            .get("plugins")
            .as_list()
            .unwrap_or_default()
            .iter()
            .find(|p| p.get("id").as_str() == Some(plugin))
            .map_or_else(
                || "absent".to_owned(),
                |p| p.get("status").as_str().unwrap_or_default().to_owned(),
            )
    }
}
