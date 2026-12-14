//! The player's keys on the 32-bit Windows side: the client's key map reached through its own
//! calls ([`crate::keys::KeyMap`]), the host's handler of every key and button, set where the
//! client's key page sets its own, and a test's key given to the client's own key path.
//!
//! The client's lists and arrays its calls fill are the client's memory, from its C runtime; the
//! host lets go of them through the same runtime, as the client's own callers do. Everything here
//! runs on the client's main thread.

use std::ffi::c_void;
use std::panic::catch_unwind;
use std::sync::atomic::{AtomicI32, Ordering};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use super::{Retail, HOOKS};
use crate::keys::{Catcher, Control, Device, KeyMap};
use crate::table::Table;

/// Where the key map's calls are, and the shapes of what they fill, from the table.
#[derive(Debug, Clone, Copy)]
pub(super) struct KeyPlaces {
    /// Where the client keeps its keyboard and mouse handler, and where the handler keeps the
    /// handler of every key and button.
    manager: usize,
    catcher_at: usize,
    every_key: u32,
    catch: usize,
    stop_catching: usize,
    keys_of: usize,
    /// A list's first key, and a key's next.
    first: usize,
    next: usize,
    key_named: usize,
    /// A text's header before it, how many hold it and its length.
    header: usize,
    holders: usize,
    length: usize,
    clashing: usize,
    /// An array's entry, its count and whether it owns its memory.
    entry: usize,
    count: usize,
    owned: usize,
    bind: usize,
    unbind: usize,
    refreshed: usize,
    device_of: usize,
    keyboard: u32,
    mouse: u32,
    typing: usize,
    /// The key page: the interface's keeper and its finder, the page's number, and the call that
    /// says whether an element is shown; none where any is missing.
    page: Option<(usize, usize, u32, usize)>,
    /// The client's C runtime's letting go of one block and of an array.
    free: usize,
    free_array: usize,
}

/// The test's key path: where the client makes a key message into its own key, and the game's
/// window, which the message names.
#[derive(Debug, Clone, Copy)]
pub(super) struct TestKeys {
    message: usize,
    window: usize,
}

/// The key map's places from `table`, each found (`at`); none when any is missing or the client's
/// C runtime's letting go was not found.
pub(super) fn key_places(table: &Table, at: &dyn Fn(&str) -> Option<usize>) -> Option<KeyPlaces> {
    let field = |entry: &str, name: &str| {
        table
            .entry(entry)
            .and_then(|e| e.field(name))
            .map(|v| v as usize)
    };
    let value = |entry: &str, name: &str| table.entry(entry).and_then(|e| e.value(name));
    let page = (|| {
        Some((
            at("ui-elements")?,
            at("find-ui-element")?,
            value("find-ui-element", "key_page")?,
            at("element-shown")?,
        ))
    })();
    Some(KeyPlaces {
        manager: at("input-manager")?,
        catcher_at: field("input-manager", "key_catcher")?,
        every_key: value("catch-keys", "every_key")?,
        catch: at("catch-keys")?,
        stop_catching: at("stop-catching-keys")?,
        keys_of: at("keys-of-action")?,
        first: field("keys-of-action", "first")?,
        next: field("keys-of-action", "next")?,
        key_named: at("key-named")?,
        header: field("key-named", "header")?,
        holders: field("key-named", "holders")?,
        length: field("key-named", "length")?,
        clashing: at("keys-clashing")?,
        entry: field("keys-clashing", "entry")?,
        count: field("keys-clashing", "count")?,
        owned: field("keys-clashing", "owned")?,
        bind: at("bind-key")?,
        unbind: at("unbind-key")?,
        refreshed: at("key-rows-refreshed")?,
        device_of: at("device-of-control")?,
        keyboard: value("device-of-control", "keyboard")?,
        mouse: value("device-of-control", "mouse")?,
        typing: at("typing-text")?,
        page,
        free: runtime("??3@YAXPAX@Z")?,
        free_array: runtime("??_V@YAXPAX@Z")?,
    })
}

/// The test's key path from `table`; none when it is missing.
pub(super) fn test_keys(at: &dyn Fn(&str) -> Option<usize>) -> Option<TestKeys> {
    Some(TestKeys {
        message: at("keyboard-message")?,
        window: at("game-window")?,
    })
}

/// A function of the C runtime library the client loads at its start, by its exported name.
fn runtime(name: &str) -> Option<usize> {
    let module_name = super::to_wide("MSVCR70.dll");
    // SAFETY: a NUL-terminated wide name; the module is not loaded by this call.
    let module = unsafe { GetModuleHandleW(module_name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    let mut c = name.as_bytes().to_vec();
    c.push(0);
    // SAFETY: a loaded module and a NUL-terminated name.
    unsafe { GetProcAddress(module, c.as_ptr()) }.map(|f| f as usize)
}

// The client's yes-or-no answers are in the lowest byte alone.
type Catch = unsafe extern "thiscall" fn(*mut c_void, *const c_void, u32) -> u32;
type KeysOf = unsafe extern "thiscall" fn(*mut c_void, u32, u32, *mut c_void) -> u32;
type KeyNamed = unsafe extern "thiscall" fn(*mut c_void, *mut *const u8, *const u32) -> *mut c_void;
type Clashing = unsafe extern "thiscall" fn(*mut c_void, *const u32, u32, *mut c_void) -> u32;
type Bind = unsafe extern "thiscall" fn(*mut c_void, u32, u32, u32, u32, u32) -> u32;
type Unbind = unsafe extern "thiscall" fn(*mut c_void, u32, u32, u32, u32) -> u32;
type Refreshed = unsafe extern "C" fn(*const u32) -> u32;
type DeviceOf = unsafe extern "thiscall" fn(*mut c_void, u32) -> u32;
type Typing = unsafe extern "thiscall" fn(*mut c_void) -> u32;
type Free = unsafe extern "C" fn(*mut c_void);
type KeyMessage = unsafe extern "thiscall" fn(*mut c_void, *const Message) -> u32;
type FindElement = unsafe extern "thiscall" fn(*mut c_void, u32) -> *mut c_void;
type ElementAsks = unsafe extern "thiscall" fn(*mut c_void) -> u32;

/// A window message, as the system hands one over.
#[repr(C)]
struct Message {
    window: usize,
    message: u32,
    wparam: usize,
    lparam: usize,
    time: u32,
    x: i32,
    y: i32,
}

impl KeyPlaces {
    /// The client's keyboard and mouse handler, none until it is made.
    fn manager(&self) -> Option<*mut c_void> {
        // SAFETY: the table's `input-manager` read, checked through its anchor: a pointer, null
        // until the client's window is made.
        let m = unsafe { *(self.manager as *const usize) };
        (m != 0).then_some(m as *mut c_void)
    }

    /// The kind of device `key` is on, as the client tells it.
    fn device(&self, key: u32) -> Device {
        let Some(m) = self.manager() else {
            return Device::Other;
        };
        // SAFETY: the table's `device-of-control`, on the handler, with a key as the client
        // passes one.
        let kind = unsafe {
            let f: DeviceOf = std::mem::transmute(self.device_of);
            f(m, key)
        };
        if kind == self.keyboard {
            Device::Keyboard
        } else if kind == self.mouse {
            Device::Mouse
        } else {
            Device::Other
        }
    }

    /// Whether the player is typing into a line or box of the client's.
    pub(super) fn typing(&self) -> bool {
        let Some(m) = self.manager() else {
            return false;
        };
        // SAFETY: the table's `typing-text`, a getter on the handler.
        unsafe {
            let f: Typing = std::mem::transmute(self.typing);
            f(m) & 0xFF != 0
        }
    }

    /// The keys a list the client filled holds, the list let go after.
    ///
    /// # Safety
    /// `list` is a list the client filled through `keys-of-action`, its blocks its runtime's.
    unsafe fn take_keys(&self, list: &mut [usize; 4]) -> Vec<Control> {
        // SAFETY: the C runtime's letting go of one block, as `key_places` found it.
        let free: Free = unsafe { std::mem::transmute(self.free) };
        let mut out = Vec::new();
        let mut node = list[self.first / 4];
        let mut guard = 0;
        while node != 0 && guard < 4096 {
            // SAFETY: a key of the list: three words, then the next at `next`.
            let (key, next) = unsafe {
                let w = node as *const u32;
                (
                    Control {
                        key: *w,
                        meta: *w.add(1),
                        activation: *w.add(2),
                    },
                    *((node + self.next) as *const usize),
                )
            };
            out.push(key);
            // SAFETY: the block is the client's runtime's, which lets it go.
            unsafe { free(node as *mut c_void) };
            node = next;
            guard += 1;
        }
        *list = [0; 4];
        out
    }
}

impl KeyMap for Retail {
    fn keys_of(&mut self, action: u32, map: u32) -> Option<Vec<Control>> {
        let k = self.0.keys?;
        let m = k.manager()?;
        // A list as the client keeps one: its methods' table (never used by the call), its first
        // and last entries, and its count.
        let mut list = [0usize; 4];
        // SAFETY: the table's `keys-of-action`, on the handler, filling a list of the host's own;
        // its blocks are let go of as the client's callers let them go.
        unsafe {
            let f: KeysOf = std::mem::transmute(k.keys_of);
            f(m, action, map, list.as_mut_ptr().cast());
            Some(k.take_keys(&mut list))
        }
    }

    fn key_name(&mut self, key: Control) -> Option<String> {
        let k = self.0.keys?;
        let m = k.manager()?;
        let words = [key.key, key.meta, key.activation];
        let mut text: *const u8 = std::ptr::null();
        // SAFETY: the table's `key-named`, on the handler, handing back its text where `text`
        // points; the text is read up to its length and let go as the client lets go of it: its
        // count of holders taken down, and at none its own release, by its methods' first.
        unsafe {
            let f: KeyNamed = std::mem::transmute(k.key_named);
            f(m, &mut text, words.as_ptr());
            if text.is_null() {
                return None;
            }
            let header = (text as usize - k.header) as *mut c_void;
            let len = *((header as usize + k.length) as *const u32) as usize;
            let bytes = std::slice::from_raw_parts(text, len.saturating_sub(1).min(256));
            let name: String = bytes.iter().map(|&b| char::from(b)).collect();
            let holders = &*((header as usize + k.holders) as *const AtomicI32);
            if holders.fetch_sub(1, Ordering::SeqCst) == 1 {
                let methods = *(header as *const *const usize);
                let release: unsafe extern "thiscall" fn(*mut c_void, u32) -> *mut c_void =
                    std::mem::transmute(*methods);
                release(header, 1);
            }
            Some(name)
        }
    }

    fn clashes(&mut self, key: Control, map: u32) -> Vec<(Control, u32)> {
        let Some(k) = self.0.keys else {
            return Vec::new();
        };
        let Some(m) = k.manager() else {
            return Vec::new();
        };
        let words = [key.key, key.meta, key.activation];
        // An array as the client keeps one: its entries, its size (whether it owns them in the
        // top bit) and its count.
        let mut array = [0usize; 3];
        let mut out = Vec::new();
        // SAFETY: the table's `keys-clashing`, on the handler, filling an array of the host's own;
        // its entries are read up to its count and let go of as the client lets them go.
        unsafe {
            let f: Clashing = std::mem::transmute(k.clashing);
            f(m, words.as_ptr(), map, array.as_mut_ptr().cast());
            let data = array[0];
            let count = array[k.count / 4];
            for i in 0..count.min(4096) {
                let w = (data + i * k.entry) as *const u32;
                out.push((
                    Control {
                        key: *w,
                        meta: *w.add(1),
                        activation: *w.add(2),
                    },
                    *w.add(3),
                ));
            }
            if array[k.owned / 4] & 0x8000_0000 != 0 && data != 0 {
                let free: Free = std::mem::transmute(k.free_array);
                free(data as *mut c_void);
            }
        }
        out
    }

    fn bind(&mut self, key: Control, action: u32, map: u32) -> bool {
        let Some((k, m)) = self.0.keys.and_then(|k| Some((k, k.manager()?))) else {
            return false;
        };
        // SAFETY: the table's `bind-key`, on the handler: the key by value, the action and the map.
        unsafe {
            let f: Bind = std::mem::transmute(k.bind);
            f(m, key.key, key.meta, key.activation, action, map) & 0xFF != 0
        }
    }

    fn unbind(&mut self, key: Control, map: u32) {
        let Some((k, m)) = self.0.keys.and_then(|k| Some((k, k.manager()?))) else {
            return;
        };
        // SAFETY: the table's `unbind-key`, on the handler: the key by value and the map.
        unsafe {
            let f: Unbind = std::mem::transmute(k.unbind);
            f(m, key.key, key.meta, key.activation, map);
        }
    }

    fn refreshed(&mut self, key: Control) {
        let Some(k) = self.0.keys else {
            return;
        };
        let words = [key.key, key.meta, key.activation];
        // SAFETY: the table's `key-rows-refreshed`, with the key that changed.
        unsafe {
            let f: Refreshed = std::mem::transmute(k.refreshed);
            f(words.as_ptr());
        }
    }

    fn catch_keys(&mut self, on: bool) -> bool {
        let Some((k, m)) = self.0.keys.and_then(|k| Some((k, k.manager()?))) else {
            return false;
        };
        let catcher = (&raw const CATCHER).cast::<c_void>();
        // SAFETY: the table's `catch-keys` and `stop-catching-keys`, on the handler, with the
        // host's handler (static: it never goes away) and the flag for every key and button.
        unsafe {
            if on {
                let f: Catch = std::mem::transmute(k.catch);
                f(m, catcher, k.every_key) & 0xFF != 0
            } else {
                let f: Catch = std::mem::transmute(k.stop_catching);
                f(m, catcher, k.every_key);
                false
            }
        }
    }

    fn catcher(&mut self) -> Catcher {
        let Some((k, m)) = self.0.keys.and_then(|k| Some((k, k.manager()?))) else {
            return Catcher::Unknown;
        };
        // SAFETY: the handler's field at `catcher_at`, read on the client's own thread.
        let held = unsafe { *((m as usize + k.catcher_at) as *const usize) };
        if held == 0 {
            Catcher::Nobody
        } else if held == (&raw const CATCHER) as usize {
            Catcher::Host
        } else {
            Catcher::Other
        }
    }

    fn key_page_shown(&mut self) -> Option<bool> {
        let (elements, find, id, shown) = self.0.keys?.page?;
        // SAFETY: the table's `ui-elements` read, checked through its anchor: null until the
        // interface exists; then its `find-ui-element` with the key page's number, and its
        // `element-shown` on what it found.
        unsafe {
            let keeper = *(elements as *const *mut c_void);
            if keeper.is_null() {
                return None;
            }
            let f: FindElement = std::mem::transmute(find);
            let page = f(keeper, id);
            if page.is_null() {
                return Some(false);
            }
            let s: ElementAsks = std::mem::transmute(shown);
            Some(s(page) & 0xFF != 0)
        }
    }

    fn typing(&mut self) -> bool {
        self.0.keys.is_some_and(|k| k.typing())
    }
}

impl Retail {
    /// A test's key, given to the client's own key path as its window's message would bring it:
    /// whether the path was found.
    pub(super) fn test_key(&self, offset: u32, down: bool) -> bool {
        let (Some(t), Some(k)) = (self.0.test_keys, self.0.keys) else {
            return false;
        };
        let Some(m) = k.manager() else {
            return false;
        };
        // SAFETY: the table's `game-window` read: the window's handle, null until it exists.
        let window = unsafe { *(t.window as *const usize) };
        let extended = if offset & 0x80 != 0 { 1 << 24 } else { 0 };
        let lparam = ((offset & 0x7F) << 16) | extended | if down { 1 } else { 0xC000_0001 };
        let message = Message {
            window,
            message: if down { 0x0100 } else { 0x0101 },
            wparam: 0,
            lparam: lparam as usize,
            // SAFETY: none; the system's clock, as a message carries it.
            time: unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetMessageTime() } as u32,
            x: 0,
            y: 0,
        };
        // SAFETY: the table's `keyboard-message`, on the handler, with a message of the host's
        // own that it reads for the duration of the call.
        unsafe {
            let f: KeyMessage = std::mem::transmute(t.message);
            f(m, &message);
        }
        true
    }
}

/// The host's handler of every key and button: its methods' table, of which the client calls only
/// the last (a key or button hit), as the handler is given keys and buttons alone.
#[repr(C)]
struct CatcherMethods {
    others: [unsafe extern "thiscall" fn(*mut c_void) -> u32; 5],
    key_hit: unsafe extern "thiscall" fn(*mut c_void, *const u32, *mut u32) -> bool,
}

/// The handler: its methods' table first, as the client's handlers are.
#[repr(C)]
struct CatcherObject(&'static CatcherMethods);

static METHODS: CatcherMethods = CatcherMethods {
    others: [nothing as unsafe extern "thiscall" fn(*mut c_void) -> u32; 5],
    key_hit,
};
static CATCHER: CatcherObject = CatcherObject(&METHODS);

/// A method the client never calls on the host's handler.
unsafe extern "thiscall" fn nothing(_this: *mut c_void) -> u32 {
    0
}

/// The client hands the host's handler a key or button (its three words), with the action it
/// would fire, which the handler leaves at none: whether it keeps it from the game's key maps.
/// A fault lets go of the keys at once and leaves the key to the game.
unsafe extern "thiscall" fn key_hit(
    _this: *mut c_void,
    key: *const u32,
    _action: *mut u32,
) -> bool {
    let Some(a) = super::ADDRESSES.get().copied() else {
        return false;
    };
    let Some(k) = a.keys else {
        return false;
    };
    let kept = catch_unwind(|| {
        // SAFETY: the client's key, three words, alive for the call.
        let key = unsafe {
            Control {
                key: *key,
                meta: *key.add(1),
                activation: *key.add(2),
            }
        };
        crate::hooks::on_key_hit(&HOOKS.0, key, k.device(key.key))
    });
    kept.unwrap_or_else(|_| {
        let mut client = Retail(a);
        client.catch_keys(false);
        false
    })
}
