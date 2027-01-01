//! A picture brought down to a few colors: which ones, and which of them each pixel takes.
//!
//! The colors are found by splitting the box of the picture's colors where they spread the most,
//! until there are enough, then moving each to the middle of the pixels nearest it. What a pixel's
//! color loses is handed to the pixels after it, so a gradient stays one instead of becoming bands.

use dereth_primitives::num::to_i32;

/// Red, green and blue, 0 to 255.
pub(crate) type Rgb = [u8; 3];

/// A color where distances are taken: each channel as much as an eye tells its steps apart.
type Point = [f32; 3];
const WEIGHTS: Point = [0.55, 0.77, 0.4];

/// How far, on the whole and for all but one pixel of a hundred, a picture may be from its own
/// colors before it is given more of them.
const CLOSE: f32 = 3.0;
const CLOSE_MOST: f32 = 8.0;

/// How often each color is moved to the middle of its pixels.
const ROUNDS: usize = 6;

/// How much of what a pixel loses its neighbors make up for. All of it would carry a color no
/// mixture reaches across the picture.
const SPREAD: f32 = 0.85;

fn point(c: Rgb) -> Point {
    [0, 1, 2].map(|i| f32::from(c[i]) * WEIGHTS[i])
}

fn color(p: Point) -> Rgb {
    [0, 1, 2].map(|i| byte(p[i] / WEIGHTS[i]))
}

/// `v` as a channel.
fn byte(v: f32) -> u8 {
    u8::try_from(to_i32(v.round()).clamp(0, 255)).unwrap_or(0)
}

fn apart(a: Point, b: Point) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

fn nearest(of: &[Point], p: Point) -> usize {
    let mut best = (0, f32::MAX);
    for (i, q) in of.iter().enumerate() {
        let d = apart(*q, p);
        if d < best.1 {
            best = (i, d);
        }
    }
    best.0
}

/// How light a color is, 0 to 255.
pub(crate) fn light(c: Rgb) -> f32 {
    c.iter()
        .zip([0.3, 0.6, 0.1])
        .map(|(v, w)| f32::from(*v) * w)
        .sum()
}

/// Colors that look alike, taken as one: their middle, how many pixels have them, and what they
/// count for. That is less than the pixels, so that a small detail keeps its color beside a large
/// plain area.
struct Alike {
    at: Point,
    pixels: f32,
    counts: f32,
}

/// More colors than this are taken a small cube at a time.
const MANY: usize = 20_000;

/// The pixels' colors, `different` of them.
#[allow(clippy::cast_precision_loss)]
fn alike(pixels: &[Rgb], different: usize) -> Vec<Alike> {
    let drop = if different > MANY { 3 } else { 0 };
    let mut all: Vec<(u32, Rgb)> = pixels
        .iter()
        .map(|c| {
            let cube = c.iter().fold(0, |n, v| n << 8 | u32::from(v >> drop));
            (cube, *c)
        })
        .collect();
    all.sort_unstable();
    all.chunk_by(|a, b| a.0 == b.0)
        .map(|of| {
            let sum = of.iter().fold([0.0f64; 3], |s, (_, c)| {
                [0, 1, 2].map(|i| s[i] + f64::from(c[i]))
            });
            let n = of.len() as f64;
            #[allow(clippy::cast_possible_truncation)]
            let at = [0, 1, 2].map(|i| (sum[i] / n) as f32 * WEIGHTS[i]);
            let pixels = of.len() as f32;
            Alike {
                at,
                pixels,
                counts: pixels.sqrt(),
            }
        })
        .collect()
}

/// A box of colors: where they are, the channel they spread the most in, its middle, and how much.
struct Spread {
    of: Vec<usize>,
    channel: usize,
    middle: f32,
    by: f32,
}

impl Spread {
    fn new(of: Vec<usize>, all: &[Alike]) -> Self {
        let mut best = (0, 0.0, 0.0);
        for channel in 0..3 {
            let (mut n, mut sum) = (0.0, 0.0);
            for a in of.iter().map(|i| &all[*i]) {
                n += a.counts;
                sum += a.at[channel] * a.counts;
            }
            let middle = sum / n;
            let by: f32 = (of.iter().map(|i| &all[*i]))
                .map(|a| (a.at[channel] - middle).powi(2) * a.counts)
                .sum();
            if by > best.2 {
                best = (channel, middle, by);
            }
        }
        Self {
            of,
            channel: best.0,
            middle: best.1,
            by: best.2,
        }
    }
}

/// `most` colors for `all`, or fewer when it has no more.
fn choose(all: &[Alike], most: usize) -> Vec<Point> {
    let mut boxes = vec![Spread::new((0..all.len()).collect(), all)];
    while boxes.len() < most {
        let widest = (0..boxes.len()).max_by(|a, b| boxes[*a].by.total_cmp(&boxes[*b].by));
        let Some(i) = widest.filter(|i| boxes[*i].by > 0.0) else {
            break;
        };
        let b = boxes.swap_remove(i);
        let (low, high): (Vec<_>, Vec<_>) =
            (b.of.iter()).partition(|i| all[**i].at[b.channel] <= b.middle);
        if low.is_empty() || high.is_empty() {
            // Colors as good as the same: nothing to tell apart.
            boxes.push(Spread { by: 0.0, ..b });
            continue;
        }
        boxes.push(Spread::new(low, all));
        boxes.push(Spread::new(high, all));
    }
    let mut colors = Vec::with_capacity(boxes.len());
    let middles = |of: &[Vec<usize>], colors: &mut Vec<Point>| {
        for (k, of) in of.iter().enumerate() {
            let (mut n, mut sum) = (0.0, [0.0; 3]);
            for a in of.iter().map(|i| &all[*i]) {
                n += a.counts;
                sum = [0, 1, 2].map(|i| sum[i] + a.at[i] * a.counts);
            }
            if n > 0.0 {
                let at = sum.map(|s| s / n);
                match colors.get_mut(k) {
                    Some(c) => *c = at,
                    None => colors.push(at),
                }
            }
        }
    };
    let boxes: Vec<Vec<usize>> = boxes.into_iter().map(|b| b.of).collect();
    middles(&boxes, &mut colors);
    for _ in 0..ROUNDS {
        let mut of = vec![Vec::new(); colors.len()];
        for (i, a) in all.iter().enumerate() {
            of[nearest(&colors, a.at)].push(i);
        }
        middles(&of, &mut colors);
    }
    colors
}

/// Whether `colors` are as good as the pixels' own.
#[allow(clippy::cast_precision_loss)]
fn close(all: &[Alike], colors: &[Point]) -> bool {
    let (mut pixels, mut sum, mut far) = (0.0, 0.0, 0.0);
    for a in all {
        let d = apart(colors[nearest(colors, a.at)], a.at);
        pixels += a.pixels;
        sum += d * a.pixels;
        if d > CLOSE_MOST * CLOSE_MOST {
            far += a.pixels;
        }
    }
    sum <= CLOSE * CLOSE * pixels && far * 100.0 <= pixels
}

/// The colors the pixels are drawn in, darkest first: their own when they have no more than the
/// first of `sizes`, else as many as the first of them that comes close to their own, or the last.
pub(crate) fn colors(pixels: &[Rgb], sizes: &[usize]) -> Vec<Rgb> {
    let mut own = pixels.to_vec();
    own.sort_unstable();
    own.dedup();
    let first = sizes.first().copied().unwrap_or(1);
    let mut out = if own.len() <= first {
        own
    } else {
        let all = alike(pixels, own.len());
        let mut found = Vec::new();
        for n in sizes {
            found = choose(&all, *n);
            if close(&all, &found) {
                break;
            }
        }
        found.into_iter().map(color).collect()
    };
    out.sort_by(|a, b| light(*a).total_cmp(&light(*b)));
    out
}

/// For each pixel of a picture `width` wide, which of `colors` it takes; a pixel that is `None`
/// takes none, and nothing is handed across it.
pub(crate) fn place(width: usize, pixels: &[Option<Rgb>], colors: &[Rgb]) -> Vec<usize> {
    let colors: Vec<Point> = colors.iter().map(|c| point(*c)).collect();
    spread(width, pixels, [0.0; 3], |p, owed| {
        let want = [0, 1, 2].map(|i| (point(*p)[i] + owed[i]).clamp(0.0, 255.0 * WEIGHTS[i]));
        let k = nearest(&colors, want);
        (k, [0, 1, 2].map(|i| want[i] - colors[k][i]))
    })
}

/// For each of `values` (from 0 to 1) of a picture `width` wide, which of `shades` it is: those of
/// the even steps from 0 to `last` that there are, in order. `None` as in [`place`].
pub(crate) fn steps(width: usize, values: &[Option<f32>], last: u16, shades: &[u16]) -> Vec<usize> {
    let at: Vec<f32> = shades.iter().map(|s| f32::from(*s)).collect();
    let [darkest, lightest] = [at.first(), at.last()].map(|s| s.copied().unwrap_or(0.0));
    spread(width, values, [0.0], |v, owed| {
        let want = (v * f32::from(last) + owed[0]).clamp(darkest, lightest);
        let above = at.partition_point(|s| *s <= want);
        let below = above.saturating_sub(1);
        let nearer = at.get(above).is_some_and(|s| s - want <= want - at[below]);
        let k = if nearer { above } else { below };
        (k, [want - at.get(k).copied().unwrap_or(want)])
    })
}

/// Each of a picture's pixels in turn, with what those before it owe it: `take` answers what the
/// pixel becomes, and what it lost by it.
fn spread<T, const N: usize>(
    width: usize,
    pixels: &[Option<T>],
    none: [f32; N],
    mut take: impl FnMut(&T, [f32; N]) -> (usize, [f32; N]),
) -> Vec<usize> {
    let mut out = vec![0; pixels.len()];
    let mut owed = vec![none; pixels.len()];
    for (i, p) in pixels.iter().enumerate() {
        let Some(p) = p else {
            continue;
        };
        let (taken, lost) = take(p, owed[i]);
        out[i] = taken;
        let x = i % width;
        // To the right, and below: to the left, straight down, and to the right.
        let mut next: [(Option<usize>, f32); 4] = [(None, 0.0); 4];
        if x + 1 < width {
            next[0] = (Some(i + 1), 7.0);
            next[3] = (Some(i + width + 1), 1.0);
        }
        if x > 0 {
            next[1] = (Some(i + width - 1), 3.0);
        }
        next[2] = (Some(i + width), 5.0);
        for (j, share) in next {
            let Some(j) = j.filter(|j| pixels.get(*j).is_some_and(Option::is_some)) else {
                continue;
            };
            for n in 0..N {
                owed[j][n] += lost[n] * share / 16.0 * SPREAD;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a picture brought down to a few colors)
    use super::*;

    #[test]
    fn a_picture_of_few_colors_keeps_them_exactly() {
        let pixels = [
            [200, 150, 60],
            [10, 20, 30],
            [200, 150, 60],
            [255, 255, 255],
        ];
        let few = colors(&pixels, &[8]);
        assert_eq!(few, [[10, 20, 30], [200, 150, 60], [255, 255, 255]]);
        let own = place(2, &pixels.map(Some), &few);
        assert_eq!(own, [1, 0, 1, 2]);
    }

    #[test]
    fn a_picture_takes_more_colors_only_when_it_needs_them() {
        // Two hues, each from dark to light: 512 colors.
        let hues: Vec<Rgb> = (0..=255u8)
            .flat_map(|v| [[v, v / 2, 0], [0, v / 2, v]])
            .collect();
        let many = colors(&hues, &[16, 128, 256]);
        assert_eq!(many.len(), 128, "sixteen are too few, and 256 not needed");
        // Shades so near each other need no more than the first.
        let near: Vec<Rgb> = (100..=120u8).map(|v| [v, v, v]).collect();
        assert_eq!(colors(&near, &[16, 128]).len(), 16);
    }

    #[test]
    fn a_small_detail_keeps_its_color_beside_a_large_area() {
        let mut pixels: Vec<Rgb> = (0..40_000u32)
            .map(|i| {
                let v = u8::try_from(i % 200).unwrap();
                [v, v, v]
            })
            .collect();
        pixels.extend([[255, 90, 0]; 40]);
        let few = colors(&pixels, &[16]);
        let nearest = few.iter().map(|c| apart(point(*c), point([255, 90, 0])));
        assert!(nearest.fold(f32::MAX, f32::min) < 16.0, "{few:?}");
    }

    /// A slow gradient over a few shades, all there are or every other eight of them: every stretch
    /// of it averages to its own color, so no shade shows as a band.
    #[test]
    #[allow(clippy::cast_precision_loss)]
    fn a_gradient_in_few_shades_has_no_bands() {
        let (width, height) = (256, 32);
        let values: Vec<Option<f32>> = (0..width * height)
            .map(|i| Some(0.3 + 0.2 * (i % width) as f32 / width as f32))
            .collect();
        let some: Vec<u16> = (0..64).filter(|s| s / 8 % 2 == 1).collect();
        for (last, shades) in [(23, (0..24).collect()), (63, some)] {
            let taken = steps(width, &values, last, &shades);
            for from in (0..width - 16).step_by(16) {
                let block = (0..height).flat_map(|y| (from..from + 16).map(move |x| y * width + x));
                let (mut is, mut was) = (0.0, 0.0);
                for i in block {
                    is += f32::from(shades[taken[i]]) / f32::from(last);
                    was += values[i].unwrap();
                }
                let n = (16 * height) as f32;
                assert!((is - was).abs() / n < 0.01, "at {from}: {is} for {was}");
            }
        }
    }

    #[test]
    fn nothing_is_handed_across_a_pixel_that_takes_no_color() {
        let pixels = [Some([100, 100, 100]), None, Some([100, 100, 100])];
        assert_eq!(place(3, &pixels, &[[0, 0, 0], [110, 110, 110]]), [1, 0, 1]);
    }
}
