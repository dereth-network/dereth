//! A plugin's sounds (`audio.play`) in the retail client: each played as one of the game's own
//! interface sounds are, on the client's own sound device and its own voices, under the player's
//! sound settings.
//!
//! The plugin host decodes a sound (one of the game's waves by its id, or a WAV file of the
//! plugin's package) into stereo samples at the mixer's rate and hands it over at the end of the
//! frame. Here each sound becomes a buffer of the host's on the client's device once, as the
//! client keeps one for each of its own waves, and each play goes the client's own way:
//!
//! - **the player's settings first**: with the interface's sounds off, or the client behind
//!   another window with sounds playing only while it is in use, the sound is not heard;
//! - **the volume** is the client's own working out of an interface sound's loudness, from the
//!   plugin's volume and the player's sound volume;
//! - **a voice** of the client's own: the client copies the buffer into one of its voices and plays
//!   it, as it plays its own sounds, never looping. The plugins together hold at most
//!   [`PLUGIN_VOICES`] of the client's voices at once, so the game's own sounds always have room;
//!   a sound past that is not heard, as a game sound past the client's voices is not.
//!
//! A sound plays to its end whatever the plugin does after. The buffers are kept up to
//! [`KEPT_BYTES`], the one used longest ago let go first once no voice holds it; none is let go
//! when the client ends.

use std::sync::Arc;

use dereth_client_sdk::audio::wave::Sample;
use dereth_client_sdk::runtime::frame_hook::{HookSound, SoundSource};

/// The most of the client's voices the plugins hold at once.
pub const PLUGIN_VOICES: usize = 4;
/// The most bytes of the host's buffers kept on the client's device.
pub const KEPT_BYTES: usize = 16 << 20;
/// The tags the host's buffers carry, which every voice made of one keeps: this, and its number.
const TAG_BASE: u32 = 0x4453_0000;
const TAG_MASK: u32 = 0xFFFF_0000;

/// The player's sound settings, as the client reads them for each of its sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// The interface's sounds are on.
    pub interface_on: bool,
    /// Sounds play only while the client is the window in use.
    pub only_when_active: bool,
    /// The client is the window in use.
    pub active: bool,
}

/// The client's sound, as the host reaches it: each its own call into the client.
pub trait SoundOut {
    /// Whether the client has a sound device.
    fn ready(&mut self) -> bool;
    /// The player's sound settings now; none when they can't be read.
    fn settings(&mut self) -> Option<Settings>;
    /// The tags of the sounds the client's voices hold now, each with whether it is playing.
    fn voices(&mut self) -> Vec<(u32, bool)>;
    /// A buffer on the client's device holding `pcm` (16-bit stereo at the mixer's rate), carrying
    /// `tag`; its handle, none when the device would not make it.
    fn make(&mut self, tag: u32, pcm: &[i16]) -> Option<u64>;
    /// The loudness the client plays an interface sound of `volume` at, as it works it out; none
    /// when too quiet to hear.
    fn loudness(&mut self, volume: f32) -> Option<i32>;
    /// One of the client's voices made of buffer `handle`, played at `loudness`.
    fn start(&mut self, handle: u64, loudness: i32);
    /// Buffer `handle` let go of.
    fn release(&mut self, handle: u64);
}

/// One of the host's buffers on the client's device: the sound it holds, its tag and handle, its
/// size, and when it was last played.
#[derive(Debug)]
struct Kept {
    sample: Arc<Sample>,
    tag: u32,
    handle: u64,
    bytes: usize,
    used: f64,
}

/// The host's buffers on the client's device, and what it has to say of them.
#[derive(Debug, Default)]
pub struct Voices {
    kept: Vec<Kept>,
    next_tag: u32,
    /// How many of the client's voices played the plugins' sounds at the last look.
    playing: usize,
    /// Why the last sound was not heard, said once until it changes.
    not_heard: Option<&'static str>,
    told: Vec<String>,
}

/// `sample`'s stereo frames as 16-bit samples.
#[must_use]
pub fn pcm(sample: &Sample) -> Vec<i16> {
    sample
        .frames
        .iter()
        .map(|&f| {
            let v =
                dereth_client_sdk::num::to_i32((f.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round());
            i16::try_from(v).unwrap_or(0)
        })
        .collect()
}

impl Voices {
    /// Lines for the host's log, since the last call.
    pub fn take_told(&mut self) -> Vec<String> {
        std::mem::take(&mut self.told)
    }

    /// How many buffers are kept, and their bytes: a test's look.
    #[must_use]
    pub fn kept(&self) -> (usize, usize) {
        (self.kept.len(), self.kept.iter().map(|k| k.bytes).sum())
    }

    /// A look at the client's voices, while any buffer of the host's is kept: how many play the
    /// plugins' sounds, told as it changes.
    pub fn watch(&mut self, out: &mut dyn SoundOut) {
        if self.kept.is_empty() {
            return;
        }
        let playing = out
            .voices()
            .iter()
            .filter(|&&(t, p)| p && Self::ours(t))
            .count();
        if playing != self.playing {
            self.playing = playing;
            self.told.push(format!(
                "sound: the client's voices playing the plugins' sounds: {playing}"
            ));
        }
    }

    fn not_heard(&mut self, why: &'static str) {
        if self.not_heard != Some(why) {
            self.not_heard = Some(why);
            self.told
                .push(format!("sound: a plugin's sound is not heard: {why}"));
        }
    }

    /// The frame's sounds at `now`, each played as the client plays an interface sound.
    pub fn play(&mut self, out: &mut dyn SoundOut, sounds: Vec<HookSound>, now: f64) {
        for s in sounds {
            self.play_one(out, &s, now);
        }
    }

    fn ours(tag: u32) -> bool {
        tag & TAG_MASK == TAG_BASE
    }

    fn play_one(&mut self, out: &mut dyn SoundOut, sound: &HookSound, now: f64) {
        if !out.ready() {
            self.not_heard("the client has no sound device");
            return;
        }
        let Some(s) = out.settings() else {
            self.not_heard("the player's sound settings can't be read");
            return;
        };
        if !s.interface_on {
            self.not_heard("the interface's sounds are off");
            return;
        }
        if s.only_when_active && !s.active {
            self.not_heard("sounds play only while the client is in use, and it is behind");
            return;
        }
        let voices = out.voices();
        let playing = voices.iter().filter(|&&(t, p)| p && Self::ours(t)).count();
        if playing >= PLUGIN_VOICES {
            self.not_heard("the plugins' voices are all playing");
            return;
        }
        let Some(loudness) = out.loudness(sound.volume) else {
            self.not_heard("too quiet to hear at the player's sound volume");
            return;
        };
        let Some(handle) = self.buffer(out, &sound.sample, &voices, now) else {
            self.not_heard("the client's sound device would not make its buffer");
            return;
        };
        out.start(handle, loudness);
        self.not_heard = None;
        let what = match &sound.source {
            SoundSource::Game(id) => format!("the game's sound {:#010X}", id.0),
            SoundSource::File(path) => format!("the file {path}"),
        };
        self.told.push(format!(
            "sound: a plugin's {what} played at {loudness} (volume {:.2}), on one of the client's voices",
            sound.volume
        ));
    }

    /// The buffer holding `sample`, made the first time it is played; the buffers used longest
    /// ago let go, once no voice holds them, to keep the rest within [`KEPT_BYTES`].
    fn buffer(
        &mut self,
        out: &mut dyn SoundOut,
        sample: &Arc<Sample>,
        voices: &[(u32, bool)],
        now: f64,
    ) -> Option<u64> {
        if let Some(k) = self
            .kept
            .iter_mut()
            .find(|k| Arc::ptr_eq(&k.sample, sample))
        {
            k.used = now;
            return Some(k.handle);
        }
        let pcm = pcm(sample);
        let bytes = pcm.len() * 2;
        self.make_room(out, bytes, voices);
        self.next_tag = (self.next_tag + 1) & !TAG_MASK;
        let tag = TAG_BASE | self.next_tag;
        let handle = out.make(tag, &pcm)?;
        self.kept.push(Kept {
            sample: Arc::clone(sample),
            tag,
            handle,
            bytes,
            used: now,
        });
        Some(handle)
    }

    fn make_room(&mut self, out: &mut dyn SoundOut, bytes: usize, voices: &[(u32, bool)]) {
        let held = |tag: u32| voices.iter().any(|&(t, _)| t == tag);
        let mut total: usize = self.kept.iter().map(|k| k.bytes).sum();
        while total + bytes > KEPT_BYTES {
            let oldest = self
                .kept
                .iter()
                .enumerate()
                .filter(|(_, k)| !held(k.tag))
                .min_by(|a, b| a.1.used.total_cmp(&b.1.used))
                .map(|(i, _)| i);
            let Some(i) = oldest else {
                break;
            };
            let k = self.kept.remove(i);
            out.release(k.handle);
            total -= k.bytes;
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the host's own conversion of a sound for the client's device).
    use super::*;

    #[test]
    fn a_sounds_frames_become_16_bit_samples_clamped_to_their_range() {
        let s = Sample {
            frames: vec![0.0, 1.0, -1.0, 2.0, -2.0, 0.5].into(),
            source_rate: 11025,
            source_channels: 2,
            source_bits: 16,
            format_tag: 1,
        };
        assert_eq!(pcm(&s), [0, 32767, -32767, 32767, -32767, 16384]);
    }
}
