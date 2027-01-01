//! Which part of a picture each piece of clothing lays on its models: the pieces of a suit often
//! share one picture, each with a place of its own in it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use dereth_assets::{GfxObj, Polygon};
use dereth_primitives::num::floor_to_i32;

/// A place this far out, in pixels, is no longer told exactly.
const FAR: f32 = 1_000_000.0;

/// A picture's pixels by the pieces that show them.
pub(crate) struct Areas {
    width: usize,
    height: usize,
    /// For each pixel, which of `sets` shows it.
    of: Vec<usize>,
    /// The pieces that show a pixel together; the first is nobody.
    sets: Vec<BTreeSet<usize>>,
    /// The set that is another with one more piece.
    with: BTreeMap<(usize, usize), usize>,
}

impl Areas {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            of: vec![0; width * height],
            sets: vec![BTreeSet::new()],
            with: BTreeMap::new(),
        }
    }

    /// The pieces that show pixel `i`.
    pub(crate) fn at(&self, i: usize) -> &BTreeSet<usize> {
        &self.sets[self.of[i]]
    }

    /// For each pixel, what `of` says of the pieces that show it.
    pub(crate) fn each<T: Copy>(&self, of: impl Fn(&BTreeSet<usize>) -> T) -> Vec<T> {
        let sets: Vec<T> = self.sets.iter().map(of).collect();
        self.of.iter().map(|s| sets[*s]).collect()
    }

    /// How many of the pixels `counted` each set of pieces shows.
    pub(crate) fn count(
        &self,
        counted: impl Fn(usize) -> bool,
    ) -> impl Iterator<Item = (&BTreeSet<usize>, usize)> {
        let mut out = vec![0; self.sets.len()];
        for (i, s) in self.of.iter().enumerate() {
            out[*s] += usize::from(counted(i));
        }
        self.sets.iter().zip(out).filter(|(_, n)| *n > 0)
    }

    /// Every set of pieces that shows some pixel.
    pub(crate) fn sets(&self) -> BTreeSet<&BTreeSet<usize>> {
        let used: BTreeSet<usize> = self.of.iter().copied().collect();
        used.into_iter().map(|s| &self.sets[s]).collect()
    }

    fn mark(&mut self, piece: usize, i: usize) {
        let was = self.of[i];
        let sets = &mut self.sets;
        self.of[i] = *self.with.entry((was, piece)).or_insert_with(|| {
            let mut more = sets[was].clone();
            more.insert(piece);
            let at = sets.iter().position(|s| *s == more);
            at.unwrap_or_else(|| {
                sets.push(more);
                sets.len() - 1
            })
        });
    }

    /// `piece` shows all of the picture.
    pub(crate) fn whole(&mut self, piece: usize) {
        for i in 0..self.of.len() {
            self.mark(piece, i);
        }
    }

    /// `piece` shows what the polygons of `model` that surface `surface` is on have of the picture.
    pub(crate) fn shown(&mut self, piece: usize, model: &GfxObj, surface: usize) {
        let vertices = &model.vertex_array.vertices;
        let by_id: BTreeMap<u16, usize> = (vertices.iter().enumerate())
            .map(|(i, v)| (v.id.cast_unsigned(), i))
            .collect();
        #[allow(clippy::cast_precision_loss)]
        let size = [self.width as f32, self.height as f32];
        let corners = |p: &Polygon, uvs: Option<&Vec<u8>>| -> Option<Vec<[f32; 2]>> {
            let uvs = uvs?;
            (p.vertex_ids.iter().zip(uvs))
                .map(|(v, uv)| {
                    let (u, v) = *vertices.get(*by_id.get(v)?)?.uvs.get(usize::from(*uv))?;
                    Some([u * size[0], v * size[1]])
                })
                .collect()
        };
        for p in &model.polygons {
            for (on, uvs) in [
                (p.pos_surface, p.pos_uv_indices.as_ref()),
                (p.neg_surface, p.neg_uv_indices.as_ref()),
            ] {
                if usize::from(on) != surface {
                    continue;
                }
                let Some(corners) = corners(p, uvs) else {
                    continue;
                };
                for i in 1..corners.len().saturating_sub(1) {
                    self.triangle(piece, [corners[0], corners[i], corners[i + 1]]);
                }
            }
        }
    }

    /// `piece` shows a triangle of the picture, which repeats in every direction: the pixels whose
    /// middles are in it, or those at its corners when it is too thin for any.
    fn triangle(&mut self, piece: usize, t: [[f32; 2]; 3]) {
        let (width, height) = (self.width, self.height);
        let bounds = |axis: usize| {
            let of = t.map(|p| p[axis]);
            let low = of.into_iter().fold(f32::MAX, f32::min);
            let high = of.into_iter().fold(f32::MIN, f32::max);
            let exact = low > -FAR && high < FAR;
            exact.then(|| (floor_to_i32(low), floor_to_i32(high)))
        };
        let (Some(x), Some(y)) = (bounds(0), bounds(1)) else {
            return self.whole(piece);
        };
        let times = |(low, high): (i32, i32), size: usize| {
            usize::try_from(high - low).unwrap_or(0) >= size * 2
        };
        if times(x, width) && times(y, height) {
            return self.whole(piece);
        }
        // Each edge as what tells its two sides apart, positive inside.
        let [a, b, c] = t;
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let edges = [(a, b), (b, c), (c, a)].map(|(p, q)| {
            let side = area.signum();
            (p, [(p[1] - q[1]) * side, (q[0] - p[0]) * side])
        });
        let wrapped = |v: i32, size: usize| {
            let size = i32::try_from(size).unwrap_or(1);
            usize::try_from(v.rem_euclid(size)).unwrap_or(0)
        };
        let place = |x: i32, y: i32| wrapped(y, height) * width + wrapped(x, width);
        #[allow(clippy::cast_precision_loss)]
        let middle = |v: i32| v as f32 + 0.5;
        let mut any = false;
        for row in y.0..=y.1 {
            for column in x.0..=x.1 {
                let at = [middle(column), middle(row)];
                let inside = edges.iter().all(|(p, across)| {
                    (at[0] - p[0]) * across[0] + (at[1] - p[1]) * across[1] >= 0.0
                });
                if inside {
                    self.mark(piece, place(column, row));
                    any = true;
                }
            }
        }
        if !any {
            for [x, y] in t {
                self.mark(piece, place(floor_to_i32(x), floor_to_i32(y)));
            }
        }
    }

    /// Give the pixels no piece shows to the pieces nearest them: from afar, a surface takes in
    /// what is around its place in the picture.
    pub(crate) fn fill(&mut self) {
        let mut next: VecDeque<usize> = (0..self.of.len()).filter(|i| self.of[*i] != 0).collect();
        while let Some(i) = next.pop_front() {
            let (x, y) = (i % self.width, i / self.width);
            let beside = [
                y * self.width + (x + 1) % self.width,
                y * self.width + (x + self.width - 1) % self.width,
                (y + 1) % self.height * self.width + x,
                (y + self.height - 1) % self.height * self.width + x,
            ];
            for j in beside {
                if self.of[j] == 0 {
                    self.of[j] = self.of[i];
                    next.push_back(j);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: which part of a picture each piece of clothing shows)
    use super::*;

    fn told(a: &Areas) -> Vec<String> {
        (0..a.height)
            .map(|y| {
                let of = |x| match a.at(y * a.width + x).iter().sum::<usize>() {
                    0 => '.',
                    n => char::from_digit(u32::try_from(n).unwrap(), 10).unwrap(),
                };
                (0..a.width).map(of).collect()
            })
            .collect()
    }

    #[test]
    fn a_piece_shows_its_triangle_of_the_picture() {
        let mut a = Areas::new(8, 4);
        a.triangle(1, [[1.0, 0.0], [4.0, 0.0], [1.0, 3.0]]);
        // The same way round or the other.
        a.triangle(2, [[5.0, 0.0], [5.0, 2.0], [7.0, 0.0]]);
        assert_eq!(told(&a), [".111.22.", ".11..2..", ".1......", "........"]);
    }

    #[test]
    fn a_triangle_too_thin_for_a_pixel_shows_those_at_its_corners() {
        let mut a = Areas::new(8, 1);
        a.triangle(1, [[2.2, 0.2]; 3]);
        a.triangle(2, [[4.0, 0.0], [6.9, 0.1], [4.0, 0.1]]);
        assert_eq!(told(&a), ["..1.2.2."]);
    }

    #[test]
    fn a_picture_repeats_and_pieces_share_what_both_show() {
        let mut a = Areas::new(8, 1);
        a.triangle(1, [[7.0, 0.0], [11.0, 0.0], [7.0, 2.0]]);
        a.triangle(2, [[1.0, 0.0], [4.0, 0.0], [1.0, 2.0]]);
        assert_eq!(told(&a), ["132....1"]);
        // So far apart in the picture that it covers all of it.
        a.triangle(4, [[0.0, 0.0], [90.0, 0.0], [0.0, 90.0]]);
        assert_eq!(told(&a), ["57644445"]);
    }

    #[test]
    fn what_no_piece_shows_goes_to_the_nearest() {
        let mut a = Areas::new(8, 1);
        a.mark(1, 1);
        a.mark(2, 4);
        a.fill();
        assert_eq!(told(&a), ["11122221"]);
    }
}
