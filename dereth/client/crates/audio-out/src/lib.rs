//! The default sound output endpoint through cpal, for any client whose mixer plays through the
//! sound engine's output seam.
//!
//! **Depends on** the sound engine's output seam (`dereth-audio`) and `cpal`. **Used by** the
//! desktop host (`dereth-desktop`), the second game's desktop client (`auberean-client`) and its
//! world builder (`athenaeum-editor`), each of which hands it to its mixer.
//!
//! **Must never** reach a client runtime or an application half: it is a device and nothing else,
//! so any executable can open sound with it (`cargo xtask seams`).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

mod keep;

/// Between two tries for a device once the stream is lost.
const PAUSE: Duration = Duration::from_secs(2);

/// What `it` guards. Only one stream is open at a time, so nothing waits here for long.
fn held<T: ?Sized>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a stream that reports this has to be opened again. It goes on by itself after an
/// underrun, after it has followed the system to another device, and without the priority it asked
/// for.
fn ends_the_stream(error: cpal::ErrorKind) -> bool {
    use cpal::ErrorKind::{DeviceChanged, RealtimeDenied, Xrun};
    !matches!(error, DeviceChanged | RealtimeDenied | Xrun)
}

/// How often the output has reported each kind of error.
#[derive(Default)]
struct Heard(Vec<(cpal::ErrorKind, u64)>);

impl Heard {
    /// `kind` is reported once more: how many times that makes.
    fn again(&mut self, kind: cpal::ErrorKind) -> u64 {
        if let Some((_, times)) = self.0.iter_mut().find(|(k, _)| *k == kind) {
            *times += 1;
            return *times;
        }
        self.0.push((kind, 1));
        1
    }
}

/// Whether the `times`th error of a kind goes to the log: the first does, then the tenth, the
/// hundredth and so on. A machine that keeps falling behind reports an underrun many times a
/// second.
fn worth_saying(times: u64) -> bool {
    times
        .checked_ilog10()
        .is_some_and(|n| times == 10_u64.pow(n))
}

/// The default output endpoint through `cpal`: the executable's
/// [`AudioOutput`](dereth_audio::output::AudioOutput) implementation. It owns the device probe and
/// the output stream, and opens another stream when the one it has is lost.
#[derive(Default)]
pub struct CpalOutput {
    endpoint: Option<(cpal::Device, cpal::SupportedStreamConfig)>,
}

impl std::fmt::Debug for CpalOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CpalOutput")
            .field("probed", &self.endpoint.is_some())
            .finish()
    }
}

impl dereth_audio::output::AudioOutput for CpalOutput {
    fn probe(&mut self) -> Result<(u32, u16), String> {
        use cpal::traits::{DeviceTrait, HostTrait};
        let host = cpal::default_host();
        let (device, cfg) = host
            .default_output_device()
            .ok_or_else(|| "no default output device".to_owned())
            .and_then(|d| {
                d.default_output_config()
                    .map(|c| (d, c))
                    .map_err(|e| e.to_string())
            })?;
        let found = (cfg.sample_rate(), cfg.channels());
        self.endpoint = Some((device, cfg));
        Ok(found)
    }

    fn start(
        &mut self,
        fill: Box<dyn FnMut(&mut [f32]) + Send>,
    ) -> Result<Box<dyn std::any::Any>, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let Some((device, cfg)) = self.endpoint.as_ref() else {
            return Err("no endpoint was probed".to_owned());
        };
        let stream_cfg: cpal::StreamConfig = cfg.config();
        let hundredth = stream_cfg.sample_rate as usize / 100 * usize::from(stream_cfg.channels);
        let fill = Arc::new(Mutex::new(fill));
        let heard = Arc::new(Mutex::new(Heard::default()));
        let mut probed = Some(device.clone());
        let unheard = Arc::clone(&fill);
        let open = move |mut lost: keep::Lost| {
            let device = probed
                .take()
                .or_else(|| cpal::default_host().default_output_device())
                .ok_or_else(|| "no default output device".to_owned())?;
            let (fill, heard) = (Arc::clone(&fill), Arc::clone(&heard));
            let stream = device
                .build_output_stream(
                    stream_cfg,
                    move |out: &mut [f32], _: &cpal::OutputCallbackInfo| held(&fill)(out),
                    move |e| {
                        let times = held(&heard).again(e.kind());
                        if worth_saying(times) {
                            tracing::warn!("audio stream error, {times} so far: {e}");
                        }
                        if ends_the_stream(e.kind()) {
                            lost.tell();
                        }
                    },
                    None,
                )
                .map_err(|e| e.to_string())?;
            stream.play().map_err(|e| e.to_string())?;
            Ok(stream)
        };
        // The mixer goes on while there is no device, so what started meanwhile is over, and not
        // heard all at once, when sound is back.
        let mut block = vec![0.0; hundredth];
        let kept = keep::keep(PAUSE, open, move |pause| {
            for _ in 0..pause.as_millis() / 10 {
                held(&unheard)(&mut block);
            }
        })?;
        Ok(Box::new(kept))
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (what the log says of the sound device).
    use super::*;
    use cpal::ErrorKind::{DeviceChanged, Xrun};

    /// A stream that never stops reporting errors fills no log, and an error of another kind is
    /// still said at once.
    #[test]
    fn each_kind_of_stream_error_is_logged_once_and_then_ever_more_rarely() {
        let mut heard = Heard::default();
        let said: Vec<u64> = (0..100_000)
            .map(|_| heard.again(Xrun))
            .filter(|times| worth_saying(*times))
            .collect();
        assert_eq!(said, [1, 10, 100, 1000, 10_000, 100_000]);
        assert!(worth_saying(heard.again(DeviceChanged)));
        assert_eq!(heard.again(DeviceChanged), 2);
    }
}
