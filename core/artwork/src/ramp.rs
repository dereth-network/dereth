//! The stretch of a palette a dye colors, and which of its blocks the dye can do without.
//!
//! A dye goes from dark to light over its stretch. Where the colors no dye changes need some of its
//! blocks, the dye keeps the rest, and the shades of a missing one are drawn as a mixture of those
//! beside it. That looks the rougher the further those are apart, and the more of the picture is as
//! light as that. So the blocks that go are spread over the stretch, and lie where the picture has
//! the fewest pixels.

/// A dye keeps at least this many shades.
const KEPT: usize = 8;

/// The steps from dark to light that a picture's pixels are counted in.
const STEPS: u8 = 255;

#[derive(Clone)]
pub(crate) struct Ramp {
    /// The stretch's first block, and how many entries a block has.
    from: usize,
    each: usize,
    /// Which of its blocks the dye keeps.
    kept: Vec<bool>,
    /// How many of the pixels it colors are how light.
    pixels: Vec<f64>,
}

impl Ramp {
    /// A dye that has all the blocks from `from` to the one before `to`, of `each` entries.
    pub(crate) fn new((from, to): (usize, usize), each: usize) -> Self {
        Self {
            from,
            each,
            kept: vec![true; to - from],
            pixels: vec![0.0; usize::from(STEPS) + 1],
        }
    }

    /// The palette's entry the stretch starts at.
    pub(crate) fn first(&self) -> usize {
        self.from * self.each
    }

    /// The stretch's last entry, counted from its first.
    pub(crate) fn last(&self) -> u16 {
        u16::try_from((self.kept.len() * self.each).saturating_sub(1)).unwrap_or(u16::MAX)
    }

    /// The blocks the dye keeps.
    pub(crate) fn blocks(&self) -> impl Iterator<Item = usize> + '_ {
        let kept = (self.from..).zip(&self.kept);
        kept.filter(|(_, kept)| **kept).map(|(k, _)| k)
    }

    /// The entries of those, counted from the stretch's first.
    pub(crate) fn shades(&self) -> Vec<u16> {
        (0..=self.last())
            .filter(|s| self.kept[usize::from(*s) / self.each])
            .collect()
    }

    /// It colors a pixel that is `light`, from 0 to 1.
    pub(crate) fn colors(&mut self, light: f32) {
        let step = dereth_primitives::num::to_i32((light * f32::from(STEPS)).round());
        if let Some(n) = usize::try_from(step)
            .ok()
            .and_then(|s| self.pixels.get_mut(s))
        {
            *n += 1.0;
        }
    }

    /// How rough the pixels are drawn with the shades it has.
    fn rough(&self) -> f64 {
        let last = f64::from(self.last());
        let shades: Vec<f64> = self.shades().into_iter().map(f64::from).collect();
        let each = (0..=STEPS).zip(&self.pixels).filter(|(_, n)| **n > 0.0);
        let rough = each.map(|(step, n)| {
            let at = f64::from(step) / f64::from(STEPS) * last;
            let above = shades.partition_point(|s| *s <= at);
            let below = above.checked_sub(1).map(|i| at - shades[i]);
            let above = shades.get(above).map(|s| s - at);
            let (a, b) = (below.or(above), above.or(below));
            n * a.unwrap_or(last) * b.unwrap_or(last)
        });
        rough.sum::<f64>() / (last * last)
    }

    /// How rough it would be without the block `k`; `None` when it doesn't have that, or has to
    /// keep it.
    pub(crate) fn without(&self, k: usize) -> Option<f64> {
        let i = k.checked_sub(self.from)?;
        let kept = self.kept.iter().filter(|k| **k).count();
        if !*self.kept.get(i)? || (kept - 1) * self.each < KEPT {
            return None;
        }
        let mut less = Self {
            kept: self.kept.clone(),
            pixels: self.pixels.clone(),
            ..*self
        };
        less.kept[i] = false;
        Some(less.rough() - self.rough())
    }

    /// The dye goes without the block `k`.
    pub(crate) fn leave(&mut self, k: usize) {
        if let Some(kept) = k.checked_sub(self.from).and_then(|i| self.kept.get_mut(i)) {
            *kept = false;
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the shades a dye keeps)
    use super::*;

    /// The blocks a dye of eight has left once `n` of them went, its pixels as light as `light` says.
    fn left(n: usize, each: usize, light: impl Iterator<Item = f32>) -> Vec<usize> {
        let mut ramp = Ramp::new((160, 168), each);
        light.for_each(|l| ramp.colors(l));
        for _ in 0..n {
            let all = (160..168).filter_map(|k| Some((k, ramp.without(k)?)));
            let Some((k, _)) = all.min_by(|a, b| a.1.total_cmp(&b.1)) else {
                break;
            };
            ramp.leave(k);
        }
        ramp.blocks().collect()
    }

    #[test]
    fn a_dye_goes_without_blocks_that_are_not_side_by_side() {
        let even = || (0..=100u8).map(|i| f32::from(i) / 100.0);
        let left = left(3, 8, even());
        assert_eq!(left.len(), 5);
        let gone: Vec<usize> = (160..168).filter(|k| !left.contains(k)).collect();
        assert!(gone.windows(2).all(|g| g[1] - g[0] > 1), "{gone:?}");
        assert!(left.contains(&160) && left.contains(&167), "{left:?}");
    }

    #[test]
    fn a_dye_keeps_the_shades_most_of_the_picture_has() {
        // Nearly all of it between the third block and the sixth, and a little of everything.
        let middle = (0..2000u16).map(|i| 0.26 + f32::from(i % 100) / 210.0);
        let all = (0..=100u8).map(|i| f32::from(i) / 100.0);
        assert_eq!(left(4, 8, middle.chain(all)), [162, 163, 164, 165]);
    }

    #[test]
    fn a_dye_of_few_shades_keeps_them_all() {
        let even = (0..=100u8).map(|i| f32::from(i) / 100.0);
        assert_eq!(left(4, 1, even), (160..168).collect::<Vec<_>>());
    }
}
