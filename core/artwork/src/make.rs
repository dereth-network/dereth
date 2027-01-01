//! A pack's records numbered, and made as the files of an era hold them: what [`crate::records`]
//! reads comes in, and records ready to lay over the files come out.

use std::collections::BTreeMap;
use std::path::Path;

use dereth_assets::{Surface, SurfaceTexture};
use dereth_dat::ContainerEra;
pub use dereth_gltf::{DiskResources, Resources};
use dereth_pack::error::{Error, Loc};
use dereth_pack::{Dialect, Lock};
use dereth_primitives::{DataId, EraId};

use crate::clothing::Files;
use crate::dyes::Dyes;
use crate::era::files_of;
use crate::model_import::worn::Bodies;
use crate::model_import::Record;
use crate::pictures;
use crate::records::{Located, NewRecord, PixelFormat, RecordRef, Target};
use crate::symbol::Kind;

/// The version a new record is stamped with, as a patched record is marked.
pub const NEW_RECORD_VERSION: u16 = 3;

/// The files the records are made over, and what the names in them stand for.
pub struct Over<'a> {
    /// The era whose files these are.
    pub era: EraId,
    /// The record of a portal file under these, with its version.
    pub record: &'a dyn Fn(DataId) -> Option<(Vec<u8>, u16)>,
    /// The files the packs' pictures are read from.
    pub files: &'a dyn Resources,
    /// Whether a pack defines a symbol.
    pub defined: &'a dyn Fn(Kind, &str) -> bool,
    /// The id a symbol was given.
    pub id: &'a dyn Fn(Kind, &str) -> Option<u32>,
}

impl std::fmt::Debug for Over<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Over")
            .field("era", &self.era)
            .finish_non_exhaustive()
    }
}

impl Over<'_> {
    /// The id `r`, named at `at`, stands for.
    pub(crate) fn resolve(&self, at: &Loc, kind: Kind, r: &RecordRef) -> Result<DataId, Error> {
        match r {
            RecordRef::Id(id) => Ok(*id),
            RecordRef::Symbol(sym) => {
                if !(self.defined)(kind, sym) {
                    return Err(Error::source(at, format!("no pack defines {kind} {sym}")));
                }
                (self.id)(kind, sym)
                    .map(DataId)
                    .ok_or_else(|| Error::source(at, format!("{kind} {sym} was not numbered")))
            }
        }
    }
}

/// A record of the portal file, made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub id: DataId,
    pub bytes: Vec<u8>,
    pub version: u16,
    /// It is a palette, a palette set or a clothing table ([`NewRecord::is_clothing`]), or a picture
    /// that is made as the clothing that wears it says ([`Dyes`]).
    pub clothing: bool,
}

/// Give the new record `symbol` of `kind` its id in `lock`, and answer it: the lowest above `above`
/// in the kind's span that neither the files (`taken`), in the layout `layout`, nor the lockfile
/// holds.
///
/// # Errors
/// A span with no id left, and a detail record whose one id is taken.
pub fn number<D: Dialect<Kind = Kind>>(
    lock: &Lock<D>,
    kind: Kind,
    symbol: &str,
    layout: ContainerEra,
    above: u32,
    taken: &dyn Fn(u32) -> bool,
) -> Result<u32, Error> {
    // The files before Throne of Destiny reach a model's detail record by the model's own id: the
    // record takes the id its nearest level's implies.
    if kind == Kind::Degrade && layout == ContainerEra::Classic {
        let level = crate::model_import::nearest_level(symbol);
        let model = lock.get(Kind::GfxObj, &level).ok_or_else(|| {
            Error::Refused(format!("{symbol} has no model {level} to be found by"))
        })?;
        let id = dereth_assets::geometry::implicit_degrade_id(DataId(model)).raw();
        if taken(id) || lock.holds_record_id(id) {
            return Err(Error::Refused(format!(
                "{symbol}: {id:#010X}, the id {level} reaches its detail by, is taken"
            )));
        }
        return Ok(id);
    }
    let (lo, hi) = kind.span().unwrap_or((0, 0));
    let mut id = above.saturating_add(1);
    while id <= hi && (taken(id) || lock.holds_record_id(id)) {
        id += 1;
    }
    if id > hi {
        return Err(Error::Refused(format!(
            "no {kind} id is left for {symbol}: {lo:#010X} to {hi:#010X} is full"
        )));
    }
    Ok(id)
}

/// The palettes the dyed sets among `rows` make with them, each with the set's place: `record` is
/// the record of a portal file under them, in the layout of `era`'s files.
///
/// # Errors
/// A set like one the files don't have, or one that doesn't read.
pub fn dyed<'r>(
    rows: impl IntoIterator<Item = &'r Located<NewRecord>>,
    era: EraId,
    record: &dyn Fn(DataId) -> Option<(Vec<u8>, u16)>,
) -> Result<Vec<(String, Loc)>, Error> {
    let mut out = Vec::new();
    for r in rows {
        let NewRecord::PaletteSet(set) = &r.item else {
            continue;
        };
        let from = Files {
            at: &r.at,
            era,
            record: &|id| Some(record(id)?.0),
            resolve: &|_, _| Err(Error::source(&r.at, "no palette is numbered yet")),
        };
        for (sym, _) in set.dyed(&from)? {
            out.push((sym, r.at.clone()));
        }
    }
    Ok(out)
}

/// A picture, read: width, height, and four bytes a pixel, red, green, blue, alpha.
pub(crate) fn read_picture(
    files: &dyn Resources,
    at: &Loc,
    path: &Path,
) -> Result<(u32, u32, Vec<u8>), Error> {
    let bad = |why: String| Error::source(at, format!("{}: {why}", path.display()));
    let bytes = files.read(path).map_err(|e| bad(e.to_string()))?;
    let mut decoder = png::Decoder::new(bytes.as_slice());
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| bad(e.to_string()))?;
    // Before there is room made for it: a small file can say any size.
    let (w, h) = (reader.info().width, reader.info().height);
    if !w.is_power_of_two() || !h.is_power_of_two() || w > 2048 || h > 2048 {
        return Err(bad(format!(
            "{w} x {h}: a texture's sides are powers of two, up to 2048"
        )));
    }
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| bad(e.to_string()))?;
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err(bad("an indexed picture was not expanded".into())),
    };
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for row in buf[..info.buffer_size()].chunks_exact(info.line_size) {
        for px in row[..w as usize * channels].chunks_exact(channels) {
            rgba.extend_from_slice(&match channels {
                1 => [px[0], px[0], px[0], 255],
                2 => [px[0], px[0], px[0], px[1]],
                3 => [px[0], px[1], px[2], 255],
                _ => [px[0], px[1], px[2], px[3]],
            });
        }
    }
    Ok((w, h, rgba))
}

/// A picture's pixels in a record's format, top row first.
fn pixels(format: PixelFormat, rgba: &[u8]) -> Vec<u8> {
    let quads = rgba.as_chunks::<4>().0;
    match format {
        PixelFormat::A8R8G8B8 => quads
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect(),
        PixelFormat::R8G8B8 => quads.iter().flat_map(|p| [p[2], p[1], p[0]]).collect(),
    }
}

/// The records `rows` describe, made over the files `over`, in the order they are to be laid. Their
/// pictures that dyes color go into `dyes`, and are in their own colors until [`Dyes::finish`].
///
/// # Errors
/// A row that names a record neither the packs nor the files have, a picture or a model that can't
/// be read, and a record the era's files can't hold.
#[allow(clippy::too_many_lines)]
pub fn make<'r>(
    rows: impl IntoIterator<Item = &'r Located<NewRecord>>,
    over: &Over<'_>,
    dyes: &mut Dyes,
) -> Result<Vec<Made>, Error> {
    let era = over.era;
    let mut out = Vec::new();
    // The pictures this build makes, by id: in files whose image textures hold their pixels, a
    // texture is made from its first image's.
    let mut pictures: BTreeMap<u32, pictures::Rgba> = BTreeMap::new();
    // Those textures, made once every picture is: each with its source, its first image and its
    // version.
    let mut holding: Vec<(DataId, Loc, DataId, u16)> = Vec::new();
    let rows: Vec<&Located<NewRecord>> = rows.into_iter().collect();
    // The models made here that others can be made for, by their names.
    let bodies: BTreeMap<String, &Record> = (rows.iter())
        .filter_map(|r| match &r.item {
            NewRecord::Geometry {
                target: Target::New(sym),
                record,
            } if record.kind() == Kind::Setup => Some((sym.clone(), &**record)),
            _ => None,
        })
        .collect();
    for r in rows {
        let at = &r.at;
        let kind = r.item.kind();
        let id = match r.item.target() {
            Target::New(sym) => over.resolve(at, kind, &RecordRef::Symbol(sym.clone()))?,
            Target::Replace(id) => {
                if id.raw() >> 24 != kind.span().map_or(0, |(lo, _)| lo >> 24) {
                    return Err(Error::source(
                        at,
                        format!("{:#010X} is not a {kind}", id.raw()),
                    ));
                }
                *id
            }
        };
        let version = {
            match r.item.target() {
                Target::Replace(_) => {
                    let Some((_, v)) = (over.record)(id) else {
                        return Err(Error::source(
                            at,
                            format!(
                                "{:#010X} is not in the files; a new record has a name",
                                id.raw()
                            ),
                        ));
                    };
                    v
                }
                Target::New(_) => NEW_RECORD_VERSION,
            }
        };
        let held = |r: Result<Vec<u8>, dereth_assets::AssetError>| {
            r.map_err(|e| {
                Error::source(
                    at,
                    format!(
                        "{:#010X} cannot be written in {}: {e}",
                        id.raw(),
                        files_of(era)
                    ),
                )
            })
        };
        // The palettes a dyed set makes with it.
        let mut palettes: Vec<(DataId, Vec<u8>)> = Vec::new();
        let bytes = match &r.item {
            NewRecord::Geometry { record, .. } => {
                if let Some(picture) = record.picture() {
                    pictures.insert(id.raw(), picture);
                }
                let fitted = record.fitted(
                    at,
                    &Bodies {
                        era,
                        record: over.record,
                        id: &|body| over.resolve(at, Kind::Setup, body),
                        beside: &|body| match body {
                            RecordRef::Symbol(sym) => bodies.get(sym).copied(),
                            RecordRef::Id(_) => None,
                        },
                    },
                )?;
                let record = fitted.as_ref().unwrap_or(record);
                record.encode(era, id, |kind, reference| over.resolve(at, kind, reference))?
            }
            NewRecord::RenderSurface {
                picture,
                format,
                category,
                ..
            } => {
                let (width, height, rgba) = read_picture(over.files, at, picture)?;
                let picture = pictures::Rgba {
                    width,
                    height,
                    pixels: rgba,
                };
                let bytes = held(pictures::image_record(era, id, &picture, || {
                    (format.id(), *category, pixels(*format, &picture.pixels))
                }))?;
                pictures.insert(id.raw(), picture);
                bytes
            }
            NewRecord::Dyed(item) => {
                let picture = dyes.read(over.files, at, id, item)?;
                let bytes = held(pictures::image_record(era, id, picture, || {
                    let format = PixelFormat::A8R8G8B8;
                    (format.id(), item.category, pixels(format, &picture.pixels))
                }))?;
                pictures.insert(id.raw(), picture.clone());
                bytes
            }
            NewRecord::SurfaceTexture {
                levels, category, ..
            } => {
                let levels: Vec<DataId> = levels
                    .iter()
                    .map(|l| over.resolve(at, Kind::RenderSurface, l))
                    .collect::<Result<_, _>>()?;
                match era.container_era() {
                    ContainerEra::Classic => {
                        let Some(first) = levels.first() else {
                            return Err(Error::source(at, "an image texture has an image"));
                        };
                        holding.push((id, at.clone(), *first, version));
                        continue;
                    }
                    ContainerEra::Modern => held(
                        SurfaceTexture {
                            id,
                            data_category: *category,
                            // The constant every image texture carries.
                            unknown_byte: 2,
                            source_levels: levels,
                        }
                        .encode_for(era),
                    )?,
                }
            }
            NewRecord::Surface {
                surface_type,
                texture,
                palette,
                color,
                translucency,
                luminosity,
                diffuse,
                ..
            } => held(
                Surface {
                    surface_type: *surface_type,
                    orig_texture_id: texture
                        .as_ref()
                        .map(|t| over.resolve(at, Kind::SurfaceTexture, t))
                        .transpose()?,
                    orig_palette_id: if texture.is_some() {
                        Some(match palette {
                            Some(p) => over.resolve(at, Kind::Palette, p)?,
                            None => DataId(0),
                        })
                    } else {
                        None
                    },
                    color_value: *color,
                    translucency: *translucency,
                    luminosity: *luminosity,
                    diffuse: *diffuse,
                }
                .encode_for(era, id),
            )?,
            NewRecord::Palette(_) | NewRecord::PaletteSet(_) | NewRecord::Clothing(_) => {
                let from = Files {
                    at,
                    era,
                    record: &|id| Some((over.record)(id)?.0),
                    resolve: &|kind, r| over.resolve(at, kind, r),
                };
                match &r.item {
                    NewRecord::Palette(p) => p.make(id, &from)?,
                    NewRecord::PaletteSet(s) => {
                        let dyed = s.dyed(&from)?;
                        for (sym, p) in &dyed {
                            let id =
                                (from.resolve)(Kind::Palette, &RecordRef::Symbol(sym.clone()))?;
                            palettes.push((id, p.make(id, &from)?));
                        }
                        s.make(id, &dyed, &from)?
                    }
                    NewRecord::Clothing(t) => t.make(id, &from)?,
                    _ => continue,
                }
            }
        };
        palettes.push((id, bytes));
        for (id, bytes) in palettes {
            out.push(Made {
                id,
                bytes,
                version,
                clothing: r.item.is_clothing() || matches!(r.item, NewRecord::Dyed(_)),
            });
        }
    }
    for (id, at, first, version) in holding {
        let picture = match pictures.get(&first.raw()) {
            Some(p) => p.clone(),
            None => {
                let Some((bytes, _)) = (over.record)(first) else {
                    return Err(Error::source(
                        &at,
                        format!("image {:#010X} is not in the files", first.raw()),
                    ));
                };
                pictures::picture_of_image(era, first, &bytes)
                    .map_err(|e| Error::source(&at, format!("{:#010X}: {e}", first.raw())))?
            }
        };
        let bytes = pictures::texture_holding(era, id, &picture)
            .map_err(|e| Error::source(&at, format!("{:#010X}: {e}", id.raw())))?;
        out.push(Made {
            id,
            bytes,
            version,
            clothing: false,
        });
    }
    Ok(out)
}
