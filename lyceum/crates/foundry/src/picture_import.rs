//! A person's own picture, made one the game can lay on a model: read from a PNG, in a size a
//! texture can have, and the rows that bring it ([`crate::source`]).

use std::fmt::Write as _;

/// The longest side a texture can have.
pub const LONGEST: u32 = 2048;
/// The side of an item's icon.
pub const ICON: u32 = 32;
/// How solid a point of an icon is that is still seen: the files from before Throne of Destiny know
/// only clear and solid ones.
const SEEN: u8 = 32;
/// The longest side a picture can come with, which is more than anyone draws.
const MOST: u32 = 16_384;
/// How a JPEG begins.
const JPEG: [u8; 2] = [0xFF, 0xD8];

/// A picture to be a texture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Its points in rows from the top: red, green, blue and how solid.
    pub rgba: Vec<u8>,
    pub size: (u32, u32),
    /// The size it came in.
    pub was: (u32, u32),
}

/// The side a texture has for a picture's side of `n`: the nearest power of two there is room for.
fn side(n: u32) -> u32 {
    let n = n.max(1);
    let above = n.next_power_of_two().min(LONGEST);
    let below = (above / 2).max(1);
    match n >= above || above - n <= n - below {
        true => above,
        false => below,
    }
}

/// The points of the PNG `bytes`, and its size.
fn points(bytes: &[u8]) -> Result<(Vec<u8>, (u32, u32)), String> {
    let bad = |e: png::DecodingError| match e {
        png::DecodingError::Format(_) => "it isn't a PNG picture, or is damaged".to_owned(),
        e => format!("it can't be read: {e}"),
    };
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let (w, h) = {
        let header = decoder.read_header_info().map_err(bad)?;
        (header.width, header.height)
    };
    if w > MOST || h > MOST {
        return Err(format!(
            "it is {w} × {h} pixels, and {MOST} × {MOST} is the most"
        ));
    }
    let mut reader = decoder.read_info().map_err(bad)?;
    let mut all = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut all).map_err(bad)?;
    let points = &all[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Grayscale => points.iter().flat_map(|v| [*v, *v, *v, 255]).collect(),
        png::ColorType::GrayscaleAlpha => {
            let all = points.as_chunks::<2>().0.iter();
            all.flat_map(|[v, a]| [*v, *v, *v, *a]).collect()
        }
        png::ColorType::Rgb => {
            let all = points.as_chunks::<3>().0.iter();
            all.flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect()
        }
        png::ColorType::Rgba => points.to_vec(),
        png::ColorType::Indexed => return Err("its palette can't be read".to_owned()),
    };
    Ok((rgba, (w, h)))
}

impl Picture {
    /// Reads the PNG `bytes`, and brings it to the nearest size a texture can have.
    ///
    /// # Errors
    /// It isn't a PNG, is damaged, or is larger than anyone draws.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let (rgba, was) = points(bytes)?;
        Ok(Self::sized(rgba, was))
    }

    /// Reads the PNG `bytes` that says where dyes color a texture of the size `size`, in that size:
    /// white there, black elsewhere.
    ///
    /// # Errors
    /// As [`Self::read`], and one with nothing white in it.
    pub fn dye_areas(bytes: &[u8], size: (u32, u32)) -> Result<Self, String> {
        let (rgba, was) = points(bytes)?;
        let rgba = sized(&rgba, was, size);
        // As white as a dye needs it: half, and what is see-through isn't.
        let is_white = |[r, g, b, a]: &[u8; 4]| {
            let [r, g, b, a] = [*r, *g, *b, *a].map(u32::from);
            (3 * r + 6 * g + b) * a >= 10 * 255 * 255 / 2
        };
        let white: Vec<bool> = rgba.as_chunks::<4>().0.iter().map(is_white).collect();
        if !white.contains(&true) {
            return Err("nothing in it is white".to_owned());
        }
        let point = |white: &bool| match white {
            true => [255; 4],
            false => [0, 0, 0, 255],
        };
        let rgba = white.iter().flat_map(point).collect();
        Ok(Self { rgba, size, was })
    }

    /// Reads the PNG or the JPEG `bytes`, as [`Self::read`] does a PNG.
    ///
    /// # Errors
    /// As there.
    pub fn of_any(bytes: &[u8]) -> Result<Self, String> {
        use zune_jpeg::zune_core::bytestream::ZCursor;
        use zune_jpeg::zune_core::colorspace::ColorSpace;
        use zune_jpeg::zune_core::options::DecoderOptions;

        if !bytes.starts_with(&JPEG) {
            return Self::read(bytes);
        }
        let most = MOST as usize;
        let options = DecoderOptions::default()
            .jpeg_set_out_colorspace(ColorSpace::RGBA)
            .set_max_width(most)
            .set_max_height(most);
        let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        let bad = |e| format!("it can't be read: {e}");
        let rgba = decoder.decode().map_err(bad)?;
        let info = decoder.info().ok_or("it can't be read")?;
        Ok(Self::sized(rgba, (info.width.into(), info.height.into())))
    }

    /// Reads the PNG `bytes` as the icon of an item: all of it in the size that has, clear beside one
    /// that isn't square.
    ///
    /// # Errors
    /// As [`Self::read`], and one with nothing in it.
    #[allow(clippy::cast_possible_truncation)] // LINT-OK: a side is no longer than an icon's
    pub fn icon(bytes: &[u8]) -> Result<Self, String> {
        let (from, was) = points(bytes)?;
        let longest = u64::from(was.0.max(was.1)).max(1);
        let side = |n: u32| {
            let n = (u64::from(n) * u64::from(ICON) * 2 / longest).div_ceil(2);
            (n as u32).clamp(1, ICON)
        };
        let (w, h) = (side(was.0), side(was.1));
        let drawn = sized(&from, was, (w, h));
        let mut rgba = vec![0; (ICON * ICON * 4) as usize];
        let (x0, y0) = ((ICON - w) / 2, (ICON - h) / 2);
        let mut is_empty = true;
        for (i, p) in (0..).zip(drawn.as_chunks::<4>().0) {
            if p[3] < SEEN {
                continue;
            }
            is_empty = false;
            // The older files say by black where nothing is, so what is drawn black isn't quite.
            let p = match p {
                [0, 0, 0, a] => [1, 1, 1, *a],
                p => *p,
            };
            let at = ((y0 + i / w) * ICON + x0 + i % w) as usize * 4;
            rgba[at..at + 4].copy_from_slice(&p);
        }
        match is_empty {
            true => Err("nothing is in it".to_owned()),
            false => Ok(Self {
                rgba,
                size: (ICON, ICON),
                was,
            }),
        }
    }

    /// The row that brings it as the icon `name`, which a person calls `title`; its file in the pack
    /// is `path`.
    #[must_use]
    pub fn icon_row(name: &str, title: &str, path: &str) -> String {
        let said = |text: &str| toml_edit::Value::from(text).to_string();
        format!(
            "[[render-surface]]\nname = {}\ntitle = {}\npicture = {}\n",
            said(name),
            said(title),
            said(path)
        )
    }

    /// The picture `rgba` of the size `was`, in the nearest size a texture can have.
    fn sized(rgba: Vec<u8>, was: (u32, u32)) -> Self {
        let size = (side(was.0), side(was.1));
        Self {
            rgba: sized(&rgba, was, size),
            size,
            was,
        }
    }

    /// Whether any of it is clear.
    #[must_use]
    pub fn is_clear(&self) -> bool {
        self.rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 255)
    }

    /// It as a PNG with nothing in it but the picture.
    ///
    /// # Errors
    /// It can't be written, which only happens without memory.
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let clear = self.is_clear();
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.size.0, self.size.1);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_color(match clear {
            true => png::ColorType::Rgba,
            false => png::ColorType::Rgb,
        });
        let solid: Vec<u8>;
        let points = match clear {
            true => &self.rgba,
            false => {
                let all = self.rgba.as_chunks::<4>().0.iter();
                solid = all.flat_map(|[r, g, b, _]| [*r, *g, *b]).collect();
                &solid
            }
        };
        let said = |e: png::EncodingError| e.to_string();
        let mut writer = encoder.write_header().map_err(said)?;
        writer.write_image_data(points).map_err(said)?;
        writer.finish().map_err(said)?;
        Ok(out)
    }

    /// The rows that bring it as the texture `name`, which a person calls `title`; its file in the
    /// pack is `path`, and `dye` that of its [`Self::dye_areas`].
    #[must_use]
    pub fn rows(&self, name: &str, title: &str, (path, dye): (&str, Option<&str>)) -> String {
        let said = |text: &str| toml_edit::Value::from(text).to_string();
        // One that dyes color gets the format that takes.
        let how = match dye {
            Some(dye) => format!("dye = {}", said(dye)),
            None if self.is_clear() => "format = \"a8r8g8b8\"".to_owned(),
            None => "format = \"r8g8b8\"".to_owned(),
        };
        let mut out = String::new();
        let _ = write!(
            out,
            "[[render-surface]]\nname = {name}\npicture = {path}\n{how}\n\n\
             [[surface-texture]]\nname = {name}\ntitle = {title}\nlevels = [{name}]\n",
            name = said(name),
            title = said(title),
            path = said(path),
        );
        out
    }
}

/// The points of a line of `to` of those of a line of `from`: for each the first it is made of, and
/// how much of every one from there on.
#[allow(clippy::cast_precision_loss)] // a picture's side
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // LINT-OK: places in a line
fn parts(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
    let step = from as f32 / to as f32;
    // Made smaller, each is the average of those it stands for; larger, it is between two.
    let wide = step.max(1.0);
    let of = |n: u32| {
        let middle = (n as f32 + 0.5) * step;
        let first = (middle - wide).floor().max(0.0) as usize;
        let last = ((middle + wide).ceil() as usize).min(from as usize);
        let much = |i: usize| (1.0 - (i as f32 + 0.5 - middle).abs() / wide).max(0.0);
        let mut all: Vec<f32> = (first..last).map(much).collect();
        let sum: f32 = all.iter().sum();
        all.iter_mut().for_each(|v| *v /= sum);
        (first, all)
    };
    (0..to).map(of).collect()
}

/// `rgba` of the size `from` in the size `to`. What is clear gives its color to nothing.
fn sized(rgba: &[u8], from: (u32, u32), to: (u32, u32)) -> Vec<u8> {
    if from == to {
        return rgba.to_vec();
    }
    let (w, wide) = (from.0 as usize, to.0 as usize);
    let solid: Vec<[f32; 4]> = (rgba.as_chunks::<4>().0.iter())
        .map(|p| {
            let a = f32::from(p[3]) / 255.0;
            [
                f32::from(p[0]) * a,
                f32::from(p[1]) * a,
                f32::from(p[2]) * a,
                a,
            ]
        })
        .collect();
    let sum = |all: &mut dyn Iterator<Item = (&[f32; 4], &f32)>| {
        let mut out = [0.0_f32; 4];
        for (p, much) in all {
            for (o, v) in out.iter_mut().zip(p) {
                *o += v * much;
            }
        }
        out
    };
    let across = parts(from.0, to.0);
    let mut lines: Vec<[f32; 4]> = Vec::with_capacity(wide * from.1 as usize);
    for line in solid.chunks_exact(w) {
        lines.extend(
            across
                .iter()
                .map(|(first, all)| sum(&mut line[*first..].iter().zip(all))),
        );
    }
    let down = parts(from.1, to.1);
    let mut out = Vec::with_capacity(wide * to.1 as usize * 4);
    for (first, all) in &down {
        for x in 0..wide {
            let column = lines[first * wide + x..].iter().step_by(wide);
            let [r, g, b, a] = sum(&mut column.zip(all));
            let whole = |v: f32| {
                // LINT-OK: kept between nought and the most a byte holds.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let v = v.round().clamp(0.0, 255.0) as u8;
                v
            };
            let of = |v: f32| whole(if a > 0.0 { v / a } else { 0.0 });
            out.extend([of(r), of(g), of(b), whole(a * 255.0)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a picture of one's own is brought in)
    use super::*;

    fn picture(size: (u32, u32), at: impl Fn(u32, u32) -> [u8; 4]) -> Picture {
        let all = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y)));
        Picture {
            rgba: all.flat_map(|(x, y)| at(x, y)).collect(),
            size,
            was: size,
        }
    }

    #[test]
    fn a_side_goes_to_the_nearest_a_texture_can_have() {
        let all = [0, 1, 3, 5, 6, 300, 400, 1024, 1500, 1600, 2049, 9000].map(side);
        assert_eq!(all, [1, 1, 4, 4, 8, 256, 512, 1024, 1024, 2048, 2048, 2048]);
    }

    #[test]
    fn a_picture_that_fits_stays_as_it_is_and_says_nothing_else() {
        let at = |x: u32, y: u32| {
            [
                u8::try_from(x * 30).unwrap(),
                u8::try_from(y * 60).unwrap(),
                7,
                255,
            ]
        };
        let one = picture((8, 4), at);
        let bytes = one.png().unwrap();
        assert_eq!(Picture::read(&bytes).unwrap(), one);
        assert!(!one.is_clear());
        assert!(one
            .rows("a", "A", ("art/a.png", None))
            .contains("\"r8g8b8\""));
        let clear = picture((2, 2), |x, _| [1, 2, 3, if x == 0 { 0 } else { 255 }]);
        assert_eq!(Picture::read(&clear.png().unwrap()).unwrap(), clear);
        assert!(clear
            .rows("a", "A", ("art/a.png", None))
            .contains("\"a8r8g8b8\""));
    }

    #[test]
    fn what_is_clear_gives_no_color_to_what_is_beside_it() {
        // Stripes a point wide: white, and green that isn't seen.
        let stripes = picture((6, 6), |x, _| match x % 2 {
            0 => [255, 255, 255, 255],
            _ => [0, 255, 0, 0],
        });
        let made = Picture::read(&stripes.png().unwrap()).unwrap();
        assert_eq!((made.was, made.size), ((6, 6), (8, 8)));
        let points = made.rgba.as_chunks::<4>().0;
        assert!(
            points.iter().all(|p| p[3] == 0 || p[..3] == [255; 3]),
            "{points:?}"
        );
        // One color is that color in any size.
        let plain = picture((300, 90), |_, _| [10, 20, 30, 255]);
        let made = Picture::read(&plain.png().unwrap()).unwrap();
        assert_eq!(made.size, (256, 64));
        assert!(made
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [10, 20, 30, 255]));
    }

    #[test]
    fn an_icon_is_all_of_a_picture_in_its_size_and_clear_beside_it() {
        let wide = picture((128, 64), |x, _| match x < 64 {
            true => [255, 0, 0, 255],
            false => [0, 0, 0, 255],
        });
        let made = Picture::icon(&wide.png().unwrap()).unwrap();
        assert_eq!((made.was, made.size), ((128, 64), (32, 32)));
        let at = |x: usize, y: usize| made.rgba.as_chunks::<4>().0[y * 32 + x];
        assert_eq!([at(0, 7), at(0, 24)], [[0; 4]; 2]);
        assert_eq!([at(0, 8), at(0, 23)], [[255, 0, 0, 255]; 2]);
        // Black stays seen where the older files have it for what is clear.
        assert_eq!([at(31, 8), at(31, 23)], [[1, 1, 1, 255]; 2]);
        // One of its size stays as it is.
        let own = picture((32, 32), |x, y| match (x, y) {
            (3, 4) => [255; 4],
            (5, _) => [200, 10, 10, 8],
            _ => [9, 8, 7, 255],
        });
        let made = Picture::icon(&own.png().unwrap()).unwrap();
        let at = |x: usize, y: usize| made.rgba.as_chunks::<4>().0[y * 32 + x];
        assert_eq!(
            [at(3, 4), at(5, 0), at(0, 0)],
            [[255; 4], [0; 4], [9, 8, 7, 255]]
        );
        // A line of points is one still, and nothing at all is no icon.
        let line = picture((1, 300), |_, _| [9, 8, 7, 255]).png().unwrap();
        assert!(Picture::icon(&line).is_ok());
        let none = picture((32, 32), |_, _| [0; 4]).png().unwrap();
        assert_eq!(Picture::icon(&none), Err("nothing is in it".to_owned()));
    }

    #[test]
    fn what_is_no_picture_is_refused_in_words() {
        let why = Picture::read(b"GIF89a, perhaps").unwrap_err();
        assert!(why.contains("isn't a PNG"), "{why}");
        let mut cut = picture((16, 16), |_, _| [9; 4]).png().unwrap();
        cut.truncate(cut.len() / 2);
        assert!(Picture::read(&cut).is_err());
    }

    #[test]
    fn dye_areas_are_black_and_white_in_the_size_of_their_texture() {
        // White, half see-through white, light gray, dark gray.
        let all = [
            [255; 4],
            [255, 255, 255, 90],
            [140, 140, 140, 255],
            [100, 100, 100, 255],
        ];
        let drawn = picture((4, 1), |x, _| all[x as usize]);
        let areas = Picture::dye_areas(&drawn.png().unwrap(), (4, 1)).unwrap();
        let [white, black] = [[255; 4], [0, 0, 0, 255]];
        assert_eq!(areas.rgba.as_chunks::<4>().0, [white, black, white, black]);
        let large = picture((64, 64), |x, _| if x < 32 { white } else { black });
        let areas = Picture::dye_areas(&large.png().unwrap(), (16, 32)).unwrap();
        assert_eq!((areas.size, areas.was), ((16, 32), (64, 64)));
        let whites = areas
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p == white);
        assert_eq!(whites.count(), 16 * 32 / 2);
        let none = picture((2, 2), |_, _| black).png().unwrap();
        let why = Picture::dye_areas(&none, (2, 2)).unwrap_err();
        assert!(why.contains("white"), "{why}");
    }

    #[test]
    fn what_dyes_color_is_written_without_a_format() {
        let one = picture((1, 1), |_, _| [9, 9, 9, 255]);
        let rows = one.rows("a", "A", ("art/a.png", Some("art/a-dye.png")));
        let rows: toml::Table = rows.parse().unwrap();
        let row = &rows["render-surface"][0];
        assert_eq!(row["dye"].as_str(), Some("art/a-dye.png"));
        assert!(row.get("format").is_none());
    }

    #[test]
    fn a_title_with_quotes_is_still_one_row() {
        let one = picture((1, 1), |_, _| [0, 0, 0, 255]);
        let rows = one.rows(
            "war-paint",
            "The \"Red\" \\ Paint",
            ("art/war-paint.png", None),
        );
        let rows: toml::Table = rows.parse().unwrap();
        let title = rows["surface-texture"][0]["title"].as_str();
        assert_eq!(title, Some("The \"Red\" \\ Paint"));
    }
}
