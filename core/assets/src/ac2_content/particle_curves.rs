//! [`ParticleCurves`]: how the particles of a land converted from Asheron's Call 2 grow and fade
//! over their lives, a record its overlay carries beside the region
//! (`docs/formats/17-scene-and-particles.md`, "A world's particle curves").
//!
//! The game's emitter grows and fades each particle in a straight line from its birth to its
//! death. Asheron's Call 2 keyed its particles' size and opacity along their lives (a glow that
//! fades in and then out as it shrinks), so the converted land carries this record: for each
//! emitter the converter made, the particle's size and opacity at ages along its life. It names
//! only those emitters; a retail emitter is never in it, and draws its particles as its own record
//! says.
//!
//! The record is not one of the game's: no retail file holds it. Its id ([`PARTICLE_CURVES`]) is
//! in the regions' own range with the other records of converted content, so a world's overlay
//! carries it, a server patches it into clients and a client keeps it as it does the region; a
//! client that does not read it keeps it unread, and draws the emitters as their own records say.

use dereth_dat::Cursor;
use dereth_primitives::DataId;

use crate::error::AssetError;

/// The particle curves' record id, in the regions' own range of the portal file, after the
/// surface detail's (`0x13000003`) and the room light's (`0x13000004`).
pub const PARTICLE_CURVES: DataId = super::PARTICLE_CURVES;

/// The record layout this crate reads and writes.
pub const VERSION: u32 = 1;

/// A world's particle curves, one for each emitter it names.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParticleCurves {
    pub curves: Vec<EmitterCurve>,
}

/// How the particles of one emitter grow and fade over their lives.
#[derive(Debug, Clone, PartialEq)]
pub struct EmitterCurve {
    /// The emitter record (`0x32...`) whose particles these are.
    pub emitter: DataId,
    /// The particle's size and opacity at ages along its life, in order of age. Between two keys
    /// each runs in a straight line from the one to the other; two keys at one age make a step
    /// there. Before the first key and after the last, the particle keeps that key's.
    pub keys: Vec<CurveKey>,
}

/// A particle's size and opacity at one age.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveKey {
    /// Seconds since the particle's birth.
    pub age: f32,
    /// Its size, as the emitter's scales give it: a multiple of its model's size.
    pub scale: f32,
    /// How opaque it is, 0 (unseen) to 1.
    pub opacity: f32,
}

impl ParticleCurves {
    /// The curve for emitter `emitter`, if the record names it.
    #[must_use]
    pub fn get(&self, emitter: DataId) -> Option<&EmitterCurve> {
        self.curves.iter().find(|c| c.emitter == emitter)
    }

    /// The record's bytes: its id, its layout's version, the count of curves, then each curve's
    /// emitter, the count of its keys, and each key's age, scale and opacity, the curves in the
    /// order of their emitters' ids.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let u32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
        let f32 = |out: &mut Vec<u8>, v: f32| out.extend_from_slice(&v.to_bits().to_le_bytes());
        let mut curves: Vec<&EmitterCurve> = self.curves.iter().collect();
        curves.sort_by_key(|c| c.emitter.raw());
        u32(&mut out, PARTICLE_CURVES.raw());
        u32(&mut out, VERSION);
        u32(&mut out, u32::try_from(curves.len()).unwrap_or(u32::MAX));
        for c in curves {
            u32(&mut out, c.emitter.raw());
            u32(&mut out, u32::try_from(c.keys.len()).unwrap_or(u32::MAX));
            for k in &c.keys {
                f32(&mut out, k.age);
                f32(&mut out, k.scale);
                f32(&mut out, k.opacity);
            }
        }
        out
    }

    /// The particle curves a record's bytes hold.
    ///
    /// # Errors
    /// When the record is not one: another id, another version, too short, a curve with no keys
    /// or with keys out of the order of their ages, emitters out of order or named twice, or
    /// bytes left over.
    pub fn decode(bytes: &[u8]) -> Result<Self, AssetError> {
        /// The bytes of a curve before its keys, and of one key.
        const HEAD: usize = 4 * 2;
        const KEY: usize = 4 * 3;
        let mut c = Cursor::new(bytes);
        let id = c.data_id()?;
        if id != PARTICLE_CURVES {
            return Err(AssetError::IdEchoMismatch {
                expected: PARTICLE_CURVES,
                found: id,
            });
        }
        let version = c.u32()?;
        if version != VERSION {
            return Err(AssetError::Unsupported {
                what: "particle curves version",
                value: version,
            });
        }
        let count = c.u32()?;
        if count as usize > c.remaining() / HEAD {
            return Err(AssetError::Unsupported {
                what: "particle curves count",
                value: count,
            });
        }
        let mut out = Self::default();
        for _ in 0..count {
            let emitter = c.u32()?;
            if out
                .curves
                .last()
                .is_some_and(|l| l.emitter.raw() >= emitter)
            {
                return Err(AssetError::Unsupported {
                    what: "particle curve emitter out of order",
                    value: emitter,
                });
            }
            let n = c.u32()?;
            if n == 0 || n as usize > c.remaining() / KEY {
                return Err(AssetError::Unsupported {
                    what: "particle curve key count",
                    value: n,
                });
            }
            let mut keys: Vec<CurveKey> = Vec::with_capacity(n as usize);
            for _ in 0..n {
                let key = CurveKey {
                    age: c.f32()?,
                    scale: c.f32()?,
                    opacity: c.f32()?,
                };
                if key.age.is_nan() || keys.last().is_some_and(|l| l.age > key.age) {
                    return Err(AssetError::Unsupported {
                        what: "particle curve keys out of order",
                        value: emitter,
                    });
                }
                keys.push(key);
            }
            out.curves.push(EmitterCurve {
                emitter: DataId(emitter),
                keys,
            });
        }
        c.expect_end()?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(age: f32, scale: f32, opacity: f32) -> CurveKey {
        CurveKey {
            age,
            scale,
            opacity,
        }
    }

    /// Behaviour: rendering.particles.a-worlds-particle-curves-shape-its-own-emitters
    #[test]
    fn a_worlds_particle_curves_read_back_as_written_in_the_order_of_their_emitters() {
        let c = ParticleCurves {
            curves: vec![
                EmitterCurve {
                    emitter: DataId(0x3200_BF01),
                    keys: vec![key(0.0, 1.0, 0.5)],
                },
                EmitterCurve {
                    emitter: DataId(0x3200_BF00),
                    keys: vec![key(0.0, 10.0, 0.0), key(1.0, 5.0, 0.7), key(2.0, 0.0, 0.0)],
                },
            ],
        };
        let b = c.encode();
        assert_eq!(&b[..4], &PARTICLE_CURVES.raw().to_le_bytes());
        let back = ParticleCurves::decode(&b).unwrap();
        // Written in their emitters' order, which is how they read back.
        let mut sorted = c.clone();
        sorted.curves.sort_by_key(|c| c.emitter.raw());
        assert_eq!(back, sorted);
        assert_eq!(back.get(DataId(0x3200_BF00)).map(|c| c.keys.len()), Some(3));
        assert!(back.get(DataId(0x3200_BF02)).is_none());
        // Anything shorter, longer or of another layout is no record.
        assert!(ParticleCurves::decode(&b[..b.len() - 1]).is_err());
        let mut longer = b.clone();
        longer.push(0);
        assert!(ParticleCurves::decode(&longer).is_err());
        let mut other = b.clone();
        other[4] = 2;
        assert!(ParticleCurves::decode(&other).is_err());
        let mut huge = b.clone();
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(ParticleCurves::decode(&huge).is_err());
        // The first curve (0x3200BF00) with its second key made younger than its first.
        let second = 12 + 8 + 12;
        let mut order = b;
        order[second..second + 4].copy_from_slice(&(-1.0f32).to_bits().to_le_bytes());
        assert!(ParticleCurves::decode(&order).is_err());
    }
}
