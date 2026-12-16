//! The plugins' windows of their own drawing (`ui.immediate`), as the retail client draws them:
//! over the plugin host's declared windows, each frame lowered from the draw lists the plugins
//! last sent, as the desktop does, and drawn with the client's own graphics device.
//!
//! - **The screen** the plugins draw in is the client's frame, one of their pixels to one of its
//!   (`ui.immediate.screen`).
//! - **Textures** a plugin makes are put on the device under keys of their own, and let go as it
//!   lets them go; a copy of each is kept, so a new device (the client's graphics reset) gets them
//!   again.
//! - **Input** reaches them first ([`crate::ui::on_event`]): the pointer, the buttons and the wheel
//!   to the frontmost window drawn under the pointer that takes them, keys and typed text to the one
//!   with the focus while it takes them, as the plugin host routes them; what a window keeps, the
//!   game never sees, and a part of a window that draws nothing there passes the pointer on.

use std::collections::{BTreeMap, HashMap};

use dereth_client_sdk::plugins::PluginHost;
use dereth_client_sdk::primitives::{TextureData, TextureFormat};
use dereth_plugin_immediate::lower::{self, Screen};
use dereth_ui_kit::draw::TextureSink as _;
use dereth_ui_overlay::{OverlayItem, OverlaySpace, OverlayTexture};

use crate::draw::{Device, Painter};

/// The screen a conformance run's cases draw in, as its runner gives every host.
pub const CONFORMANCE_SCREEN: (u32, u32) = (800, 600);

/// The keys the plugins' textures are put on the device under, apart from every other picture's.
const KEY_BASE: u64 = 0x494D_4D00_0000_0000;

/// One window of a plugin's, lowered: the plugin, the window's id, and its batches.
#[derive(Debug, Clone)]
pub struct Lowered {
    pub plugin: String,
    pub window: u32,
    pub items: Vec<OverlayItem>,
}

/// What the host keeps of the plugins' own windows from one frame to the next.
#[derive(Debug, Default)]
pub struct Immediate {
    /// Each plugin's texture, by its id, as the key it is put on the device under.
    keys: BTreeMap<(String, u32), u64>,
    next: u64,
    /// A copy of each texture as the device takes it, by its key, for a new device.
    kept: HashMap<u64, TextureData>,
}

fn local(key: u64) -> OverlayTexture {
    OverlayTexture {
        space: OverlaySpace::Local,
        key,
    }
}

/// A texture's RGBA as the device's BGRA.
fn bgra(t: &dereth_plugin_immediate::Texture) -> TextureData {
    let mut px = t.rgba.clone();
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    TextureData {
        width: t.width,
        height: t.height,
        format: TextureFormat::Bgra8,
        levels: vec![px],
    }
}

impl Immediate {
    /// This frame's windows on `device` (`size` its frame): the textures the plugins changed put
    /// on it or let go, any the device lacks put on it again, and every active plugin's windows
    /// lowered, the first plugin's first, each plugin's in the order it drew them.
    pub fn frame(
        &mut self,
        host: &mut PluginHost,
        painter: &mut Painter,
        device: &mut dyn Device,
        size: (u32, u32),
    ) -> Vec<Lowered> {
        let mut changes: Vec<(u64, Option<TextureData>)> = Vec::new();
        let (keys, next) = (&mut self.keys, &mut self.next);
        host.take_immediate_textures(&mut |plugin, id, t| match t {
            Some(t) => {
                let key = *keys.entry((plugin.to_owned(), id)).or_insert_with(|| {
                    *next += 1;
                    KEY_BASE + *next
                });
                changes.push((key, Some(bgra(t))));
            }
            None => {
                if let Some(key) = keys.remove(&(plugin.to_owned(), id)) {
                    changes.push((key, None));
                }
            }
        });
        {
            let mut sink = painter.sink(&mut *device, size);
            for (key, data) in changes {
                match data {
                    Some(d) => {
                        sink.upload(local(key), &d);
                        self.kept.insert(key, d);
                    }
                    None => {
                        sink.release(local(key));
                        self.kept.remove(&key);
                    }
                }
            }
        }
        // A new device (a reset of the client's graphics) has none of them.
        let lost: Vec<u64> = self
            .kept
            .keys()
            .copied()
            .filter(|&k| !painter.has(local(k)))
            .collect();
        if !lost.is_empty() {
            let mut sink = painter.sink(&mut *device, size);
            for key in lost {
                if let Some(d) = self.kept.get(&key) {
                    sink.upload(local(key), d);
                }
            }
        }
        let screen = Screen {
            width: size.0,
            height: size.1,
            scale: 1.0,
        };
        let keys = &self.keys;
        host.immediate_frames()
            .iter()
            .flat_map(|(plugin, frame)| {
                frame.windows.iter().map(move |w| Lowered {
                    plugin: plugin.clone(),
                    window: w.id,
                    items: lower::window(w, screen, &|id| {
                        keys.get(&(plugin.clone(), id)).map(|k| local(*k))
                    }),
                })
            })
            .collect()
    }
}

/// A key's name as the plugins know it, from its virtual-key number; none for a key they are not
/// told of.
#[must_use]
pub fn key_name(vk: u32) -> Option<String> {
    let named = match vk {
        0x08 => "backspace",
        0x09 => "tab",
        0x0D => "enter",
        0x10 | 0xA0 | 0xA1 => "shift",
        0x11 | 0xA2 | 0xA3 => "ctrl",
        0x12 | 0xA4 | 0xA5 => "alt",
        0x1B => "escape",
        0x20 => "space",
        0x21 => "page_up",
        0x22 => "page_down",
        0x23 => "end",
        0x24 => "home",
        0x25 => "left",
        0x26 => "up",
        0x27 => "right",
        0x28 => "down",
        0x2D => "insert",
        0x2E => "delete",
        0x30..=0x39 | 0x41..=0x5A => {
            return char::from_u32(vk).map(|c| c.to_ascii_lowercase().to_string());
        }
        0x60..=0x69 => return Some(format!("keypad_{}", vk - 0x60)),
        0x70..=0x87 => return Some(format!("f{}", vk - 0x6F)),
        _ => return None,
    };
    Some(named.to_owned())
}

/// A key's virtual-key number, by the name the plugins know it by (as [`key_name`] gives it); none
/// for a name not a key's.
#[must_use]
pub fn key_of(name: &str) -> Option<u32> {
    (0x08..=0x87).find(|&vk| key_name(vk).as_deref() == Some(name))
}

/// `text` put on the system's clipboard; nothing where there is none.
pub fn copy(text: &str) {
    #[cfg(windows)]
    {
        let _ = dereth_clipboard::set_text(text);
    }
    #[cfg(not(windows))]
    {
        let _ = text;
    }
}

/// The text on the system's clipboard; none where there is none, or no text on it.
#[must_use]
pub fn clipboard() -> Option<String> {
    #[cfg(windows)]
    {
        dereth_clipboard::get_text().ok().flatten()
    }
    #[cfg(not(windows))]
    {
        None
    }
}
