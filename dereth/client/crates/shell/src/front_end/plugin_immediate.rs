//! The plugins' windows of their own drawing, on the desktop and in the browser: each frame the
//! host is told the area they are drawn in, their textures are uploaded or let go as the host says
//! they changed, and their frames become overlay items, drawn over the interface's own windows.

use std::collections::BTreeMap;

use crate::present::ClientPresentation;
use dereth_client_contract::overlay::{OverlayItem, OverlaySpace, OverlayTexture};
use dereth_plugin_host::PluginHost;
use dereth_plugin_immediate::lower::{self, Screen};
use dereth_primitives::{TextureData, TextureFormat};

/// The overlay keys the plugins' textures are uploaded under, apart from every other part of the
/// shell's.
const KEY_BASE: u64 = 0x494D_4D00_0000_0000;

/// What the shell keeps of the plugins' own windows from one frame to the next.
#[derive(Debug, Default)]
pub(crate) struct ImmediateHost {
    /// Each plugin's texture, by its id, as the overlay key it is uploaded under.
    keys: BTreeMap<(String, u32), u64>,
    next: u64,
    /// This frame's windows as overlay items, the first plugin's first, each plugin's in the
    /// order it drew them.
    pub items: Vec<OverlayItem>,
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

impl ImmediateHost {
    /// This frame's share: the host told the screen `size` (in its pixels, one to one with the
    /// plugins' logical pixels), and the frames lowered into [`Self::items`]; answers the textures
    /// to upload (with their pixels) and to let go (with none), for [`Self::apply`].
    pub fn frame(
        &mut self,
        host: &mut PluginHost,
        size: (u32, u32),
    ) -> Vec<(OverlayTexture, Option<TextureData>)> {
        let (w, h) = size;
        host.set_immediate_screen(f64::from(w), f64::from(h), 1.0);
        let mut changes = Vec::new();
        let (keys, next) = (&mut self.keys, &mut self.next);
        host.take_immediate_textures(&mut |plugin, id, t| match t {
            Some(t) => {
                let key = *keys.entry((plugin.to_owned(), id)).or_insert_with(|| {
                    *next += 1;
                    KEY_BASE + *next
                });
                changes.push((local(key), Some(bgra(t))));
            }
            None => {
                if let Some(key) = keys.remove(&(plugin.to_owned(), id)) {
                    changes.push((local(key), None));
                }
            }
        });
        let screen = Screen {
            width: w,
            height: h,
            scale: 1.0,
        };
        self.items = host
            .immediate_frames()
            .iter()
            .flat_map(|(plugin, frame)| {
                lower::frame(frame, screen, &|id| {
                    keys.get(&(plugin.clone(), id)).map(|k| local(*k))
                })
            })
            .collect();
        changes
    }

    /// Upload or let go what [`Self::frame`] said changed.
    pub fn apply(
        changes: Vec<(OverlayTexture, Option<TextureData>)>,
        present: &mut dyn ClientPresentation,
    ) {
        for (key, data) in changes {
            match data {
                Some(d) => {
                    if let Err(e) = present.overlay_upload(key, &d) {
                        tracing::debug!("a plugin's texture would not upload: {e}");
                    }
                }
                None => {
                    let _ = present.overlay_release(key);
                }
            }
        }
    }
}

fn local(key: u64) -> OverlayTexture {
    OverlayTexture {
        space: OverlaySpace::Local,
        key,
    }
}

/// A key's name as the plugins know it, from its virtual-key number.
fn key_name(vk: usize) -> Option<String> {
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
            return char::from_u32(u32::try_from(vk).ok()?)
                .map(|c| c.to_ascii_lowercase().to_string());
        }
        0x60..=0x69 => return Some(format!("keypad_{}", vk - 0x60)),
        0x70..=0x87 => return Some(format!("f{}", vk - 0x6F)),
        _ => return None,
    };
    Some(named.to_owned())
}

/// One of the window's events, offered to the plugins' windows of their own drawing before the
/// interface sees it, while they are drawn: whether they keep it from the game. The pointer goes
/// to the frontmost of them under it that takes it; keys and typed text to the one with the focus
/// while it takes them; the paste keystroke, while one takes text, reads the clipboard and pastes
/// into it. The pointer's moves and keys let go reach the game too: it draws the pointer, and may
/// have seen a key go down before a window took the keyboard. While the windows are not drawn,
/// they take nothing.
pub(super) fn route<H: crate::platform::host::Host>(
    cx: &mut super::Cx<'_, H>,
    shell: &mut super::ClientShell<H>,
    event: &dereth_input::host::HostEvent,
) -> bool {
    use dereth_input::host::HostEvent;
    use dereth_input::keys::MouseButton;
    use dereth_plugin_immediate::{Button, Mods};
    if let HostEvent::KeyboardInput { key, pressed, .. } = event {
        let m = &mut shell.plugins.modifiers;
        match key.virtual_key {
            0x11 | 0xA2 | 0xA3 => m.0 = *pressed,
            0x10 | 0xA0 | 0xA1 => m.1 = *pressed,
            0x12 | 0xA4 | 0xA5 => m.2 = *pressed,
            _ => {}
        }
    }
    let (ctrl, shift, alt) = shell.plugins.modifiers;
    if let HostEvent::MouseInput {
        button: MouseButton::Left,
        pressed,
    } = event
    {
        shell.plugins.drag.left_down = *pressed;
    }
    if let HostEvent::CursorMoved { x, y } = event {
        #[allow(clippy::cast_possible_truncation)] // screen pixels
        let at = (*x as f32, *y as f32);
        shell.plugins.drag.pointer = at;
    }
    let Some(host) = super::plugins::host_mut(cx) else {
        return false;
    };
    if !shell.draws_interface() {
        // The game's window losing the focus still lets go of what a window held.
        if let HostEvent::Focused(false) = event {
            host.immediate_unfocused();
        }
        return false;
    }
    match event {
        // The game still follows the pointer, to draw it.
        HostEvent::CursorMoved { .. } => {
            let at = shell.plugins.drag.pointer;
            host.immediate_pointer_moved(at.0, at.1);
            false
        }
        HostEvent::CursorLeft => {
            host.immediate_pointer_left();
            false
        }
        HostEvent::Focused(false) => {
            host.immediate_unfocused();
            false
        }
        // What the pointer carries is dropped as the left button comes up.
        HostEvent::MouseInput {
            button: MouseButton::Left,
            pressed: false,
        } => shell.drag_released(host),
        HostEvent::MouseInput { button, pressed } => {
            let button = match button {
                MouseButton::Left => Button::Left,
                MouseButton::Right => Button::Right,
                MouseButton::Middle => Button::Middle,
                _ => return false,
            };
            host.immediate_button(button, *pressed)
        }
        HostEvent::MouseWheel { notches } => host.immediate_wheel(*notches),
        HostEvent::KeyboardInput { key, pressed, text } => {
            let vk = key.virtual_key;
            // The paste keystroke reads the clipboard for a window that takes text.
            let paste = *pressed && ((ctrl && vk == 0x56) || (shift && vk == 0x2D));
            if paste && host.immediate_wants_paste() {
                use crate::clipboard::HostClipboard;
                let text = shell.shared.host_clipboard.get_text().ok().flatten();
                let Some(host) = super::plugins::host_mut(cx) else {
                    return true;
                };
                host.immediate_paste(text.as_deref().unwrap_or(""));
                return true;
            }
            let mods = Mods { ctrl, shift, alt };
            let taken = key_name(vk).is_some_and(|name| host.immediate_key(&name, *pressed, mods))
                // A key let go reaches the game too, which may have seen it go down.
                && *pressed;
            let typed = match text {
                Some(t) if *pressed && !ctrl && !alt => host.immediate_text(t),
                _ => false,
            };
            taken || typed
        }
        _ => false,
    }
}
