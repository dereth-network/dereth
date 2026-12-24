//! The Dereth client with no window, no device and no UI, driven by a text script of actions.
//!
//! **Depends on** the client SDK (`dereth-client-sdk`) alone among this workspace's crates; the
//! binary also installs a `tracing-subscriber` log on stderr (and in a file, with `--log-file`).
//! **Used by** the client's test kit (`dereth-testkit`); the binary is `--script <file>` around
//! the library, and `--daemon` around [`daemon`].
//!
//! **Must never** depend on any other `dereth-*` crate or on anything under `dereth/client/`
//! (`cargo xtask seams`, `seam: headless deps`), name a key or device message (`seam: action seam
//! code`), or open a window or a graphics device; it opens a socket only to the server
//! `--connect` names and to the world's status `--world-status` names. The only files it reads
//! besides a script are a recorded session under `fixtures/packet-captures/`, the retail data in
//! the directory `--dat-dir` names (else the working directory or the executable's), the password
//! file `--password-file` names and the plugins' folders.
//!
//! It is the runtime's application with nothing plugged in: `NullShell` for the front end,
//! `NullPresentation` for the device, `Platform::headless` for the window and the clock. [`script`]
//! parses, [`run`](mod@run) executes, [`capture`] reads the recordings `login` replays; the library is what
//! the crate's own tests drive, so an end-to-end case is a function call and not a subprocess.
//!
//! One command per line, `#` to the end of a line a comment; `say` keeps everything after its verb
//! verbatim:
//!
//! | command | what it does |
//! |---|---|
//! | `login <session> [<character>]` | replay a recorded session's login; with a character, select it and carry on into the world |
//! | `tick <n>` | run `n` frames |
//! | `hold <action> <secs>` | begin the action, run `secs`, end it: simulated time offline, the wall clock's over a server connection |
//! | `press <action>` | begin the action, run a frame, end it, run a frame |
//! | `begin <action>` / `end <action>` | one edge of the action alone, and the frame it lands in |
//! | `walk <direction> <secs>` | `hold` of a movement action: `forward`, `back`, `left`, `right`, `strafe-left`, `strafe-right` |
//! | `use <object-id>` | the Use request for an object (decimal or `0x` hex) |
//! | `say <text>` | a chat line, as the chat bar sends it |
//! | `dump events` / `dump steps` | the last frame's event log, or only its steps |
//! | `snapshot` | a summary of the game view |
//! | `era` | the era and systems in the game view |
//! | `world <landblock>` | with `--world`, load a world offline with a body at the landblock's middle |
//! | `position` | where the body stands: its cell and block-local origin |
//! | `quit` | stop and shut the client down |
//! | `plugin load <folder>` / `unload <id>` / `reload <id>` / `list` / `console <id>` | manage plugins ([`plugins`]) |
//! | `plugin wait <id> [<secs>]` | wait for a plugin to connect of its own accord (`--plugin-listen`), and load it |
//! | `ui dump` | every plugin window's declared tree |
//! | `ui layout` | every open plugin window laid out, each character a cell: each node's place and size |
//! | `ui click <plugin> <window> <node>` / `ui set … <node> <json>` / `ui close <plugin> <window>` / `ui resize <plugin> <window> <width> <height>` | a player's input on a plugin window |
//! | `immediate press <x> <y> [button]` / `pointer <x> <y>` / `key <name> [ctrl] [shift] [alt]` / `type <text>` / `paste <text>` | a player's input on the plugins' windows of their own drawing, kept on an 800 by 600 screen |
//! | `immediate dump` / `immediate copied` | those windows as kept, and what the plugins copied to the clipboard |
//! | `chat` | the lines queued for the chat windows since the last `chat` |
//! | `run <secs>` / `run forever` | frames at the wall clock's pace over a connection, for `secs` or until stopped (Ctrl+C) or the connection is lost |
//!
//! An `<action>` is a retail action name (`MovementForward`, `MovementJump`, `CameraRotateLeft`) or
//! an id in decimal or `0x` hex; each edge goes into the runtime's action queue and reaches the
//! same handlers a key's action does.
//!
//! By default it loads no world, so `snapshot` reports no coordinates. With `--world` it runs the
//! runtime's device-free world presentation instead of the null one: entering the world over a
//! recording (or `world <landblock>`) builds the world and a local body, and movement actions walk
//! it. Either way it has no UI, because the
//! pre-game screens and the HUD belong to the windowed client; and it captures no images, because
//! there is no device to read one from.

pub mod capture;
pub mod conformance;
pub mod daemon;
pub mod dialogs;
pub mod near;
pub mod plugins;
pub mod published;
pub use dereth_client_sdk::plugin_process as remote;
pub mod run;
pub mod script;

pub use run::{run, Options, RunError, Summary};
pub use script::{parse, Command, Dump, ScriptError};
