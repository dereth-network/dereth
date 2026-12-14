//! The test socket: offered only when the host is started for a test (`--test`), it lets a test
//! program drive the client with no keystrokes.
//!
//! - It listens on `127.0.0.1` alone, on a port the system picks, and writes the address and a
//!   fresh token to its endpoint file, which only the player's account reads.
//! - It is polled from the frame and never blocks it; it starts no thread.
//! - Each request is one line of JSON carrying the token, answered by one line of JSON:
//!   - `{"token": …, "op": "say", "line": "/hello"}`: the line is said at the next frame, through
//!     the client's own path for a line entered in the chat bar, as Enter would give it; answered
//!     `{"ok": true}`.
//!   - `{"token": …, "op": "printed"}`: the lines the host showed in the chat since the last ask,
//!     answered `{"ok": true, "lines": […]}`.
//!   - `{"token": …, "op": "enter", "character": "Name"}`: at the character screen, the named
//!     character of the account enters the world at the next frame, as Enter World would enter it;
//!     answered `{"ok": true, "id": …}`, or an error: not at the character screen, no such
//!     character (with the names the list has). A name is matched as the headless client matches
//!     it: letter case aside, as listed first, then without an administrator's leading `+`.
//!   - `{"token": …, "op": "logout"}`: the character in the world logs off at the next frame;
//!     answered `{"ok": true}`, or an error when no character is in the world. With
//!     `"quit": true` the client ends once the character is off.
//!   - `{"token": …, "op": "panel", "panel": 7, "shown": true}`: one of the client's panels, by
//!     its panel number, shown (or hidden) at the next frame as its toolbar shows it; answered
//!     `{"ok": true}`.
//!   - `{"token": …, "op": "display", "width": 800, "height": 600}`: the client's display changed
//!     to that size at the next frame, as the client itself sizes it for its screens before the
//!     world; without a width and a height, back to the player's own size. Answered
//!     `{"ok": true}`.
//!   - `{"token": …, "op": "depth_probe", "drawn": false}`: a test's depth probe (where the host
//!     was started with it) no longer drawn under the interface from the next frame, nor looked
//!     at; `"drawn": true` draws it again. Answered `{"ok": true}`.
//!   - `{"token": …, "op": "crash"}`: the client crashed on purpose at the next frame, a fault on
//!     its own thread, with the system's error reporting kept from showing anything for it;
//!     answered `{"ok": true}` first.
//!   - `{"token": …, "op": "model"}`: a short account of the host's model of the game, answered
//!     `{"ok": true, "model": {"phase", "objects", "player", "cell", "place", "received", "sent",
//!     "dialogs", "fellowship_box", "portal_space"}}`; `portal_space` is whether the character is
//!     between places (a teleport not yet arrived); `dialogs` is how many dialogs the client has on screen
//!     (its question boxes among them) and `fellowship_box` whether its fellowship invitation's
//!     box is up, each read from the client, null where it can't be (`fellowship_box` until the
//!     client has made one).
//!   - `{"token": …, "op": "ui_click", "x": …, "y": …}`: a left click on the plugins' windows at a
//!     place in the pixels the client draws in, routed from the next frame on as the window's own
//!     clicks are (never through the system); answered `{"ok": true}`.
//!   - `{"token": …, "op": "ui_drag", "from": [x, y], "to": [x, y]}`: the left button pressed at
//!     one place, dragged to the other over a few frames and let go there, routed the same way.
//!   - `{"token": …, "op": "pointer", "x": …, "y": …}`: the pointer moved there;
//!     `{"op": "press", "x": …, "y": …, "button": "left"}` (or `right`, `middle`) a button pressed
//!     and let go there; `{"op": "key", "key": "a"}` a key, by the name the plugins know it by,
//!     pressed and let go; `{"op": "type", "text": "…"}` text typed. Each routed from the next frame
//!     on as the client's window's own input is, to the plugins' windows first (never through the
//!     system); answered `{"ok": true}`.
//!   - `{"token": …, "op": "post", "events": [{"kind": "move" | "down" | "up", "x": …, "y": …}]}`:
//!     mouse messages posted to the client's own game window at the next frame, so the client
//!     itself carries a press or a drag as a player's ([`crate::posted`]): moves and the left
//!     button only, a down always let go, each told in the host's log; answered `{"ok": true}`,
//!     or the rule it broke. With `"hold": true` the down's press is held open for a request with
//!     `"continue": true` (its moves and its up), and let go by itself 0.7 s after its down without
//!     one. A drag's up waits 0.15 s after its last move, the pointer resting there.
//!   - `{"token": …, "op": "pack"}`: the items the pack's grid showed at the last frame and where,
//!     `{"ok": true, "pack": [{"item", "x", "y", "width", "height"}]}` in the pixels the client
//!     draws in, or null while it shows none: each slot's item the one the client finds at its
//!     middle, as a press there takes it.
//!   - `{"token": …, "op": "snapshot"}`: what the plugins' windows showed at the last frame (the
//!     screen, each window and where it was drawn, the host's question and its buttons while one
//!     is up, the bar, the places a press acts on, and what the drawing has done), answered
//!     `{"ok": true, "snapshot": {…}}`.
//!   - `{"token": …, "op": "game_key", "scan": 63, "extended": false, "mods": ["ctrl"]}`: a key of
//!     the keyboard, by its scan code, pressed and let go at the next frame with the keys named in
//!     `mods` (`shift`, `ctrl`, `alt`) held round it, each press and release routed as the client's
//!     window would route its message: to a plugin command key first, else to the client's own key
//!     path, which hands it to the host's key prompt while one waits and to the game's key maps
//!     otherwise. Never sent to a window; each step told in the host's log. Answered
//!     `{"ok": true}`.
//!   - `{"token": …, "op": "screenshot", "path": "….png"}`: a picture of the next frame, read back
//!     from the client's graphics device after the plugins' windows are drawn and written to the
//!     PNG file at `path`; answered `{"ok": true}` at once, and the snapshot's `screenshot` says
//!     when it is written (its size), or why it was not.
//!   - A wrong token is answered `{"ok": false, "error": …}` and the connection closed.

use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::ui::TestInput;

/// The most bytes a request line may hold.
const MAX_LINE: usize = 64 * 1024;

#[derive(Debug)]
struct Conn {
    stream: TcpStream,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
    closing: bool,
}

/// The socket and its connections.
#[derive(Debug)]
pub struct TestSocket {
    listener: TcpListener,
    token: String,
    endpoint: PathBuf,
    conns: Vec<Conn>,
    windows: WindowsSide,
}

/// The plugins' windows' side of the socket: the input asked for, not yet taken, and what the
/// windows showed at the last frame.
#[derive(Debug, Default)]
struct WindowsSide {
    input: Vec<TestInput>,
    /// Mouse messages to post to the client's own window, each request's in order.
    posted: Vec<crate::posted::Plan>,
    /// The keys to give the client's key path, in order.
    keys: Vec<TestKey>,
    /// The items the pack's grid showed at the last frame, and where.
    pack: Value,
    screenshot: Option<PathBuf>,
    snapshot: Value,
}

/// A fresh token: 128 bits from the system's per-process random hashing keys.
fn token() -> String {
    let word = || {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        h.finish()
    };
    format!("{:016x}{:016x}", word(), word())
}

impl TestSocket {
    /// The socket, listening, its address and token written to `endpoint`.
    ///
    /// # Errors
    /// It could not listen, or the file could not be written.
    pub fn open(endpoint: &Path) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let s = Self {
            token: token(),
            endpoint: endpoint.to_owned(),
            conns: Vec::new(),
            windows: WindowsSide::default(),
            listener,
        };
        if let Some(dir) = endpoint.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = json!({ "address": s.address()?.to_string(), "token": s.token }).to_string();
        write_private(endpoint, text.as_bytes())?;
        Ok(s)
    }

    /// Where it listens.
    ///
    /// # Errors
    /// The system does not say.
    pub fn address(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Its token.
    #[must_use]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The input on the plugins' windows asked for since the last call, oldest first.
    pub fn take_test_input(&mut self) -> Vec<TestInput> {
        std::mem::take(&mut self.windows.input)
    }

    /// The items the pack's grid shows at this frame, and where, for the next `pack` asked.
    pub fn set_pack(&mut self, pack: Value) {
        self.windows.pack = pack;
    }

    /// The mouse messages to post to the client's own window asked for since the last call, each
    /// request's in order.
    pub fn take_posted(&mut self) -> Vec<crate::posted::Plan> {
        std::mem::take(&mut self.windows.posted)
    }

    /// The keys to give the client's key path asked for since the last call, in order.
    pub fn take_test_keys(&mut self) -> Vec<TestKey> {
        std::mem::take(&mut self.windows.keys)
    }

    /// Where the last picture of a frame asked for is to be written, if one was asked for since
    /// the last call.
    pub fn take_screenshot(&mut self) -> Option<PathBuf> {
        self.windows.screenshot.take()
    }

    /// What the plugins' windows showed at this frame, for the next `snapshot` asked.
    pub fn set_snapshot(&mut self, snapshot: Value) {
        self.windows.snapshot = snapshot;
    }

    /// One poll, never blocking: new connections taken, requests read and answered. Returns the
    /// lines to say at this frame; `shown` is the lines shown since the last ask, emptied when a
    /// request asks for them; `session` is where the session is, and takes the session's requests.
    pub fn poll(&mut self, shown: &mut Vec<String>, session: &mut SessionOps) -> Vec<String> {
        while let Ok((stream, peer)) = self.listener.accept() {
            if !peer.ip().is_loopback() || stream.set_nonblocking(true).is_err() {
                continue;
            }
            self.conns.push(Conn {
                stream,
                inbox: Vec::new(),
                outbox: Vec::new(),
                closing: false,
            });
        }
        let mut say = Vec::new();
        for c in &mut self.conns {
            let mut buf = [0u8; 4096];
            loop {
                match c.stream.read(&mut buf) {
                    Ok(0) => {
                        c.closing = true;
                        break;
                    }
                    Ok(n) => c.inbox.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => {
                        c.closing = true;
                        break;
                    }
                }
            }
            while let Some(end) = c.inbox.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = c.inbox.drain(..=end).collect();
                let answer = answer(
                    &self.token,
                    &line,
                    shown,
                    &mut say,
                    session,
                    &mut self.windows,
                );
                if answer.get("error").is_some_and(|e| e == "wrong token") {
                    c.closing = true;
                }
                c.outbox.extend_from_slice(answer.to_string().as_bytes());
                c.outbox.push(b'\n');
            }
            if c.inbox.len() > MAX_LINE {
                c.closing = true;
            }
            while !c.outbox.is_empty() {
                match c.stream.write(&c.outbox) {
                    Ok(0) => break,
                    Ok(n) => {
                        c.outbox.drain(..n);
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        }
        self.conns.retain(|c| !(c.closing && c.outbox.is_empty()));
        say
    }
}

impl Drop for TestSocket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.endpoint);
    }
}

/// Where the session is, for the session's requests, and the requests made.
#[derive(Debug, Default)]
pub struct SessionOps {
    /// The character screen is up.
    pub at_character_screen: bool,
    /// A character is in the world.
    pub in_world: bool,
    /// The account's characters: id and name.
    pub characters: Vec<(u32, String)>,
    /// The requests made, in order.
    pub requests: Vec<SessionOp>,
    /// A short account of the host's model of the game, for `model`.
    pub model: Value,
}

/// A request of the session's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionOp {
    /// Enter the world as this character.
    Enter(u32),
    /// Log the character in the world off.
    Logout,
    /// Log the character in the world off and end the client.
    Quit,
    /// Show or hide one of the client's panels, by its panel number.
    Panel { panel: u32, shown: bool },
    /// Change the client's display to a size, or back to the player's own size, as the client
    /// itself does between its screens before the world and the world.
    Display(Option<(u32, u32)>),
    /// Crash the client on purpose, on its own thread.
    Crash,
    /// A test's depth probe drawn under the interface (where it was asked for), or not drawn.
    ProbeDrawn(bool),
}

/// The character of `characters` (id and name) that `wanted` names: letter case aside, the one
/// listed by that name, else one listed by it under an administrator's leading `+`.
#[must_use]
pub fn named(characters: &[(u32, String)], wanted: &str) -> Option<u32> {
    use dereth_client_sdk::contract::pregame::names_character;
    characters
        .iter()
        .find(|(_, n)| n.eq_ignore_ascii_case(wanted))
        .or_else(|| characters.iter().find(|(_, n)| names_character(n, wanted)))
        .map(|&(id, _)| id)
}

/// The answer to one request line.
fn answer(
    token: &str,
    line: &[u8],
    shown: &mut Vec<String>,
    say: &mut Vec<String>,
    session: &mut SessionOps,
    windows: &mut WindowsSide,
) -> Value {
    let Ok(req) = serde_json::from_slice::<Value>(line) else {
        return json!({ "ok": false, "error": "not JSON" });
    };
    if req.get("token").and_then(Value::as_str) != Some(token) {
        return json!({ "ok": false, "error": "wrong token" });
    }
    match req.get("op").and_then(Value::as_str) {
        Some("say") => match req.get("line").and_then(Value::as_str) {
            Some(l) if !l.trim().is_empty() => {
                say.push(l.to_owned());
                json!({ "ok": true })
            }
            _ => json!({ "ok": false, "error": "say needs a line" }),
        },
        Some("printed") => json!({ "ok": true, "lines": std::mem::take(shown) }),
        Some("enter") => {
            let Some(name) = req.get("character").and_then(Value::as_str) else {
                return json!({ "ok": false, "error": "enter needs a character" });
            };
            if !session.at_character_screen {
                return json!({ "ok": false, "error": "not at the character screen" });
            }
            match named(&session.characters, name) {
                Some(id) => {
                    session.requests.push(SessionOp::Enter(id));
                    json!({ "ok": true, "id": id })
                }
                None => {
                    let known: Vec<&str> =
                        session.characters.iter().map(|(_, n)| n.as_str()).collect();
                    json!({
                        "ok": false,
                        "error": format!(
                            "no character named {name} (the list has: {})",
                            if known.is_empty() { "nothing".to_owned() } else { known.join(", ") }
                        ),
                    })
                }
            }
        }
        Some("model") => json!({ "ok": true, "model": session.model.clone() }),
        Some("crash") => {
            session.requests.push(SessionOp::Crash);
            json!({ "ok": true })
        }
        Some("depth_probe") => match req.get("drawn").and_then(Value::as_bool) {
            Some(drawn) => {
                session.requests.push(SessionOp::ProbeDrawn(drawn));
                json!({ "ok": true })
            }
            None => json!({ "ok": false, "error": "depth_probe needs drawn: true or false" }),
        },
        Some("display") => {
            let size = |key: &str| {
                req.get(key)
                    .and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .filter(|&v| v > 0)
            };
            match (
                size("width"),
                size("height"),
                req.get("width").or(req.get("height")),
            ) {
                (Some(w), Some(h), _) => {
                    session.requests.push(SessionOp::Display(Some((w, h))));
                    json!({ "ok": true })
                }
                (None, None, None) => {
                    session.requests.push(SessionOp::Display(None));
                    json!({ "ok": true })
                }
                _ => {
                    json!({ "ok": false, "error": "display needs a width and a height, or neither" })
                }
            }
        }
        Some("panel") => match (
            req.get("panel")
                .and_then(Value::as_u64)
                .and_then(|p| u32::try_from(p).ok()),
            req.get("shown").and_then(Value::as_bool),
        ) {
            (Some(panel), Some(shown)) => {
                session.requests.push(SessionOp::Panel { panel, shown });
                json!({ "ok": true })
            }
            _ => json!({ "ok": false, "error": "panel needs a panel number and shown" }),
        },
        Some("logout") => {
            if session.in_world {
                let quit = req.get("quit").and_then(Value::as_bool) == Some(true);
                session.requests.push(if quit {
                    SessionOp::Quit
                } else {
                    SessionOp::Logout
                });
                json!({ "ok": true })
            } else {
                json!({ "ok": false, "error": "no character is in the world" })
            }
        }
        Some("ui_click") => match (number(&req, "x"), number(&req, "y")) {
            (Some(x), Some(y)) => {
                windows.input.push(TestInput::Click { x, y });
                json!({ "ok": true })
            }
            _ => json!({ "ok": false, "error": "ui_click needs x and y" }),
        },
        Some("pointer") => match (number(&req, "x"), number(&req, "y")) {
            (Some(x), Some(y)) => {
                windows.input.push(TestInput::Pointer { x, y });
                json!({ "ok": true })
            }
            _ => json!({ "ok": false, "error": "pointer needs x and y" }),
        },
        Some("press") => {
            let button = match req.get("button").and_then(Value::as_str).unwrap_or("left") {
                "left" => Some(0),
                "right" => Some(1),
                "middle" => Some(2),
                _ => None,
            };
            match (number(&req, "x"), number(&req, "y"), button) {
                (Some(x), Some(y), Some(button)) => {
                    windows.input.push(TestInput::Press { x, y, button });
                    json!({ "ok": true })
                }
                _ => {
                    json!({ "ok": false, "error": "press needs x and y, and a button of left, right or middle" })
                }
            }
        }
        Some("key") => match req
            .get("key")
            .and_then(Value::as_str)
            .and_then(crate::immediate::key_of)
        {
            Some(key) => {
                windows.input.push(TestInput::Key(key));
                json!({ "ok": true })
            }
            None => {
                json!({ "ok": false, "error": "key needs a key's name, as the plugins know it" })
            }
        },
        Some("type") => match req.get("text").and_then(Value::as_str) {
            Some(text) => {
                windows.input.push(TestInput::Text(text.to_owned()));
                json!({ "ok": true })
            }
            None => json!({ "ok": false, "error": "type needs text" }),
        },
        Some("ui_drag") => match (place(&req, "from"), place(&req, "to")) {
            (Some(from), Some(to)) => {
                windows.input.push(TestInput::Drag { from, to });
                json!({ "ok": true })
            }
            _ => json!({ "ok": false, "error": "ui_drag needs from and to, each [x, y]" }),
        },
        Some("game_key") => match test_key(&req) {
            Ok(k) => {
                windows.keys.push(k);
                json!({ "ok": true })
            }
            Err(why) => json!({ "ok": false, "error": why }),
        },
        Some("snapshot") => json!({ "ok": true, "snapshot": windows.snapshot }),
        // Mouse messages posted to the client's own window ([`crate::posted`]); the socket is a
        // test's alone.
        Some("pack") => json!({ "ok": true, "pack": windows.pack }),
        Some("post") => match crate::posted::plan(&req) {
            Ok(plan) => {
                windows.posted.push(plan);
                json!({ "ok": true })
            }
            Err(why) => json!({ "ok": false, "error": why }),
        },
        Some("screenshot") => match req.get("path").and_then(Value::as_str) {
            Some(p)
                if Path::new(p)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("png")) =>
            {
                windows.screenshot = Some(PathBuf::from(p));
                json!({ "ok": true })
            }
            _ => json!({ "ok": false, "error": "screenshot needs the path of a .png file" }),
        },
        _ => json!({
            "ok": false,
            "error": "the ops are say, printed, enter, logout, model, ui_click, ui_drag, snapshot and screenshot"
        }),
    }
}

/// A test's key for the client's key path: its place on the keyboard (its scan code, the
/// extended bit as 0x80) and the keys held round it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestKey {
    pub offset: u32,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl TestKey {
    /// Its presses and releases in order, each its place, whether it goes down and the keys held
    /// as it does: the held keys down, the key down and up, the held keys up.
    #[must_use]
    pub fn steps(&self) -> Vec<(u32, bool, u32)> {
        /// The held keys' places: Shift, Ctrl and Alt on the left.
        const HELD: [u32; 3] = [0x2A, 0x1D, 0x38];
        let held = [self.shift, self.ctrl, self.alt];
        let meta = crate::keys::meta(self.shift, self.ctrl, self.alt);
        let mut out = Vec::new();
        for (place, on) in HELD.iter().zip(held) {
            if on {
                out.push((*place, true, meta));
            }
        }
        out.push((self.offset, true, meta));
        out.push((self.offset, false, meta));
        for (place, on) in HELD.iter().zip(held).rev() {
            if on {
                out.push((*place, false, meta));
            }
        }
        out
    }
}

/// The `game_key` request's key.
fn test_key(req: &Value) -> Result<TestKey, &'static str> {
    let scan = req
        .get("scan")
        .and_then(Value::as_u64)
        .and_then(|s| u32::try_from(s).ok())
        .filter(|s| (1..0x80).contains(s))
        .ok_or("game_key needs a scan code from 1 to 127")?;
    let extended = req
        .get("extended")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mods: Vec<&str> = req
        .get("mods")
        .and_then(Value::as_array)
        .map(|m| m.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if mods.iter().any(|m| !matches!(*m, "shift" | "ctrl" | "alt")) {
        return Err("game_key's mods are shift, ctrl and alt");
    }
    Ok(TestKey {
        offset: scan | if extended { 0x80 } else { 0 },
        shift: mods.contains(&"shift"),
        ctrl: mods.contains(&"ctrl"),
        alt: mods.contains(&"alt"),
    })
}

/// Number `key` of a request, as the pixels it names.
#[allow(clippy::cast_possible_truncation)]
fn number(req: &Value, key: &str) -> Option<f32> {
    req.get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v as f32)
}

/// Place `key` of a request, `[x, y]` in pixels.
#[allow(clippy::cast_possible_truncation)]
fn place(req: &Value, key: &str) -> Option<(f32, f32)> {
    let a = req.get(key)?.as_array()?;
    let at = |i: usize| {
        a.get(i)?
            .as_f64()
            .filter(|v| v.is_finite())
            .map(|v| v as f32)
    };
    (a.len() == 2).then_some(())?;
    Some((at(0)?, at(1)?))
}

/// `bytes` written to `path`, readable by its owner alone where the system has such modes (a
/// Windows user's own folder is already theirs alone).
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)?.write_all(bytes)
}
