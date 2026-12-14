//! The plugins' sounds on the 32-bit Windows side: buffers of the host's made on the client's own
//! sound device (through the system's sound interface the device keeps), each played through the
//! client's own start of a voice, with the client's own loudness ([`crate::sound::SoundOut`]).
//!
//! A buffer is the host's: the client copies it into a voice of its own for each play, as it does
//! its own sounds, and keeps nothing of the host's after the call. The host keeps, for each
//! buffer, the two small records the client's start reads (the sound and its buffer, as the
//! client keeps one for each of its own waves), never let go while a voice holds the buffer.
//! Everything here runs on the client's main thread.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;

use super::Retail;
use crate::sound::{Settings, SoundOut};
use crate::table::Table;

/// Where the client's sound is, and the shapes of what its start of a voice reads, from the table.
#[derive(Debug, Clone, Copy)]
pub(super) struct SoundPlaces {
    device: usize,
    direct_sound: usize,
    interface_on: usize,
    only_when_active: usize,
    active: usize,
    voices: usize,
    stride: usize,
    count: usize,
    loudness: usize,
    start: usize,
    /// A sound's places: how much it is wanted and its buffer.
    priority: usize,
    template: usize,
    /// A buffer's places: its device, its system buffer, its tag, its size, whether it is placed
    /// in the world, and its wave.
    on_device: usize,
    buffer: usize,
    tag: usize,
    size: usize,
    placed: usize,
    wave: usize,
    no_data: usize,
}

/// The client's sound places from `table`, each found (`at`); none when any is missing.
pub(super) fn sound_places(
    table: &Table,
    at: &dyn Fn(&str) -> Option<usize>,
) -> Option<SoundPlaces> {
    let field = |entry: &str, name: &str| {
        table
            .entry(entry)
            .and_then(|e| e.field(name))
            .map(|v| v as usize)
    };
    let start = "sound-voice-start";
    Some(SoundPlaces {
        device: at("sound-device")?,
        direct_sound: field("sound-device", "direct_sound")?,
        interface_on: at("interface-sounds-on")?,
        only_when_active: at("sound-only-when-active")?,
        active: at("client-active")?,
        voices: at("sound-voices")?,
        stride: field("sound-voices", "stride")?,
        count: table.entry("sound-voices")?.value("count")? as usize,
        loudness: at("sound-attenuation")?,
        start: at(start)?,
        priority: field(start, "priority")?,
        template: field(start, "template")?,
        on_device: field(start, "device")?,
        buffer: field(start, "buffer")?,
        tag: field(start, "tag")?,
        size: field(start, "size")?,
        placed: field(start, "placed")?,
        wave: field(start, "wave")?,
        no_data: at("no-data-id")?,
    })
}

/// One of the host's buffers: the system buffer, and the two records the client's start reads.
struct Template {
    buffer: usize,
    _sound: Box<[u32; 16]>,
    reference: Box<[u32; 16]>,
}

/// The host's buffers, by their handle, and the next handle.
static TEMPLATES: Mutex<(u64, BTreeMap<u64, Template>)> = Mutex::new((0, BTreeMap::new()));

type Loudness = unsafe extern "C" fn(f32, f32, *mut i32, u32) -> u32;
type Start = unsafe extern "C" fn(*const u32, i32, i32);
type CreateBuffer =
    unsafe extern "system" fn(*mut c_void, *const BufferDesc, *mut *mut c_void, *mut c_void) -> i32;
type LockBuffer = unsafe extern "system" fn(
    *mut c_void,
    u32,
    u32,
    *mut *mut c_void,
    *mut u32,
    *mut *mut c_void,
    *mut u32,
    u32,
) -> i32;
type UnlockBuffer =
    unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *mut c_void, u32) -> i32;
type Status = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
type ReleaseObject = unsafe extern "system" fn(*mut c_void) -> u32;

/// The place of each method the sound calls in the system's published sound interfaces.
mod slot {
    pub const RELEASE: usize = 2;
    /// The sound interface's.
    pub const CREATE_SOUND_BUFFER: usize = 3;
    /// A buffer's.
    pub const GET_STATUS: usize = 9;
    pub const LOCK: usize = 11;
    pub const UNLOCK: usize = 19;
}

/// A buffer's description, as the system's sound interface takes it.
#[repr(C)]
struct BufferDesc {
    size: u32,
    flags: u32,
    bytes: u32,
    reserved: u32,
    format: *const WaveFormat,
    algorithm: [u32; 4],
}

/// A sound's format: 16-bit stereo at the mixer's rate.
#[repr(C)]
struct WaveFormat {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes_per_second: u32,
    align: u16,
    bits: u16,
    extra: u16,
}

/// A buffer's capabilities as the client makes its own: copied once whole into the system's
/// memory, its volume, balance and pitch to set, and its play position read exactly.
const BUFFER_FLAGS: u32 = 0x0001_00E2;
/// A buffer is playing.
const PLAYING: u32 = 1;

/// Method `slot` of the interface `obj` points to.
///
/// # Safety
/// `obj` is a live object of a published interface with a method at `slot`.
unsafe fn method(obj: *mut c_void, slot: usize) -> usize {
    // SAFETY: as the contract says: the object starts with its methods' table.
    unsafe { *(*(obj as *const *const usize)).add(slot) }
}

impl SoundPlaces {
    /// The client's sound device, and the system's sound interface it keeps; none without sound.
    fn device(&self) -> Option<(usize, *mut c_void)> {
        // SAFETY: the table's `sound-device` read, checked through its anchor: null where the
        // client has no sound; then its field holding the system's sound interface, null where
        // that was not made.
        unsafe {
            let d = *(self.device as *const usize);
            if d == 0 {
                return None;
            }
            let ds = *((d + self.direct_sound) as *const usize);
            (ds != 0).then_some((d, ds as *mut c_void))
        }
    }

    fn byte(at: usize) -> bool {
        // SAFETY: one of the table's byte reads, checked through its anchor, on the client's own
        // thread.
        unsafe { *(at as *const u8) != 0 }
    }
}

impl SoundOut for Retail {
    fn ready(&mut self) -> bool {
        self.0.sound.is_some_and(|s| s.device().is_some())
    }

    fn settings(&mut self) -> Option<Settings> {
        let s = self.0.sound?;
        Some(Settings {
            interface_on: SoundPlaces::byte(s.interface_on),
            only_when_active: SoundPlaces::byte(s.only_when_active),
            active: SoundPlaces::byte(s.active),
        })
    }

    fn voices(&mut self) -> Vec<(u32, bool)> {
        let Some(s) = self.0.sound else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for i in 0..s.count {
            // SAFETY: the table's `sound-voices` read, checked through its anchor: `count` places
            // `stride` apart, each a buffer of the client's or null; a buffer keeps its tag and its
            // system buffer at the table's places, and the system buffer answers its status.
            unsafe {
                let voice = *((s.voices + i * s.stride) as *const usize);
                if voice == 0 {
                    continue;
                }
                let tag = *((voice + s.tag) as *const u32);
                let buffer = *((voice + s.buffer) as *const usize) as *mut c_void;
                let mut status = 0u32;
                if !buffer.is_null() {
                    let f: Status = std::mem::transmute(method(buffer, slot::GET_STATUS));
                    if f(buffer, &raw mut status) != 0 {
                        status = 0;
                    }
                }
                out.push((tag, status & PLAYING != 0));
            }
        }
        out
    }

    fn make(&mut self, tag: u32, pcm: &[i16]) -> Option<u64> {
        let s = self.0.sound?;
        let (device, ds) = s.device()?;
        let bytes = u32::try_from(pcm.len() * 2).ok()?;
        if bytes == 0 {
            return None;
        }
        let rate = dereth_client_sdk::audio::wave::MIX_RATE;
        let format = WaveFormat {
            tag: 1,
            channels: 2,
            rate,
            bytes_per_second: rate * 4,
            align: 4,
            bits: 16,
            extra: 0,
        };
        let desc = BufferDesc {
            size: u32::try_from(std::mem::size_of::<BufferDesc>()).ok()?,
            flags: BUFFER_FLAGS,
            bytes,
            reserved: 0,
            format: &raw const format,
            algorithm: [0; 4],
        };
        let mut buffer: *mut c_void = std::ptr::null_mut();
        // SAFETY: the system's sound interface the client's device keeps, its buffer made from a
        // description and format of the host's own, alive for the call; the buffer's memory
        // locked, filled with `bytes` bytes at most and unlocked, as the client fills its own.
        unsafe {
            let create: CreateBuffer = std::mem::transmute(method(ds, slot::CREATE_SOUND_BUFFER));
            if create(ds, &raw const desc, &raw mut buffer, std::ptr::null_mut()) != 0
                || buffer.is_null()
            {
                return None;
            }
            let lock: LockBuffer = std::mem::transmute(method(buffer, slot::LOCK));
            let unlock: UnlockBuffer = std::mem::transmute(method(buffer, slot::UNLOCK));
            let (mut p1, mut n1, mut p2, mut n2) =
                (std::ptr::null_mut(), 0u32, std::ptr::null_mut(), 0u32);
            if lock(
                buffer,
                0,
                bytes,
                &raw mut p1,
                &raw mut n1,
                &raw mut p2,
                &raw mut n2,
                0,
            ) != 0
            {
                let release: ReleaseObject = std::mem::transmute(method(buffer, slot::RELEASE));
                release(buffer);
                return None;
            }
            let src = pcm.as_ptr().cast::<u8>();
            let first = (n1 as usize).min(bytes as usize);
            if !p1.is_null() {
                std::ptr::copy_nonoverlapping(src, p1.cast::<u8>(), first);
            }
            if !p2.is_null() {
                let second = (n2 as usize).min(bytes as usize - first);
                std::ptr::copy_nonoverlapping(src.add(first), p2.cast::<u8>(), second);
            }
            unlock(buffer, p1, n1, p2, n2);
        }
        // The two records the client's start reads, as it keeps them for its own waves: the
        // buffer (its device, its system buffer, its tag, its size, not placed in the world, and
        // the id of no wave), and the sound (wanted no more than the client's own, its buffer).
        let mut sound = Box::new([0u32; 16]);
        let word = |o: usize| o / 4;
        sound[word(s.on_device)] = super::addr(device);
        sound[word(s.buffer)] = super::addr(buffer as usize);
        sound[word(s.tag)] = tag;
        sound[word(s.size)] = bytes;
        sound[word(s.placed)] = 0;
        // SAFETY: the table's `no-data-id` read, checked through its anchor.
        sound[word(s.wave)] = unsafe { *(s.no_data as *const u32) };
        let mut reference = Box::new([0u32; 16]);
        reference[word(s.priority)] = 0f32.to_bits();
        reference[word(s.template)] = super::addr(sound.as_ptr() as usize);
        let mut t = TEMPLATES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        t.0 += 1;
        let handle = t.0;
        t.1.insert(
            handle,
            Template {
                buffer: buffer as usize,
                _sound: sound,
                reference,
            },
        );
        Some(handle)
    }

    fn loudness(&mut self, volume: f32) -> Option<i32> {
        let s = self.0.sound?;
        let mut db = 0i32;
        // SAFETY: the table's `sound-attenuation`, as the client calls it for an interface sound:
        // no distance, the volume, where the loudness goes, and not an ambient sound.
        let heard = unsafe {
            let f: Loudness = std::mem::transmute(s.loudness);
            f(0.0, volume, &raw mut db, 0)
        };
        (heard != 0).then_some(db)
    }

    fn start(&mut self, handle: u64, loudness: i32) {
        let Some(s) = self.0.sound else {
            return;
        };
        if s.device().is_none() {
            return;
        }
        let t = TEMPLATES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(template) = t.1.get(&handle) else {
            return;
        };
        let reference = template.reference.as_ptr();
        // SAFETY: the table's `sound-voice-start`, as the client calls it for an interface sound:
        // the sound (the host's record, alive while it is kept), in the middle, at `loudness`.
        unsafe {
            let f: Start = std::mem::transmute(s.start);
            f(reference, 0, loudness);
        }
    }

    fn release(&mut self, handle: u64) {
        let mut t = TEMPLATES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(template) = t.1.remove(&handle) else {
            return;
        };
        let buffer = template.buffer as *mut c_void;
        // SAFETY: the system buffer the host made, held by no voice of the client's (the caller
        // looked), let go of once.
        unsafe {
            let release: ReleaseObject = std::mem::transmute(method(buffer, slot::RELEASE));
            release(buffer);
        }
    }
}
