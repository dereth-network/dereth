//! The records a pack's rows describe, read: `[[render-surface]]`, `[[surface-texture]]`,
//! `[[surface]]`, `[[palette]]`, `[[palette-set]]`, `[[clothing]]`, `[[model]]` and `[[piece]]` of a
//! `records/*.toml`. [`RecordsFile`] is the whole file, with every kind of row one may hold; what the
//! rows of the other kinds say is for its readers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::model_import::worn::Body;
use dereth_gltf::Resources;
use dereth_pack::error::{Error, Loc};
use dereth_pack::provenance::{Provenance, Rows};
use dereth_primitives::DataId;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::Deserialize;
use toml::Spanned;

pub use dereth_land_edits::named::{id_of, parse_toml, record_ref, Located, RecordRef};

use crate::borrow::BorrowedRow;
pub use crate::clothing::{ClothingRow, PaletteRow, PaletteSetRow};
use crate::symbol::{self, Kind};

/// Where a new record goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A new id, numbered for the world: the record's full symbol.
    New(String),
    /// An id the base holds, written over.
    Replace(DataId),
}

/// A picture record's pixel format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    /// Four bytes a pixel, blue, green, red, alpha (`D3DFMT_A8R8G8B8`).
    A8R8G8B8,
    /// Three bytes a pixel, blue, green, red (`D3DFMT_R8G8B8`).
    R8G8B8,
}

impl PixelFormat {
    /// The format's id in the record.
    #[must_use]
    pub const fn id(self) -> u32 {
        match self {
            Self::A8R8G8B8 => 21,
            Self::R8G8B8 => 20,
        }
    }
}

/// A new record, as its source describes it.
#[derive(Clone, Debug, PartialEq)]
pub enum NewRecord {
    Geometry {
        target: Target,
        record: Box<crate::model_import::Record>,
    },
    RenderSurface {
        target: Target,
        /// The picture's path.
        picture: PathBuf,
        format: PixelFormat,
        category: u32,
    },
    /// A picture that dyes color.
    Dyed(Box<crate::dyes::NewPicture>),
    SurfaceTexture {
        target: Target,
        levels: Vec<RecordRef>,
        category: u32,
    },
    Surface {
        target: Target,
        surface_type: u32,
        texture: Option<RecordRef>,
        palette: Option<RecordRef>,
        color: Option<u32>,
        translucency: f32,
        luminosity: f32,
        diffuse: f32,
    },
    Palette(crate::clothing::NewPalette),
    PaletteSet(crate::clothing::NewPaletteSet),
    Clothing(Box<crate::clothing::NewClothing>),
}

impl NewRecord {
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self {
            Self::Geometry { record, .. } => record.kind(),
            Self::RenderSurface { .. } | Self::Dyed(_) => Kind::RenderSurface,
            Self::SurfaceTexture { .. } => Kind::SurfaceTexture,
            Self::Surface { .. } => Kind::Surface,
            Self::Palette(_) => Kind::Palette,
            Self::PaletteSet(_) => Kind::PaletteSet,
            Self::Clothing(_) => Kind::Clothing,
        }
    }

    #[must_use]
    pub fn target(&self) -> &Target {
        match self {
            Self::Geometry { target, .. }
            | Self::RenderSurface { target, .. }
            | Self::SurfaceTexture { target, .. }
            | Self::Surface { target, .. } => target,
            Self::Dyed(p) => &p.target,
            Self::Palette(p) => &p.target,
            Self::PaletteSet(s) => &s.target,
            Self::Clothing(c) => &c.target,
        }
    }

    /// The new records it makes, with their kinds: none for a change of a record of the files. The
    /// palettes a set in another color makes aren't known without the files.
    pub fn brings(&self) -> impl Iterator<Item = (Kind, &str)> {
        let new = match self.target() {
            Target::New(sym) => Some((self.kind(), sym.as_str())),
            Target::Replace(_) => None,
        };
        let own = match self {
            Self::Dyed(p) => p.own(),
            _ => None,
        };
        let own = own.map(|own| [(Kind::Palette, own), (Kind::PaletteSet, own)]);
        new.into_iter().chain(own.into_iter().flatten())
    }

    /// Whether it is a palette, a palette set or a clothing table: what an editing session can
    /// make again by itself, as no other kind of new record is made from one.
    #[must_use]
    pub fn is_clothing(&self) -> bool {
        matches!(
            self,
            Self::Palette(_) | Self::PaletteSet(_) | Self::Clothing(_)
        )
    }

    /// The record it starts as a copy of, or has the color schemes of, by its id: none for one made
    /// from nothing, and for a change of a record of the files, which starts as itself.
    #[must_use]
    pub fn like(&self) -> Option<DataId> {
        match self {
            Self::Palette(p) => Some(p.like),
            Self::PaletteSet(s) => match s.palettes {
                crate::clothing::Palettes::Dyed { like, .. } => Some(like),
                crate::clothing::Palettes::Listed(_) => None,
            },
            Self::Clothing(c) => c.like.or(c.dyes_like),
            _ => None,
        }
    }

    /// The records this one names, with the kind each must be.
    #[must_use]
    pub fn references(&self) -> Vec<(Kind, &RecordRef)> {
        match self {
            Self::Geometry { record, .. } => record.references(),
            Self::RenderSurface { .. } | Self::Dyed(_) => Vec::new(),
            Self::SurfaceTexture { levels, .. } => {
                levels.iter().map(|l| (Kind::RenderSurface, l)).collect()
            }
            Self::Surface {
                texture, palette, ..
            } => {
                let texture = texture.iter().map(|t| (Kind::SurfaceTexture, t));
                let palette = palette.iter().map(|p| (Kind::Palette, p));
                texture.chain(palette).collect()
            }
            Self::Palette(_) => Vec::new(),
            Self::PaletteSet(s) => match &s.palettes {
                crate::clothing::Palettes::Listed(all) => {
                    all.iter().map(|p| (Kind::Palette, p)).collect()
                }
                crate::clothing::Palettes::Dyed { .. } => Vec::new(),
            },
            Self::Clothing(c) => c.references(),
        }
    }
}

/// What a reader of records files makes of the rows that describe no record by themselves: an
/// Asheron's Call 2 dungeon kit, and the rows of the game's tables.
pub trait OtherRows {
    type Ac2Kit: DeserializeOwned;
    type Skill: DeserializeOwned;
    type Experience: DeserializeOwned;
    type Level: DeserializeOwned;
    type Spell: DeserializeOwned;
    type StarterArea: DeserializeOwned;
    type Heritage: DeserializeOwned;
    type HeritageSkill: DeserializeOwned;
    type HeritageTemplate: DeserializeOwned;
    type CreatureType: DeserializeOwned;
    type Contract: DeserializeOwned;
}

/// The other rows passed over: they are read elsewhere.
#[derive(Debug)]
pub enum PassedOver {}

impl OtherRows for PassedOver {
    type Ac2Kit = IgnoredAny;
    type Skill = IgnoredAny;
    type Experience = IgnoredAny;
    type Level = IgnoredAny;
    type Spell = IgnoredAny;
    type StarterArea = IgnoredAny;
    type Heritage = IgnoredAny;
    type HeritageSkill = IgnoredAny;
    type HeritageTemplate = IgnoredAny;
    type CreatureType = IgnoredAny;
    type Contract = IgnoredAny;
}

/// A records file (`records/*.toml`): every kind of row one may hold. All who read one read it as
/// this, so that a kind one of them knows is known to all.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, bound = "")]
pub struct RecordsFile<O: OtherRows> {
    #[serde(default)]
    pub piece: Vec<Spanned<PieceRow>>,
    #[serde(default)]
    pub model: Vec<Spanned<ModelRow>>,
    #[serde(default, rename = "render-surface")]
    pub render_surface: Vec<Spanned<RenderSurfaceRow>>,
    #[serde(default, rename = "surface-texture")]
    pub surface_texture: Vec<Spanned<SurfaceTextureRow>>,
    #[serde(default)]
    pub surface: Vec<Spanned<SurfaceRow>>,
    #[serde(default)]
    pub palette: Vec<Spanned<PaletteRow>>,
    #[serde(default, rename = "palette-set")]
    pub palette_set: Vec<Spanned<PaletteSetRow>>,
    #[serde(default)]
    pub clothing: Vec<Spanned<ClothingRow>>,
    #[serde(default)]
    pub borrowed: Vec<Spanned<BorrowedRow>>,
    #[serde(default, rename = "ac2-kit")]
    pub ac2_kit: Vec<Spanned<O::Ac2Kit>>,
    #[serde(default)]
    pub skill: Vec<Spanned<O::Skill>>,
    #[serde(default)]
    pub experience: Vec<Spanned<O::Experience>>,
    #[serde(default)]
    pub level: Vec<Spanned<O::Level>>,
    #[serde(default)]
    pub spell: Vec<Spanned<O::Spell>>,
    #[serde(default, rename = "starter-area")]
    pub starter_area: Vec<Spanned<O::StarterArea>>,
    #[serde(default)]
    pub heritage: Vec<Spanned<O::Heritage>>,
    #[serde(default, rename = "heritage-skill")]
    pub heritage_skill: Vec<Spanned<O::HeritageSkill>>,
    #[serde(default, rename = "heritage-template")]
    pub heritage_template: Vec<Spanned<O::HeritageTemplate>>,
    #[serde(default, rename = "creature-type")]
    pub creature_type: Vec<Spanned<O::CreatureType>>,
    #[serde(default)]
    pub contract: Vec<Spanned<O::Contract>>,
}

impl<O: OtherRows> RecordsFile<O> {
    /// Its rows of the client's records.
    #[must_use]
    pub fn rows(&self) -> RecordRows<'_> {
        RecordRows {
            piece: &self.piece,
            model: &self.model,
            render_surface: &self.render_surface,
            surface_texture: &self.surface_texture,
            surface: &self.surface,
            palette: &self.palette,
            palette_set: &self.palette_set,
            clothing: &self.clothing,
        }
    }
}

/// A records file's rows of the client's records, by kind.
#[derive(Clone, Copy, Debug, Default)]
pub struct RecordRows<'a> {
    pub piece: &'a [Spanned<PieceRow>],
    pub model: &'a [Spanned<ModelRow>],
    pub render_surface: &'a [Spanned<RenderSurfaceRow>],
    pub surface_texture: &'a [Spanned<SurfaceTextureRow>],
    pub surface: &'a [Spanned<SurfaceRow>],
    pub palette: &'a [Spanned<PaletteRow>],
    pub palette_set: &'a [Spanned<PaletteSetRow>],
    pub clothing: &'a [Spanned<ClothingRow>],
}

impl RecordRows<'_> {
    /// Whether there is no row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.piece.is_empty()
            && self.model.is_empty()
            && self.render_surface.is_empty()
            && self.surface_texture.is_empty()
            && self.surface.is_empty()
            && self.palette.is_empty()
            && self.palette_set.is_empty()
            && self.clothing.is_empty()
    }
}

/// A row as a pack writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PieceRow {
    name: String,
    file: String,
    /// What people call it: nothing that is made has it.
    pub title: Option<String>,
    /// Where the row came from; left out, a person wrote it.
    #[serde(default)]
    prov: Option<Provenance>,
}

/// A row as a pack writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRow {
    name: String,
    replace: Option<u32>,
    file: String,
    /// The picture that is white where a dye colors the material's.
    dye: Option<String>,
    #[serde(default)]
    collision: crate::model_import::Collision,
    #[serde(default)]
    distances: Vec<f32>,
    /// The body it is made for: a setup of the files, or another model.
    body: Option<toml::Value>,
    /// The part of the body a node is for, by the node's name.
    #[serde(default)]
    parts: BTreeMap<String, u32>,
    /// The node of a model made for a body that is all of it as it lies on the ground.
    ground: Option<String>,
    /// What people call it: nothing that is made has it.
    pub title: Option<String>,
    /// Where the row came from; left out, a person wrote it.
    #[serde(default)]
    prov: Option<Provenance>,
}

/// A row as a pack writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderSurfaceRow {
    name: Option<String>,
    replace: Option<i64>,
    picture: String,
    /// The picture that is white where a dye colors this one.
    dye: Option<String>,
    format: Option<String>,
    category: Option<u32>,
    /// What people call it: nothing that is made has it.
    pub title: Option<String>,
    /// Where the row came from; left out, a person wrote it.
    #[serde(default)]
    prov: Option<Provenance>,
}

/// A row as a pack writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceTextureRow {
    name: Option<String>,
    replace: Option<i64>,
    levels: Vec<toml::Value>,
    category: Option<u32>,
    /// What people call it: nothing that is made has it.
    pub title: Option<String>,
    /// Where the row came from; left out, a person wrote it.
    #[serde(default)]
    prov: Option<Provenance>,
}

/// A row as a pack writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceRow {
    name: Option<String>,
    replace: Option<i64>,
    #[serde(rename = "type")]
    surface_type: Option<u32>,
    texture: Option<toml::Value>,
    palette: Option<toml::Value>,
    color: Option<i64>,
    translucency: Option<f32>,
    luminosity: Option<f32>,
    diffuse: Option<f32>,
    /// What people call it: nothing that is made has it.
    pub title: Option<String>,
    /// Where the row came from; left out, a person wrote it.
    #[serde(default)]
    prov: Option<Provenance>,
}

/// Where a row's record goes: a new one by its name, or over the one it replaces.
///
/// # Errors
/// Both or neither given, or a name that isn't one.
pub fn target(
    at: &Loc,
    pack: &str,
    name: Option<&str>,
    replace: Option<i64>,
) -> Result<Target, Error> {
    match (name, replace) {
        (Some(n), None) => symbol::qualify(pack, n)
            .map(Target::New)
            .map_err(|why| Error::source(at, why)),
        (None, Some(id)) => Ok(Target::Replace(id_of(at, id, "replace")?)),
        _ => Err(Error::source(
            at,
            "a new record has a name or a replace, and not both",
        )),
    }
}

/// The file of the pack in `dir` that a row names.
fn own_file(dir: &Path, at: &Loc, name: &str) -> Result<PathBuf, Error> {
    if dereth_pack::symbol::leads_out(name) {
        let why = format!("{name} isn't in the pack: copy the file there, and name it from there");
        return Err(Error::source(at, why));
    }
    Ok(dir.join(name))
}

/// The clothing of a records file, each with where it starts; where each came from is noted in
/// `rows`.
///
/// # Errors
/// A row that can't be read.
pub fn read_clothing(
    file: &RecordRows<'_>,
    pack: &str,
    (path, text): (&Path, &str),
    rows: &mut Rows,
) -> Result<Vec<(usize, Located<NewRecord>)>, Error> {
    let mut out = Vec::new();
    let loc = |start: usize| Loc::at(path, text, start);
    let mut add = |start: usize, prov: Option<&Provenance>, item: NewRecord| {
        let at = loc(start);
        rows.note(&at, prov);
        out.push((start, Located { at, item }));
    };
    for row in file.palette {
        let (start, r) = (row.span().start, row.get_ref());
        add(start, r.prov.as_ref(), r.read(&loc(start), pack)?);
    }
    for row in file.palette_set {
        let (start, r) = (row.span().start, row.get_ref());
        add(start, r.prov.as_ref(), r.read(&loc(start), pack)?);
    }
    for row in file.clothing {
        let (start, r) = (row.span().start, row.get_ref());
        add(start, r.prov.as_ref(), r.read(&loc(start), pack, &loc)?);
    }
    Ok(out)
}

/// The records of the rows `file` of pack `pack`, whose folder is `dir`, its scenes read from
/// `files`, each with where it starts
/// in the file (its path and its text); where each came from is noted in `rows`.
///
/// # Errors
/// A row that can't be read, or a model or piece its file doesn't make.
pub fn read(
    file: &RecordRows<'_>,
    pack: &str,
    (dir, files): (&Path, &dyn Resources),
    (path, text): (&Path, &str),
    rows: &mut Rows,
) -> Result<Vec<(usize, Located<NewRecord>)>, Error> {
    let mut out: Vec<(usize, Located<NewRecord>)> = Vec::new();
    let loc = |start: usize| Loc::at(path, text, start);
    for row in file.piece {
        let at = loc(row.span().start);
        rows.note(&at, row.get_ref().prov.as_ref());
        let r = row.get_ref();
        let name = symbol::qualify(pack, &r.name).map_err(|s| Error::source(&at, s))?;
        for record in crate::model_import::piece::records(
            files,
            dir,
            &own_file(dir, &at, &r.file)?,
            &at,
            &name,
        )? {
            out.push((row.span().start, record));
        }
    }
    for row in file.model {
        let at = loc(row.span().start);
        rows.note(&at, row.get_ref().prov.as_ref());
        let r = row.get_ref();
        let name = symbol::qualify(pack, &r.name).map_err(|s| Error::source(&at, s))?;
        let setup = (r.body.as_ref().map(|b| record_ref(&at, pack, b))).transpose()?;
        let body = match &setup {
            Some(RecordRef::Id(other)) if other.raw() >> 24 != 0x02 => {
                let why = format!("the body {:#010X} is not a setup, 0x02xxxxxx", other.raw());
                return Err(Error::source(&at, why));
            }
            Some(setup) => Some(Body {
                setup,
                parts: &r.parts,
                ground: r.ground.as_deref(),
            }),
            None if !r.parts.is_empty() => {
                return Err(Error::source(&at, "parts are a body's: give it with body"))
            }
            None if r.ground.is_some() => {
                let why = "ground is for a model made for a body: give it with body";
                return Err(Error::source(&at, why));
            }
            None => None,
        };
        let mut records = crate::model_import::records(
            files,
            dir,
            &own_file(dir, &at, &r.file)?,
            &at,
            &name,
            r.replace.map(DataId),
            r.collision,
            &r.distances,
            body,
        )?;
        if let Some(dye) = &r.dye {
            records = crate::dyes::of_model(records, &at, &name, own_file(dir, &at, dye)?)?;
        }
        out.extend(records.into_iter().map(|record| (row.span().start, record)));
    }
    for row in file.render_surface {
        let at = loc(row.span().start);
        rows.note(&at, row.get_ref().prov.as_ref());
        let r = row.get_ref();
        if let Some(dye) = &r.dye {
            let item = crate::dyes::NewPicture::read(
                &at,
                target(&at, pack, r.name.as_deref(), r.replace)?,
                (own_file(dir, &at, &r.picture)?, own_file(dir, &at, dye)?),
                r.format.as_deref(),
                r.category.unwrap_or(4),
            )?;
            let item = NewRecord::Dyed(Box::new(item));
            out.push((row.span().start, Located { at, item }));
            continue;
        }
        let format = match r.format.as_deref() {
            None | Some("a8r8g8b8") => PixelFormat::A8R8G8B8,
            Some("r8g8b8") => PixelFormat::R8G8B8,
            Some(other) => {
                return Err(Error::source(
                    &at,
                    format!("{other:?} is not a format: a8r8g8b8 or r8g8b8"),
                ))
            }
        };
        let item = NewRecord::RenderSurface {
            target: target(&at, pack, r.name.as_deref(), r.replace)?,
            picture: own_file(dir, &at, &r.picture)?,
            format,
            category: r.category.unwrap_or(4),
        };
        out.push((row.span().start, Located { at, item }));
    }
    for row in file.surface_texture {
        let at = loc(row.span().start);
        rows.note(&at, row.get_ref().prov.as_ref());
        let r = row.get_ref();
        if r.levels.is_empty() {
            return Err(Error::source(
                &at,
                "a surface texture has at least one level",
            ));
        }
        let levels = r
            .levels
            .iter()
            .map(|v| record_ref(&at, pack, v))
            .collect::<Result<_, _>>()?;
        let item = NewRecord::SurfaceTexture {
            target: target(&at, pack, r.name.as_deref(), r.replace)?,
            levels,
            category: r.category.unwrap_or(0),
        };
        out.push((row.span().start, Located { at, item }));
    }
    for row in file.surface {
        let at = loc(row.span().start);
        rows.note(&at, row.get_ref().prov.as_ref());
        let r = row.get_ref();
        let surface_type = r.surface_type.unwrap_or(2);
        let textured = surface_type & 6 != 0;
        let texture = r
            .texture
            .as_ref()
            .map(|v| record_ref(&at, pack, v))
            .transpose()?;
        let palette = r
            .palette
            .as_ref()
            .map(|v| record_ref(&at, pack, v))
            .transpose()?;
        if textured != texture.is_some() {
            return Err(Error::source(
                &at,
                "a surface whose type lays a texture (bits 2 or 4) names its texture, and one that \
                 does not names none",
            ));
        }
        if !textured && palette.is_some() {
            return Err(Error::source(&at, "a colour surface has no palette"));
        }
        let color = r
            .color
            .map(|c| u32::try_from(c).map_err(|_| Error::source(&at, "a colour is 0xAARRGGBB")))
            .transpose()?;
        let item = NewRecord::Surface {
            target: target(&at, pack, r.name.as_deref(), r.replace)?,
            surface_type,
            texture,
            palette,
            color: if textured {
                None
            } else {
                Some(color.unwrap_or(0))
            },
            translucency: r.translucency.unwrap_or(0.0),
            luminosity: r.luminosity.unwrap_or(0.0),
            diffuse: r.diffuse.unwrap_or(1.0),
        };
        out.push((row.span().start, Located { at, item }));
    }
    out.extend(read_clothing(file, pack, (path, text), rows)?);
    Ok(out)
}
