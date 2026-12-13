//! A plugin's windows of its own drawing: its frames of triangles and clips, checked against the
//! interface's limits, its textures, and the overlay batches a presentation draws them with.
//!
//! The frames are read in [`frame`], the textures kept in [`textures`] and the batches made in
//! [`lower`]; the player's input on the windows is routed in [`route`].
//!
//! A plugin with the `ui.immediate` capability sends, each frame it has something new to show,
//! the whole set of its windows: each window's rectangle, what it captures and its cursor, and its
//! lists of triangles, each command of a list over one texture and inside one clip. Everything is
//! in the plugin's logical pixels from the top left of the area the windows are drawn in; the host
//! scales them to the screen. Its textures are RGBA, 8 bits a channel, straight alpha, uploaded
//! under ids of the plugin's own. The frame names nothing of any graphics API, so any host that
//! draws textured triangles with a scissor draws it.
//!
//! **Depends on** the plugin interface's plain values (`dereth-plugin-api`), the overlay a
//! presentation draws (`dereth-ui-overlay`) and the primitives' rectangle (`dereth-primitives`). **Used by** the plugin
//! host, which keeps each plugin's last frame and its textures, and the desktop and browser
//! clients, which draw them.
//!
//! **Must never** reach a device, the platform or the plugin host's own state: it is plain data
//! and arithmetic, and builds for `wasm32-unknown-unknown`.

pub mod frame;
pub mod lower;
pub mod route;
pub mod textures;

pub use frame::{Captures, Command, Cursor, DrawList, Frame, Rect, Vertex, Window, VISIBLE_ALPHA};
pub use route::{Button, Input, Mods, Router, Target};
pub use textures::{Texture, Textures};

#[cfg(test)]
mod tests;
