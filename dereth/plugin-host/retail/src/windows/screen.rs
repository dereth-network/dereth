//! The plugins' windows on the 32-bit Windows side: the client's graphics device as the drawing
//! reaches it ([`crate::draw::Device`]), and the game window's messages handed to the layer
//! before the client sees them.
//!
//! - **The device** is the one the client draws each frame with, read through `render-device` at
//!   each frame. Its methods are Direct3D 9's, called by their place in its published interface.
//! - **The window** (`game-window`) is subclassed the first frame it exists: each mouse and key
//!   message goes to [`crate::ui::on_event`] first, and on to the client's own procedure unless
//!   the layer keeps it. While the layer holds a button the window keeps the pointer, so a drag
//!   carries on outside it.
//!
//! Everything here runs on the client's main thread.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GetClientRect, GetForegroundWindow, GetMessageTime, IsIconic, SetWindowLongW,
    GWL_WNDPROC, WM_CAPTURECHANGED, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSCHAR, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WM_XBUTTONDBLCLK, WM_XBUTTONDOWN, WM_XBUTTONUP, WNDPROC,
};

use crate::draw::{Device, Saved, Texture, TextureDesc, Vertex};
use crate::hooks::Hooks;
use crate::table::Table;
use crate::ui::{on_window_message, Capture, Event};

/// Where the renderer and the game window are, from the table.
#[derive(Debug, Clone, Copy)]
struct Places {
    /// Holds the renderer.
    renderer: usize,
    /// Where the renderer holds its graphics device.
    device: usize,
    /// Holds the game window's handle.
    window: usize,
}

static PLACES: OnceLock<Places> = OnceLock::new();
/// The window subclassed, and the client's own procedure for it.
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static CLIENTS_PROC: AtomicUsize = AtomicUsize::new(0);
/// Where the client keeps the id of the object it has selected, from the table; zero where it was
/// not found.
pub(super) static SELECTED_AT: AtomicUsize = AtomicUsize::new(0);
/// The size of what was last drawn on, width in the high half: the window's pixels are scaled to
/// it.
static TARGET: AtomicUsize = AtomicUsize::new(0);

/// At start: where the renderer and the window are, when the table's entries for them matched,
/// and the game's window art read from the client's own folder. Without them the windows are
/// not drawn and the client's input is never looked at.
pub(super) fn arm(
    table: &Table,
    addresses: &std::collections::BTreeMap<String, u32>,
    hooks: &mut Hooks,
) {
    let at = |name: &str| addresses.get(name).map(|&a| a as usize);
    let field = table
        .entry("render-device")
        .and_then(|e| e.field("device"))
        .map(|v| v as usize);
    let (Some(renderer), Some(device), Some(window)) =
        (at("render-device"), field, at("game-window"))
    else {
        return;
    };
    let _ = PLACES.set(Places {
        renderer,
        device,
        window,
    });
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
    {
        hooks.windows().0.read_art(dir);
    }
}

/// The client's graphics device at this frame, once the client has made it; the game window
/// subclassed the first frame it exists.
pub(super) fn device() -> Option<Box<dyn Device>> {
    let p = PLACES.get()?;
    // SAFETY: the table's `game-window` read, checked through its anchor: the window's handle,
    // null until the window exists.
    let hwnd = unsafe { *(p.window as *const usize) };
    if hwnd != 0 && WINDOW.load(Ordering::Relaxed) != hwnd {
        subclass(hwnd);
    }
    // SAFETY: the table's `render-device` read, checked through its anchor: the renderer, null
    // until it exists, holding the graphics device at its `device` field.
    let dev = unsafe {
        let renderer = *(p.renderer as *const usize);
        if renderer == 0 {
            return None;
        }
        *((renderer + p.device) as *const usize)
    };
    (dev != 0).then(|| Box::new(D3d9(dev as *mut c_void)) as Box<dyn Device>)
}

/// The game window as a frame reads it: whether the player is using it, whether it is minimized,
/// and its drawing area's size; none until the window exists.
pub(super) fn window_seen() -> Option<crate::hooks::WindowSeen> {
    let p = PLACES.get()?;
    // SAFETY: the table's `game-window` read, checked through its anchor: the window's handle,
    // null until the window exists.
    let hwnd = unsafe { *(p.window as *const usize) };
    if hwnd == 0 {
        return None;
    }
    let hwnd = hwnd as HWND;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: the game window's handle, read this frame; each call only reads the window's state.
    let (foreground, minimized, sized) = unsafe {
        (
            GetForegroundWindow() == hwnd,
            IsIconic(hwnd) != 0,
            GetClientRect(hwnd, &raw mut rect) != 0,
        )
    };
    let size = |a: i32, b: i32| u32::try_from(b - a).unwrap_or(0);
    Some(crate::hooks::WindowSeen {
        foreground,
        minimized,
        width: if sized {
            size(rect.left, rect.right)
        } else {
            0
        },
        height: if sized {
            size(rect.top, rect.bottom)
        } else {
            0
        },
    })
}

fn subclass(hwnd: usize) {
    // SAFETY: the game window's handle, read this frame; its procedure is replaced by ours, which
    // hands every message on to the one it replaces. In a 32-bit process every address fits.
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    let old = unsafe {
        SetWindowLongW(
            hwnd as HWND,
            GWL_WNDPROC,
            window_proc as *const () as usize as i32,
        )
    };
    if old != 0 {
        CLIENTS_PROC.store(old as u32 as usize, Ordering::Relaxed);
        WINDOW.store(hwnd, Ordering::Relaxed);
    }
}

/// A place in the window's pixels, as the pixels the client draws in.
fn scaled(hwnd: HWND, x: i32, y: i32) -> (f32, f32) {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let target = TARGET.load(Ordering::Relaxed);
    #[allow(clippy::cast_precision_loss)]
    let (tw, th) = ((target >> 16) as f32, (target & 0xFFFF) as f32);
    // SAFETY: the game window's own handle, as its procedure was given it.
    let ok = unsafe { GetClientRect(hwnd, &mut r) } != 0;
    #[allow(clippy::cast_precision_loss)]
    let (cw, ch) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    #[allow(clippy::cast_precision_loss)]
    let (x, y) = (x as f32, y as f32);
    if !ok || cw <= 0.0 || ch <= 0.0 || tw <= 0.0 || th <= 0.0 {
        return (x, y);
    }
    (x * tw / cw, y * th / ch)
}

/// A place in the pixels the client draws in, as the window's own pixels ([`scaled`] undone).
fn unscaled(hwnd: HWND, x: f32, y: f32) -> (i32, i32) {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let target = TARGET.load(Ordering::Relaxed);
    #[allow(clippy::cast_precision_loss)]
    let (tw, th) = ((target >> 16) as f32, (target & 0xFFFF) as f32);
    // SAFETY: the game window's own handle.
    let ok = unsafe { GetClientRect(hwnd, &mut r) } != 0;
    #[allow(clippy::cast_precision_loss)]
    let (cw, ch) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let (x, y) = if !ok || cw <= 0.0 || ch <= 0.0 || tw <= 0.0 || th <= 0.0 {
        (x, y)
    } else {
        (x * cw / tw, y * th / ch)
    };
    (
        dereth_client_sdk::num::to_i32(x.round()),
        dereth_client_sdk::num::to_i32(y.round()),
    )
}

/// A test's mouse message posted to the client's own game window, the one the host subclassed,
/// once that window is checked to be the client's, in this process ([`crate::posted`]).
pub(super) fn post_mouse(message: &crate::posted::Posted, down: bool) -> Result<String, String> {
    use crate::posted::Kind;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowThreadProcessId, IsWindow, PostMessageW,
    };
    let hwnd = WINDOW.load(Ordering::Relaxed) as HWND;
    if hwnd.is_null() {
        return Err("the client's game window is not the host's yet".to_owned());
    }
    let mut pid = 0_u32;
    // SAFETY: a window handle the host subclassed, and a place for its process's number.
    let mine = unsafe {
        IsWindow(hwnd) != 0
            && GetWindowThreadProcessId(hwnd, &mut pid) != 0
            && pid == GetCurrentProcessId()
    };
    if !mine {
        return Err(format!(
            "the window {hwnd:p} is not the client's own game window"
        ));
    }
    let (x, y) = unscaled(hwnd, message.x, message.y);
    let msg = match message.kind {
        Kind::Move => WM_MOUSEMOVE,
        Kind::Down => WM_LBUTTONDOWN,
        Kind::Up => WM_LBUTTONUP,
    };
    // MK_LBUTTON while the left button is down.
    let wparam: WPARAM = usize::from(down);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let place = (u32::from(y as i16 as u16) << 16) | u32::from(x as i16 as u16);
    #[allow(clippy::cast_possible_wrap)]
    let lparam = place as i32 as LPARAM;
    // SAFETY: the client's own window, checked above; a mouse message's place as the system packs it.
    if unsafe { PostMessageW(hwnd, msg, wparam, lparam) } == 0 {
        return Err(format!("the system did not post it to {hwnd:p}"));
    }
    Ok(format!(
        "to the game window {hwnd:p} at {x},{y} (the window's pixels)"
    ))
}

/// Whether the client's game window has the pointer's capture now; none before the host has it.
pub(super) fn window_captures() -> Option<bool> {
    let hwnd = WINDOW.load(Ordering::Relaxed) as HWND;
    // SAFETY: none; whose the capture is.
    (!hwnd.is_null()).then(|| unsafe { GetCapture() } == hwnd)
}

/// A move's place off the client's screen, (-1, -1) in the window's pixels, as a message's place.
fn off_screen_lparam() -> LPARAM {
    #[allow(clippy::cast_possible_truncation)]
    let off = crate::ui::OFF_SCREEN as i32 as i16 as u16;
    let v = (u32::from(off) << 16) | u32::from(off);
    v as i32 as LPARAM
}

/// The signed 16-bit halves of a message's place.
#[allow(clippy::cast_possible_truncation)]
fn halves(lparam: LPARAM) -> (i32, i32) {
    let v = lparam as u32;
    (
        i32::from((v & 0xFFFF) as u16 as i16),
        i32::from((v >> 16) as u16 as i16),
    )
}

/// What the layer reads of a message, if anything.
fn event_of(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Event> {
    let button = |button, down| Some(Event::Button { button, down });
    match msg {
        WM_MOUSEMOVE => {
            let (x, y) = halves(lparam);
            let (x, y) = scaled(hwnd, x, y);
            Some(Event::Move { x, y })
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => button(0, true),
        WM_LBUTTONUP => button(0, false),
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => button(1, true),
        WM_RBUTTONUP => button(1, false),
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => button(2, true),
        WM_MBUTTONUP => button(2, false),
        WM_MOUSEWHEEL => {
            #[allow(clippy::cast_possible_truncation)]
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
            Some(Event::Wheel {
                notches: f32::from(delta) / 120.0,
            })
        }
        #[allow(clippy::cast_possible_truncation)]
        WM_KEYDOWN => Some(Event::Key {
            key: wparam as u32,
            down: true,
        }),
        #[allow(clippy::cast_possible_truncation)]
        WM_KEYUP => Some(Event::Key {
            key: wparam as u32,
            down: false,
        }),
        #[allow(clippy::cast_possible_truncation)]
        WM_CHAR => char::from_u32(wparam as u32).map(Event::Char),
        WM_KILLFOCUS | WM_CAPTURECHANGED => Some(Event::Lost),
        _ => None,
    }
}

/// A key or button message as the plugin command keys are matched against it, with the keys held
/// as the system has them; none for any other message.
#[allow(clippy::cast_possible_truncation)]
fn press_of(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<crate::keys::Press> {
    use crate::keys::{button_offset, key_offset, Device, Press};
    let button = |b: u32, down: bool| Some((Device::Mouse, button_offset(b), down));
    let (device, offset, down) = match msg {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            // A key held down repeats its message: only its first press counts.
            if lparam as u32 & 0x4000_0000 != 0 {
                return None;
            }
            (Device::Keyboard, key_offset(lparam as u32), true)
        }
        WM_KEYUP | WM_SYSKEYUP => (Device::Keyboard, key_offset(lparam as u32), false),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => button(0, true)?,
        WM_LBUTTONUP => button(0, false)?,
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => button(1, true)?,
        WM_RBUTTONUP => button(1, false)?,
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => button(2, true)?,
        WM_MBUTTONUP => button(2, false)?,
        // The side buttons, numbered from one in the message's high half.
        WM_XBUTTONDOWN | WM_XBUTTONDBLCLK => button(2 + ((wparam >> 16) & 0xFFFF) as u32, true)?,
        WM_XBUTTONUP => button(2 + ((wparam >> 16) & 0xFFFF) as u32, false)?,
        _ => return None,
    };
    // SAFETY: none; the keys' state as the messages so far left it.
    let held = |vk: u16| unsafe { GetKeyState(i32::from(vk)) } < 0;
    Some(Press {
        device,
        offset,
        meta: crate::keys::meta(held(VK_SHIFT), held(VK_CONTROL), held(VK_MENU)),
        down,
    })
}

/// The game window's procedure while the host runs: the layer first, then the client's own.
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let delivered = std::panic::catch_unwind(|| {
        let event = event_of(hwnd, msg, wparam, lparam)?;
        // SAFETY: none; the system's clock as the message carries it.
        #[allow(clippy::cast_sign_loss)]
        let time = unsafe { GetMessageTime() } as u32;
        // SAFETY: none; whether this window has the pointer's capture.
        let captures = unsafe { GetCapture() } == hwnd;
        Some(on_window_message(&super::HOOKS.0, event, time, captures))
    })
    .ok()
    .flatten();
    if let Some(d) = delivered {
        // SAFETY: the window's own handle.
        unsafe {
            match d.capture {
                Capture::Take => {
                    SetCapture(hwnd);
                }
                Capture::Release => {
                    ReleaseCapture();
                }
                Capture::Leave => {}
            }
        }
        match d.to_client {
            None => return 0,
            // A move off the client's screen, in the window's own pixels.
            Some(Event::Move { x, y }) if x < 0.0 || y < 0.0 => {
                let old = CLIENTS_PROC.load(Ordering::Relaxed);
                let off = off_screen_lparam();
                // SAFETY: the client's own procedure for this window, as `subclass` found it,
                // called as the system calls it for a move.
                return unsafe {
                    let old: WNDPROC = std::mem::transmute::<usize, WNDPROC>(old);
                    CallWindowProcW(old, hwnd, WM_MOUSEMOVE, wparam, off)
                };
            }
            Some(_) => {}
        }
    }
    // The plugins' command keys: a key or button the client would hear is matched first, and one
    // given to a command is kept from the client (unless the player is typing), its release too,
    // and the character its press types. While the host's key prompt has every key, typed
    // characters reach nothing.
    let kept = std::panic::catch_unwind(|| {
        if let Some(press) = press_of(msg, wparam, lparam) {
            let typing = press.down && super::typing();
            return crate::hooks::on_key_press(&super::HOOKS.0, press, typing);
        }
        matches!(msg, WM_CHAR | WM_SYSCHAR) && crate::hooks::on_typed(&super::HOOKS.0)
    })
    .unwrap_or(false);
    if kept {
        // A side button's message is answered as handled.
        return LRESULT::from(matches!(
            msg,
            WM_XBUTTONDOWN | WM_XBUTTONUP | WM_XBUTTONDBLCLK
        ));
    }
    let old = CLIENTS_PROC.load(Ordering::Relaxed);
    // The client handles a press of the player's here, on this call: a change of its selection
    // made while it does is the player's own, by the mouse or a key.
    let pressed = players_press(msg);
    let before = pressed.and_then(|_| selected());
    // SAFETY: the client's own procedure for this window, as `subclass` found it, called as the
    // system would have called it.
    let answer = unsafe {
        let old: WNDPROC = std::mem::transmute::<usize, WNDPROC>(old);
        CallWindowProcW(old, hwnd, msg, wparam, lparam)
    };
    if let (Some(mouse), Some(before)) = (pressed, before) {
        if let Some(after) = selected().filter(|a| *a != before) {
            let _ = std::panic::catch_unwind(|| {
                crate::hooks::on_player_selected(&super::HOOKS.0, after, mouse);
            });
        }
    }
    answer
}

/// Whether `msg` is a press of the player's that the client may select with: `Some(true)` for the
/// mouse's buttons and wheel, `Some(false)` for a key.
fn players_press(msg: u32) -> Option<bool> {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP
        | WM_RBUTTONDBLCLK | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_MBUTTONDBLCLK | WM_MOUSEWHEEL
        | WM_XBUTTONDOWN | WM_XBUTTONUP | WM_XBUTTONDBLCLK => Some(true),
        WM_KEYDOWN | WM_KEYUP | WM_CHAR | WM_SYSKEYDOWN | WM_SYSKEYUP => Some(false),
        _ => None,
    }
}

/// The id of the object the client has selected (zero for none); `None` where the table did not
/// find where it keeps it.
fn selected() -> Option<u32> {
    let at = SELECTED_AT.load(Ordering::Relaxed);
    // SAFETY: the table's `selected-object` read, checked through its anchor: the selected
    // object's id, a word of the client's own data.
    (at != 0).then(|| unsafe { *(at as *const u32) })
}

/// The client's Direct3D 9 device.
struct D3d9(*mut c_void);

/// The place of each method the drawing calls in Direct3D 9's published interfaces.
mod slot {
    pub const RELEASE: usize = 2;
    pub const TEST_COOPERATIVE_LEVEL: usize = 3;
    pub const CREATE_TEXTURE: usize = 23;
    pub const GET_RENDER_TARGET: usize = 38;
    pub const GET_DEPTH_STENCIL_SURFACE: usize = 40;
    pub const BEGIN_SCENE: usize = 41;
    pub const END_SCENE: usize = 42;
    pub const GET_TRANSFORM: usize = 45;
    pub const SET_VIEWPORT: usize = 47;
    pub const SET_SCISSOR_RECT: usize = 75;
    pub const GET_SCISSOR_RECT: usize = 76;
    pub const SET_RENDER_STATE: usize = 57;
    pub const GET_RENDER_STATE: usize = 58;
    pub const CREATE_STATE_BLOCK: usize = 59;
    pub const SET_TEXTURE: usize = 65;
    pub const GET_TEXTURE_STAGE_STATE: usize = 66;
    pub const SET_TEXTURE_STAGE_STATE: usize = 67;
    pub const SET_SAMPLER_STATE: usize = 69;
    pub const DRAW_PRIMITIVE_UP: usize = 83;
    pub const SET_FVF: usize = 89;
    pub const SET_VERTEX_SHADER: usize = 92;
    pub const SET_PIXEL_SHADER: usize = 107;
    /// A state block's.
    pub const APPLY: usize = 5;
    /// A texture's.
    pub const LOCK_RECT: usize = 19;
    pub const UNLOCK_RECT: usize = 20;
    /// A surface's.
    pub const GET_DESC: usize = 12;
    pub const SURFACE_LOCK_RECT: usize = 13;
    pub const SURFACE_UNLOCK_RECT: usize = 14;
    /// The device's, for reading a frame back.
    pub const CREATE_RENDER_TARGET: usize = 28;
    pub const GET_RENDER_TARGET_DATA: usize = 32;
    pub const STRETCH_RECT: usize = 34;
    pub const CREATE_OFFSCREEN_PLAIN_SURFACE: usize = 36;
}

/// Method `slot` of the interface `obj` points to.
///
/// # Safety
/// `obj` is a live Direct3D 9 object whose interface has a method at `slot`.
unsafe fn method(obj: *mut c_void, slot: usize) -> *const c_void {
    // SAFETY: as this function's contract says: an interface pointer points at its table of
    // methods.
    unsafe { *(*(obj as *const *const *const c_void)).add(slot) }
}

/// `D3DPT_TRIANGLELIST`.
const TRIANGLE_LIST: u32 = 4;
/// `D3DSBT_ALL`.
const ALL_STATE: u32 = 1;

#[repr(C)]
struct Viewport {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    min_z: f32,
    max_z: f32,
}

#[repr(C)]
struct Locked {
    pitch: i32,
    bits: *mut u8,
}

/// The parts of a surface's description read: its size.
#[repr(C)]
#[derive(Default)]
struct SurfaceDesc {
    format: u32,
    kind: u32,
    usage: u32,
    pool: u32,
    multisample: u32,
    quality: u32,
    width: u32,
    height: u32,
}

type Fn0 = unsafe extern "system" fn(*mut c_void) -> i32;
type Fn1 = unsafe extern "system" fn(*mut c_void, u32) -> i32;
type Fn2 = unsafe extern "system" fn(*mut c_void, u32, u32) -> i32;
type Fn3 = unsafe extern "system" fn(*mut c_void, u32, u32, u32) -> i32;
type FnPtr = unsafe extern "system" fn(*mut c_void, *const c_void) -> i32;
type FnIdxPtr = unsafe extern "system" fn(*mut c_void, u32, *mut c_void) -> i32;
type FnOut = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
type FnDraw = unsafe extern "system" fn(*mut c_void, u32, u32, *const c_void, u32) -> i32;
type FnCreateTexture = unsafe extern "system" fn(
    *mut c_void,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    *mut *mut c_void,
    *mut c_void,
) -> i32;
type FnLock = unsafe extern "system" fn(*mut c_void, u32, *mut Locked, *const c_void, u32) -> i32;
type FnSurfaceLock = unsafe extern "system" fn(*mut c_void, *mut Locked, *const c_void, u32) -> i32;
type FnCreateRenderTarget = unsafe extern "system" fn(
    *mut c_void,
    u32,
    u32,
    u32,
    u32,
    u32,
    i32,
    *mut *mut c_void,
    *mut c_void,
) -> i32;
type FnCreatePlain = unsafe extern "system" fn(
    *mut c_void,
    u32,
    u32,
    u32,
    u32,
    *mut *mut c_void,
    *mut c_void,
) -> i32;
type FnTwo = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;
type FnStretch = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    *const c_void,
    *mut c_void,
    *const c_void,
    u32,
) -> i32;

/// `D3DPOOL_SYSTEMMEM`: memory the processor reads.
const SYSTEM_MEMORY: u32 = 2;
/// `D3DLOCK_READONLY`.
const READ_ONLY: u32 = 0x10;
/// The frame's pixel formats read back: four bytes a pixel (alpha or not, blue first), and two
/// (five bits of red, six of green, five of blue; or five of each).
const FMT_A8R8G8B8: u32 = 21;
const FMT_X8R8G8B8: u32 = 22;
const FMT_R5G6B5: u32 = 23;
const FMT_X1R5G5B5: u32 = 24;
const FMT_A1R5G5B5: u32 = 25;

/// One row of a frame in `format`, as four bytes a pixel, blue first, opaque.
fn row_to_bgra(format: u32, row: &[u8], out: &mut Vec<u8>) {
    let five = |v: u16| u8::try_from((u32::from(v) * 255 + 15) / 31).unwrap_or(255);
    let six = |v: u16| u8::try_from((u32::from(v) * 255 + 31) / 63).unwrap_or(255);
    match format {
        FMT_A8R8G8B8 | FMT_X8R8G8B8 => {
            for p in row.as_chunks::<4>().0 {
                out.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
        }
        FMT_R5G6B5 => {
            for p in row.as_chunks::<2>().0 {
                let v = u16::from_le_bytes(*p);
                out.extend_from_slice(&[five(v & 31), six((v >> 5) & 63), five(v >> 11), 255]);
            }
        }
        _ => {
            for p in row.as_chunks::<2>().0 {
                let v = u16::from_le_bytes(*p);
                out.extend_from_slice(&[
                    five(v & 31),
                    five((v >> 5) & 31),
                    five((v >> 10) & 31),
                    255,
                ]);
            }
        }
    }
}

impl D3d9 {
    /// Call method `slot` of the device as type `F`.
    ///
    /// # Safety
    /// `F` is that method's type.
    unsafe fn at<F: Copy>(&self, slot: usize) -> F {
        // SAFETY: the device is the client's live device; `F` is the method's type.
        unsafe { std::mem::transmute_copy::<*const c_void, F>(&method(self.0, slot)) }
    }
}

/// Let go of a Direct3D 9 object.
///
/// # Safety
/// `obj` is a live Direct3D 9 object the host holds.
unsafe fn release(obj: *mut c_void) {
    // SAFETY: as this function's contract says.
    unsafe {
        let f: Fn0 = std::mem::transmute(method(obj, slot::RELEASE));
        f(obj);
    }
}

// Every call below is a method of the client's live Direct3D 9 device (or of an object it made for
// the host), called with the arguments its published interface takes.
#[allow(clippy::undocumented_unsafe_blocks)]
impl Device for D3d9 {
    fn identity(&self) -> usize {
        self.0 as usize
    }

    fn ready(&mut self) -> bool {
        unsafe { self.at::<Fn0>(slot::TEST_COOPERATIVE_LEVEL)(self.0) == 0 }
    }

    fn target_size(&mut self) -> Option<(u32, u32)> {
        let mut surface: *mut c_void = std::ptr::null_mut();
        if unsafe { self.at::<FnOut>(slot::GET_RENDER_TARGET)(self.0, 0, &mut surface) } < 0
            || surface.is_null()
        {
            return None;
        }
        let mut desc = SurfaceDesc::default();
        let got = unsafe {
            let f: FnPtr = std::mem::transmute(method(surface, slot::GET_DESC));
            let r = f(surface, (&raw mut desc).cast::<c_void>());
            release(surface);
            r
        };
        if got < 0 || desc.width == 0 || desc.height == 0 {
            return None;
        }
        TARGET.store(
            ((desc.width as usize & 0xFFFF) << 16) | (desc.height as usize & 0xFFFF),
            Ordering::Relaxed,
        );
        Some((desc.width, desc.height))
    }

    fn depth_buffer(&mut self) -> Option<(u32, u32, u32)> {
        type GetSurface = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
        let mut surface: *mut c_void = std::ptr::null_mut();
        if unsafe { self.at::<GetSurface>(slot::GET_DEPTH_STENCIL_SURFACE)(self.0, &mut surface) }
            < 0
            || surface.is_null()
        {
            return None;
        }
        let mut desc = SurfaceDesc::default();
        let got = unsafe {
            let f: FnPtr = std::mem::transmute(method(surface, slot::GET_DESC));
            let r = f(surface, (&raw mut desc).cast::<c_void>());
            release(surface);
            r
        };
        (got >= 0).then_some((desc.width, desc.height, desc.format))
    }

    fn scissor(&mut self, (left, top, right, bottom): (i32, i32, i32, i32)) {
        let rect = [left, top, right, bottom];
        unsafe {
            self.at::<FnPtr>(slot::SET_SCISSOR_RECT)(self.0, rect.as_ptr().cast::<c_void>());
        }
    }

    fn scissor_now(&mut self) -> Option<(i32, i32, i32, i32)> {
        type GetRect = unsafe extern "system" fn(*mut c_void, *mut [i32; 4]) -> i32;
        let mut r = [0i32; 4];
        let got = unsafe { self.at::<GetRect>(slot::GET_SCISSOR_RECT)(self.0, &mut r) };
        (got >= 0).then_some((r[0], r[1], r[2], r[3]))
    }

    fn transform(&mut self, kind: u32) -> Option<[f32; 16]> {
        type GetTransform = unsafe extern "system" fn(*mut c_void, u32, *mut [f32; 16]) -> i32;
        let mut m = [0.0f32; 16];
        let r = unsafe { self.at::<GetTransform>(slot::GET_TRANSFORM)(self.0, kind, &mut m) };
        (r >= 0).then_some(m)
    }

    fn render_state_now(&mut self, state: u32) -> Option<u32> {
        type GetState = unsafe extern "system" fn(*mut c_void, u32, *mut u32) -> i32;
        let mut value = 0u32;
        let r = unsafe { self.at::<GetState>(slot::GET_RENDER_STATE)(self.0, state, &mut value) };
        (r >= 0).then_some(value)
    }

    fn stage_state_now(&mut self, stage: u32, state: u32) -> Option<u32> {
        type GetState = unsafe extern "system" fn(*mut c_void, u32, u32, *mut u32) -> i32;
        let mut value = 0u32;
        let r = unsafe {
            self.at::<GetState>(slot::GET_TEXTURE_STAGE_STATE)(self.0, stage, state, &mut value)
        };
        (r >= 0).then_some(value)
    }

    fn save(&mut self) -> Option<Saved> {
        let mut block: *mut c_void = std::ptr::null_mut();
        let r =
            unsafe { self.at::<FnOut>(slot::CREATE_STATE_BLOCK)(self.0, ALL_STATE, &mut block) };
        (r >= 0 && !block.is_null()).then_some(Saved(block as usize))
    }

    fn restore(&mut self, saved: Saved) {
        let block = saved.0 as *mut c_void;
        unsafe {
            let apply: Fn0 = std::mem::transmute(method(block, slot::APPLY));
            apply(block);
            release(block);
        }
    }

    fn begin_scene(&mut self) -> bool {
        unsafe { self.at::<Fn0>(slot::BEGIN_SCENE)(self.0) >= 0 }
    }

    fn end_scene(&mut self) {
        unsafe { self.at::<Fn0>(slot::END_SCENE)(self.0) };
    }

    fn render_state(&mut self, state: u32, value: u32) {
        unsafe { self.at::<Fn2>(slot::SET_RENDER_STATE)(self.0, state, value) };
    }

    fn stage_state(&mut self, stage: u32, state: u32, value: u32) {
        unsafe { self.at::<Fn3>(slot::SET_TEXTURE_STAGE_STATE)(self.0, stage, state, value) };
    }

    fn sampler_state(&mut self, sampler: u32, state: u32, value: u32) {
        unsafe { self.at::<Fn3>(slot::SET_SAMPLER_STATE)(self.0, sampler, state, value) };
    }

    fn vertex_format(&mut self, format: u32) {
        unsafe { self.at::<Fn1>(slot::SET_FVF)(self.0, format) };
    }

    fn no_shaders(&mut self) {
        unsafe {
            self.at::<FnPtr>(slot::SET_VERTEX_SHADER)(self.0, std::ptr::null());
            self.at::<FnPtr>(slot::SET_PIXEL_SHADER)(self.0, std::ptr::null());
        }
    }

    fn viewport(&mut self, width: u32, height: u32) {
        let v = Viewport {
            x: 0,
            y: 0,
            width,
            height,
            min_z: 0.0,
            max_z: 1.0,
        };
        unsafe {
            self.at::<FnPtr>(slot::SET_VIEWPORT)(self.0, (&raw const v).cast::<c_void>());
        }
    }

    fn texture(&mut self, stage: u32, texture: Option<Texture>) {
        let t = texture.map_or(std::ptr::null_mut(), |t| t.0 as *mut c_void);
        unsafe { self.at::<FnIdxPtr>(slot::SET_TEXTURE)(self.0, stage, t) };
    }

    fn triangles(&mut self, vertices: &[Vertex]) {
        let Ok(count) = u32::try_from(vertices.len() / 3) else {
            return;
        };
        if count == 0 {
            return;
        }
        let stride = u32::try_from(std::mem::size_of::<Vertex>()).unwrap_or(28);
        unsafe {
            self.at::<FnDraw>(slot::DRAW_PRIMITIVE_UP)(
                self.0,
                TRIANGLE_LIST,
                count,
                vertices.as_ptr().cast::<c_void>(),
                stride,
            );
        }
    }

    fn create_texture(&mut self, desc: TextureDesc, bgra: &[u8]) -> Option<Texture> {
        let mut tex: *mut c_void = std::ptr::null_mut();
        let r = unsafe {
            self.at::<FnCreateTexture>(slot::CREATE_TEXTURE)(
                self.0,
                desc.width,
                desc.height,
                1,
                0,
                desc.format,
                desc.pool,
                &mut tex,
                std::ptr::null_mut(),
            )
        };
        if r < 0 || tex.is_null() {
            return None;
        }
        let mut locked = Locked {
            pitch: 0,
            bits: std::ptr::null_mut(),
        };
        let row = desc.width as usize * 4;
        let ok = unsafe {
            let lock: FnLock = std::mem::transmute(method(tex, slot::LOCK_RECT));
            if lock(tex, 0, &mut locked, std::ptr::null(), 0) < 0 || locked.bits.is_null() {
                false
            } else {
                let pitch = usize::try_from(locked.pitch).unwrap_or(row).max(row);
                for (y, src) in bgra
                    .chunks_exact(row)
                    .take(desc.height as usize)
                    .enumerate()
                {
                    std::ptr::copy_nonoverlapping(src.as_ptr(), locked.bits.add(y * pitch), row);
                }
                let unlock: Fn1 = std::mem::transmute(method(tex, slot::UNLOCK_RECT));
                unlock(tex, 0);
                true
            }
        };
        if !ok {
            unsafe { release(tex) };
            return None;
        }
        Some(Texture(tex as usize))
    }

    fn release_texture(&mut self, texture: Texture) {
        unsafe { release(texture.0 as *mut c_void) };
    }

    fn read_target(&mut self) -> Result<(u32, u32, Vec<u8>), String> {
        let mut target: *mut c_void = std::ptr::null_mut();
        let r = unsafe { self.at::<FnOut>(slot::GET_RENDER_TARGET)(self.0, 0, &mut target) };
        if r < 0 || target.is_null() {
            return Err(format!("no frame to read ({r:#x})"));
        }
        let mut desc = SurfaceDesc::default();
        let got = unsafe {
            let f: FnPtr = std::mem::transmute(method(target, slot::GET_DESC));
            f(target, (&raw mut desc).cast::<c_void>())
        };
        let read = if got < 0 {
            Err(format!("the frame would not describe itself ({got:#x})"))
        } else if ![
            FMT_A8R8G8B8,
            FMT_X8R8G8B8,
            FMT_R5G6B5,
            FMT_X1R5G5B5,
            FMT_A1R5G5B5,
        ]
        .contains(&desc.format)
        {
            Err(format!(
                "the frame is in format {}, not read back",
                desc.format
            ))
        } else {
            self.read_surface(target, &desc)
        };
        unsafe { release(target) };
        read.map(|bgra| (desc.width, desc.height, bgra))
    }
}

// As the device's methods above: each call is a method of the client's live device, or of a
// surface it made for the host, with the arguments its published interface takes.
#[allow(clippy::undocumented_unsafe_blocks)]
impl D3d9 {
    /// The pixels of `target` (described by `desc`), copied to memory the processor reads first,
    /// through a plain render target of the same size when `target` is multisampled.
    fn read_surface(&mut self, target: *mut c_void, desc: &SurfaceDesc) -> Result<Vec<u8>, String> {
        let (w, h) = (desc.width, desc.height);
        // A multisampled frame is resolved into a plain one first: only a plain one reads back.
        let mut resolved: *mut c_void = std::ptr::null_mut();
        let source = if desc.multisample == 0 {
            target
        } else {
            let r = unsafe {
                self.at::<FnCreateRenderTarget>(slot::CREATE_RENDER_TARGET)(
                    self.0,
                    w,
                    h,
                    desc.format,
                    0,
                    0,
                    0,
                    &mut resolved,
                    std::ptr::null_mut(),
                )
            };
            if r < 0 || resolved.is_null() {
                return Err(format!("no plain frame to resolve into ({r:#x})"));
            }
            let r = unsafe {
                self.at::<FnStretch>(slot::STRETCH_RECT)(
                    self.0,
                    target,
                    std::ptr::null(),
                    resolved,
                    std::ptr::null(),
                    0,
                )
            };
            if r < 0 {
                unsafe { release(resolved) };
                return Err(format!("the frame would not resolve ({r:#x})"));
            }
            resolved
        };
        let mut copy: *mut c_void = std::ptr::null_mut();
        let r = unsafe {
            self.at::<FnCreatePlain>(slot::CREATE_OFFSCREEN_PLAIN_SURFACE)(
                self.0,
                w,
                h,
                desc.format,
                SYSTEM_MEMORY,
                &mut copy,
                std::ptr::null_mut(),
            )
        };
        let out = if r < 0 || copy.is_null() {
            Err(format!("no memory to read the frame into ({r:#x})"))
        } else {
            let r = unsafe { self.at::<FnTwo>(slot::GET_RENDER_TARGET_DATA)(self.0, source, copy) };
            let out = if r < 0 {
                Err(format!("the frame would not read back ({r:#x})"))
            } else {
                Self::copy_out(copy, desc)
            };
            unsafe { release(copy) };
            out
        };
        if !resolved.is_null() {
            unsafe { release(resolved) };
        }
        out
    }

    /// The pixels of `copy`, a surface in memory the processor reads, as four bytes a pixel.
    fn copy_out(copy: *mut c_void, desc: &SurfaceDesc) -> Result<Vec<u8>, String> {
        let bytes = if matches!(desc.format, FMT_A8R8G8B8 | FMT_X8R8G8B8) {
            4
        } else {
            2
        };
        let row = desc.width as usize * bytes;
        let mut locked = Locked {
            pitch: 0,
            bits: std::ptr::null_mut(),
        };
        let r = unsafe {
            let lock: FnSurfaceLock = std::mem::transmute(method(copy, slot::SURFACE_LOCK_RECT));
            lock(copy, &mut locked, std::ptr::null(), READ_ONLY)
        };
        if r < 0 || locked.bits.is_null() {
            return Err(format!("the frame would not open to read ({r:#x})"));
        }
        let pitch = usize::try_from(locked.pitch).unwrap_or(row).max(row);
        let mut out = Vec::with_capacity(desc.width as usize * desc.height as usize * 4);
        for y in 0..desc.height as usize {
            let line = unsafe { std::slice::from_raw_parts(locked.bits.add(y * pitch), row) };
            row_to_bgra(desc.format, line, &mut out);
        }
        unsafe {
            let unlock: Fn0 = std::mem::transmute(method(copy, slot::SURFACE_UNLOCK_RECT));
            unlock(copy);
        }
        Ok(out)
    }
}
