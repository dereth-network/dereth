//! Particle curves: the size and opacity a land converted from Asheron's Call 2 gives the particles
//! of its own emitters over their lives.
//!
//! Such a land carries a record (`dereth_assets::ac2_content::particle_curves`) naming each emitter
//! it made and, for each, its particles' scale and opacity at ages along their lives, as Asheron's
//! Call 2 keyed them (a glow that fades in and then out as it shrinks). An emitter the record
//! names takes its curve when it is made, and each of its particles takes the curve's look at its
//! age whenever it is born or updated: [`shape`], the one hook. Nothing here runs for any other emitter: a retail emitter is never named, has no curve,
//! and its particles keep the straight lines of their own record.

use crate::particles::Particle;

/// How the particles of one emitter a land names look over their lives: their size and opacity at
/// ages along the life, in place of the emitter's straight lines from birth to death.
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleCurve {
    /// In order of age; two keys at one age make a step.
    pub keys: Vec<CurveKey>,
}

/// A particle's size and opacity at one age of its life.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveKey {
    /// Seconds since its birth.
    pub age: f32,
    /// A multiple of its model's size, as the emitter's own scales are.
    pub scale: f32,
    /// 0 (unseen) to 1.
    pub opacity: f32,
}

impl ParticleCurve {
    /// The scale and opacity at `age` seconds: each in a straight line between the keys about
    /// that age, and the first or last key's before or after them all.
    #[must_use]
    pub fn at(&self, age: f64) -> (f32, f32) {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else {
            return (1.0, 1.0);
        };
        #[allow(clippy::cast_possible_truncation)]
        let t = age as f32;
        if t <= first.age {
            return (first.scale, first.opacity);
        }
        // The last key at or before the age, and the one after it.
        let i = self.keys.partition_point(|k| k.age <= t);
        if i >= self.keys.len() {
            return (last.scale, last.opacity);
        }
        let (a, b) = (self.keys[i - 1], self.keys[i]);
        let f = ((t - a.age) / (b.age - a.age)).clamp(0.0, 1.0);
        (
            a.scale + (b.scale - a.scale) * f,
            a.opacity + (b.opacity - a.opacity) * f,
        )
    }
}

/// Give particle `p` the scale and translucency (one less the opacity) its emitter's curve has at
/// its age, when the emitter has one; with none, as for every retail emitter, `p` is left as its
/// own update made it.
pub fn shape(curve: Option<&ParticleCurve>, p: &mut Particle) {
    if let Some(curve) = curve {
        let (scale, opacity) = curve.at(p.lifetime);
        p.scale = scale;
        p.translucency = (1.0 - opacity).clamp(0.0, 1.0);
    }
}
