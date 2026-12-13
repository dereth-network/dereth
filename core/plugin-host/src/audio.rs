//! A plugin's sounds (`audio.play`): one of the game's own by its id, or a WAV file of its package
//! by its path, decoded here and handed to the client at the end of the frame, which plays it under
//! the player's own sound settings.

use std::sync::Arc;

use dereth_audio::wave::{self, Sample};
use dereth_plugin_api::{HostCapability, Permission, Value};
use dereth_primitives::DataId;

use dereth_plugin_api::engine::CallError;

use crate::calls::Call;

/// The most sounds one plugin may start in a second.
pub const SOUNDS_PER_SECOND: usize = 8;

/// The longest sound a plugin may play, in seconds: a plugin cannot stop one it started.
pub const MAX_SECONDS: f64 = 10.0;

/// The game's sounds: the ids of its `0x0A` wave records.
const GAME_SOUNDS: std::ops::RangeInclusive<u32> = 0x0A00_0000..=0x0AFF_FFFF;

impl Call<'_, '_> {
    /// `audio.play(sound, volume)`.
    pub(crate) fn audio_play(&mut self, op: &str, args: &[Value]) -> Result<Value, CallError> {
        if !self
            .config
            .capabilities
            .contains(&HostCapability::AudioPlay)
        {
            return Err(CallError::Failed(format!(
                "this host has no {} ({op})",
                HostCapability::AudioPlay
            )));
        }
        if !self.slot.has(Permission::AudioPlay) {
            return Err(CallError::Failed(
                "audio.play needs the audio.play permission named in the plugin's manifest".into(),
            ));
        }
        let volume = match args.get(1) {
            None | Some(Value::Nil) => 1.0,
            Some(v) => v
                .as_f64()
                .filter(|v| (0.0..=1.0).contains(v))
                .ok_or_else(|| CallError::BadArgs("a volume is a number from 0 to 1".into()))?,
        };
        let (source, sample) = match args.first() {
            Some(Value::Str(path)) => (
                dereth_client_runtime::frame_hook::SoundSource::File(path.clone()),
                self.package_sound(path)?,
            ),
            Some(v) if v.as_i64().is_some() => {
                let id = v
                    .as_i64()
                    .and_then(|i| u32::try_from(i).ok())
                    .filter(|i| GAME_SOUNDS.contains(i))
                    .ok_or_else(|| {
                        CallError::Failed(format!("there is no game sound {}", hex(v)))
                    })?;
                (
                    dereth_client_runtime::frame_hook::SoundSource::Game(DataId(id)),
                    self.game_sound(id)?,
                )
            }
            _ => {
                return Err(CallError::BadArgs(
                    "a sound is a game sound's id or the path of a file of the package".into(),
                ))
            }
        };
        if sample.seconds() > MAX_SECONDS {
            return Err(CallError::Failed(format!(
                "a sound plays for at most {MAX_SECONDS} seconds; this one is {:.1}",
                sample.seconds()
            )));
        }
        let now = self.now();
        let starts = &mut self.slot.sound_starts;
        while starts.front().is_some_and(|t| now - t >= 1.0) {
            starts.pop_front();
        }
        if starts.len() >= SOUNDS_PER_SECOND {
            return Err(CallError::Failed(format!(
                "a plugin may start at most {SOUNDS_PER_SECOND} sounds a second"
            )));
        }
        starts.push_back(now);
        #[allow(clippy::cast_possible_truncation)] // LINT-OK: a volume from 0 to 1
        let volume = volume as f32;
        self.shared
            .sounds_out
            .push(dereth_client_runtime::frame_hook::HookSound {
                source,
                sample,
                volume,
            });
        Ok(Value::Nil)
    }

    /// File `path` of the plugin's package as a sound, decoded once.
    fn package_sound(&mut self, path: &str) -> Result<Arc<Sample>, CallError> {
        if let Some(s) = self.slot.sounds.get(path) {
            return Ok(Arc::clone(s));
        }
        let bytes = self
            .slot
            .package
            .files
            .get(path)
            .ok_or_else(|| CallError::Failed(format!("the package has no file {path:?}")))?;
        let sample = Arc::new(wave::decode_wav_file(bytes).map_err(|_| {
            CallError::Failed(format!(
                "{path} is not a WAV file of 8- or 16-bit PCM, mono or stereo"
            ))
        })?);
        self.slot
            .sounds
            .insert(path.to_owned(), Arc::clone(&sample));
        Ok(sample)
    }

    /// The game's sound `id`, read from its data and decoded once.
    fn game_sound(&mut self, id: u32) -> Result<Arc<Sample>, CallError> {
        use dereth_assets::Decode as _;
        if let Some(s) = self.shared.game_sounds.get(&id) {
            return Ok(Arc::clone(s));
        }
        let missing = || CallError::Failed(format!("there is no game sound {id:#010X}"));
        let record = self.data.read_portal(id).ok_or_else(missing)?;
        let w = dereth_assets::audio::Wave::decode_payload(DataId(id), &record)
            .map_err(|_| missing())?;
        let sample = Arc::new(wave::decode(&w, &record).map_err(|_| missing())?);
        self.shared.game_sounds.insert(id, Arc::clone(&sample));
        Ok(sample)
    }
}

/// A number as a game id is written, `0x0A000123`, or as it came.
fn hex(v: &Value) -> String {
    v.as_i64()
        .and_then(|i| u32::try_from(i).ok())
        .map_or_else(|| v.to_json(), |i| format!("{i:#010X}"))
}
