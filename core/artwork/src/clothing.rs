//! New clothing tables, and the colors they give: a pack's `[[clothing]]`, `[[palette]]` and
//! `[[palette-set]]` rows, and the records they become.
//!
//! ```toml
//! [[palette]]                  # a palette's colors, in another color
//! name = "azure"
//! like = 0x04000BF8
//! tint = 0x3060C0
//!
//! [[palette-set]]              # the palettes a shade chooses from, from 0 to 1
//! name = "azure"
//! palettes = ["azure"]
//!
//! [[palette-set]]              # or each of another set's, in another color
//! name = "azure-shades"
//! like = 0x0F000123
//! tint = 0x3060C0
//!
//! [[clothing]]
//! name = "azure-mail"
//! like = 0x10000001            # it starts as a copy of this one
//!
//! [[clothing.scheme]]          # a color scheme
//! scheme = 93
//! colors = [{ set = "azure", ranges = [[0, 2048]] }]
//!
//! [[clothing.body]]            # what it puts on one body
//! setup = 0x02000001
//! parts = [{ part = 9, model = 0x01000ABC, textures = [[0x05000001, 0x05000002]] }]
//! ```
//!
//! A row changes only what it names: the rest of the table it is like stays. A table is made when
//! the world is built, over the files as the world has them, so nothing of theirs is in the pack.

use std::collections::BTreeMap;

use dereth_assets::material::RETAIL_PALETTE_ENTRIES;
use dereth_assets::motion::{
    ClothingTable, ObjectEffect, PaletteEffect, PaletteRange, PaletteTemplate, TextureEffect,
};
use dereth_assets::{Decode, Palette, PaletteSet};
use dereth_pack::provenance::Provenance;
use dereth_primitives::num::to_i32;
use dereth_primitives::{DataId, EraId};
use serde::Deserialize;
use toml::Spanned;

use crate::records::{record_ref, target, NewRecord, RecordRef, Target};
use crate::symbol::Kind;
use dereth_pack::error::{Error, Loc};

/// How many buckets the files give a table's bodies and its color schemes.
const BODY_BUCKETS: u32 = 8;
const SCHEME_BUCKETS: u32 = 32;

/// A range starts and ends at a multiple of this: a server sends it divided by it.
const RANGE_STEP: u32 = 8;

/// A palette: another's colors, tinted and made lighter or darker.
#[derive(Clone, Debug, PartialEq)]
pub struct NewPalette {
    pub target: Target,
    pub like: DataId,
    /// The hue and saturation every color takes, keeping how light it is: `0xRRGGBB`.
    pub tint: Option<u32>,
    /// What every color's brightness is multiplied by.
    pub brightness: f32,
}

/// The palettes a shade chooses from, the first at shade 0 and the last at 1.
#[derive(Clone, Debug, PartialEq)]
pub struct NewPaletteSet {
    pub target: Target,
    pub palettes: Palettes,
}

/// What a palette set holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Palettes {
    /// These.
    Listed(Vec<RecordRef>),
    /// Those of the set `like`, each made again in another color ([`NewPalette`]).
    Dyed {
        like: DataId,
        tint: Option<u32>,
        brightness: f32,
    },
}

/// A clothing table: another's, or nothing, and what is changed in it.
#[derive(Clone, Debug, PartialEq)]
pub struct NewClothing {
    pub target: Target,
    /// The table it starts as; one that replaces another starts as that one.
    pub like: Option<DataId>,
    /// The table whose color schemes it has, without their icons; its own change them.
    pub dyes_like: Option<DataId>,
    pub bodies: Vec<Body>,
    pub schemes: Vec<Scheme>,
}

/// What a table puts on the body `setup`.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub setup: RecordRef,
    /// The body of the same table whose parts it starts with, in place of its own.
    pub like: Option<DataId>,
    /// The table dresses this body no more.
    pub remove: bool,
    pub parts: Vec<Part>,
}

/// What a table does to one part of a body.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub part: u32,
    /// The mesh it puts there; none when the row leaves the part's own.
    pub model: Option<RecordRef>,
    /// The textures it lays in the place of others, all of them; none when the row leaves them.
    pub textures: Option<Vec<(RecordRef, RecordRef)>>,
    pub remove: bool,
}

/// A color scheme, by the number a server calls it by.
#[derive(Clone, Debug, PartialEq)]
pub struct Scheme {
    pub scheme: u32,
    /// The scheme of the same table it starts as, in place of its own.
    pub like: Option<u32>,
    pub remove: bool,
    /// What an item in these colors has as its icon; id 0 is none of its own.
    pub icon: Option<RecordRef>,
    /// The palettes it colors with and which entries each gives, all of them; none when the row
    /// leaves them.
    pub colors: Option<Vec<Colors>>,
}

/// The entries of the palette that a set gives: each range where it starts and how long it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub set: RecordRef,
    pub ranges: Vec<(u32, u32)>,
}

// The rows as a pack writes them.

/// A row as a pack writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaletteRow {
    name: Option<String>,
    replace: Option<i64>,
    like: Option<i64>,
    tint: Option<i64>,
    brightness: Option<f32>,
    /// What people call it: nothing that is made has it.
    pub title: Option<String>,
    /// Where the row came from; left out, a person wrote it.
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// A row as a pack writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaletteSetRow {
    name: Option<String>,
    replace: Option<i64>,
    palettes: Option<Vec<toml::Value>>,
    like: Option<i64>,
    tint: Option<i64>,
    brightness: Option<f32>,
    /// What people call it: nothing that is made has it.
    pub title: Option<String>,
    /// Where the row came from; left out, a person wrote it.
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// A row as a pack writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClothingRow {
    name: Option<String>,
    replace: Option<i64>,
    like: Option<i64>,
    dyes_like: Option<i64>,
    #[serde(default)]
    body: Vec<Spanned<BodyRow>>,
    #[serde(default)]
    scheme: Vec<Spanned<SchemeRow>>,
    /// What people call it: nothing that is made has it.
    pub title: Option<String>,
    /// Where the row came from; left out, a person wrote it.
    #[serde(default)]
    pub prov: Option<Provenance>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BodyRow {
    setup: toml::Value,
    like: Option<i64>,
    #[serde(default)]
    remove: bool,
    #[serde(default)]
    parts: Vec<PartRow>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PartRow {
    part: u32,
    model: Option<toml::Value>,
    /// The node of `model`, a model made for a body, that is meant.
    node: Option<String>,
    textures: Option<Vec<[toml::Value; 2]>>,
    #[serde(default)]
    remove: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SchemeRow {
    scheme: u32,
    like: Option<u32>,
    #[serde(default)]
    remove: bool,
    icon: Option<toml::Value>,
    colors: Option<Vec<ColorsRow>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColorsRow {
    set: toml::Value,
    ranges: Option<Vec<[u32; 2]>>,
}

/// The id `v`, which names a record of the files of `kind`.
fn id(at: &Loc, v: i64, kind: Kind) -> Result<DataId, Error> {
    let of = |n: u32| kind.span().is_some_and(|(lo, _)| lo >> 24 == n >> 24);
    match u32::try_from(v) {
        Ok(n) if of(n) => Ok(DataId(n)),
        _ => Err(Error::source(at, format!("{v:#010X} is not a {kind}"))),
    }
}

/// [`id`] for a row that may name a pack's own record.
fn named(at: &Loc, pack: &str, v: &toml::Value, kind: Kind) -> Result<RecordRef, Error> {
    if let toml::Value::Integer(n) = v {
        return id(at, *n, kind).map(RecordRef::Id);
    }
    record_ref(at, pack, v)
}

/// A row's tint and brightness.
fn dye(at: &Loc, tint: Option<i64>, brightness: Option<f32>) -> Result<(Option<u32>, f32), Error> {
    let tint = match tint.map(u32::try_from) {
        None => None,
        Some(Ok(c)) if c <= 0x00FF_FFFF => Some(c),
        Some(_) => return Err(Error::source(at, "a tint is 0xRRGGBB")),
    };
    let brightness = brightness.unwrap_or(1.0);
    if !(0.0..=8.0).contains(&brightness) {
        return Err(Error::source(at, "a brightness is from 0 to 8"));
    }
    Ok((tint, brightness))
}

impl PaletteRow {
    pub fn read(&self, at: &Loc, pack: &str) -> Result<NewRecord, Error> {
        let target = target(at, pack, self.name.as_deref(), self.replace)?;
        let like = match (self.like, &target) {
            (Some(n), _) => id(at, n, Kind::Palette)?,
            (None, Target::Replace(own)) => *own,
            (None, Target::New(_)) => {
                let why = "a new palette is like one the files hold (like = 0x04001234)";
                return Err(Error::source(at, why));
            }
        };
        let (tint, brightness) = dye(at, self.tint, self.brightness)?;
        Ok(NewRecord::Palette(NewPalette {
            target,
            like,
            tint,
            brightness,
        }))
    }
}

impl PaletteSetRow {
    pub fn read(&self, at: &Loc, pack: &str) -> Result<NewRecord, Error> {
        let (tint, brightness) = dye(at, self.tint, self.brightness)?;
        let palettes = match (&self.palettes, self.like) {
            (Some(all), None) if !all.is_empty() => {
                if self.tint.is_some() || self.brightness.is_some() {
                    let why =
                        "a tint and a brightness go with like: listed palettes have their own";
                    return Err(Error::source(at, why));
                }
                let all = all.iter().map(|v| named(at, pack, v, Kind::Palette));
                Palettes::Listed(all.collect::<Result<_, _>>()?)
            }
            (None, Some(like)) => Palettes::Dyed {
                like: id(at, like, Kind::PaletteSet)?,
                tint,
                brightness,
            },
            (Some(_), Some(_)) => {
                let why = "a palette set lists its palettes or is like another, not both";
                return Err(Error::source(at, why));
            }
            _ => return Err(Error::source(at, "a palette set has at least one palette")),
        };
        Ok(NewRecord::PaletteSet(NewPaletteSet {
            target: target(at, pack, self.name.as_deref(), self.replace)?,
            palettes,
        }))
    }
}

impl ClothingRow {
    pub fn read(
        &self,
        at: &Loc,
        pack: &str,
        loc: &dyn Fn(usize) -> Loc,
    ) -> Result<NewRecord, Error> {
        let mut out = NewClothing {
            target: target(at, pack, self.name.as_deref(), self.replace)?,
            like: self.like.map(|n| id(at, n, Kind::Clothing)).transpose()?,
            dyes_like: self
                .dyes_like
                .map(|n| id(at, n, Kind::Clothing))
                .transpose()?,
            bodies: Vec::new(),
            schemes: Vec::new(),
        };
        if out.dyes_like.is_some()
            && (out.like.is_some() || matches!(out.target, Target::Replace(_)))
        {
            let why = "dyes_like is for a table that starts as nothing: one that is like another, \
                       or replaces one, has that one's color schemes";
            return Err(Error::source(at, why));
        }
        for row in &self.body {
            let at = &loc(row.span().start);
            let body = row.get_ref().read(at, pack)?;
            if out.bodies.iter().any(|b| b.setup == body.setup) {
                return Err(Error::source(at, "the table says this body twice"));
            }
            out.bodies.push(body);
        }
        for row in &self.scheme {
            let at = &loc(row.span().start);
            let scheme = row.get_ref().read(at, pack)?;
            if out.schemes.iter().any(|s| s.scheme == scheme.scheme) {
                let why = format!("the table says color scheme {} twice", scheme.scheme);
                return Err(Error::source(at, why));
            }
            out.schemes.push(scheme);
        }
        Ok(NewRecord::Clothing(Box::new(out)))
    }
}

impl PartRow {
    /// The mesh it puts in the part's place.
    fn model(&self, at: &Loc, pack: &str) -> Result<Option<RecordRef>, Error> {
        match (&self.model, &self.node) {
            (Some(toml::Value::String(model)), Some(node)) => {
                let mesh = crate::model_import::node_model(model, node);
                let mesh = mesh.map_err(|why| Error::source(at, why))?;
                named(at, pack, &toml::Value::String(mesh), Kind::GfxObj).map(Some)
            }
            (_, Some(node)) => {
                let why = format!("the node {node:?} is of which model? Give its name as model");
                Err(Error::source(at, why))
            }
            (Some(model), None) => named(at, pack, model, Kind::GfxObj).map(Some),
            (None, None) => Ok(None),
        }
    }
}

impl BodyRow {
    fn read(&self, at: &Loc, pack: &str) -> Result<Body, Error> {
        let mut parts: Vec<Part> = Vec::new();
        for p in &self.parts {
            if parts.iter().any(|q| q.part == p.part) {
                return Err(Error::source(at, format!("part {} is said twice", p.part)));
            }
            let texture = |v: &toml::Value| named(at, pack, v, Kind::SurfaceTexture);
            let textures = p.textures.as_ref().map(|all| {
                all.iter()
                    .map(|[old, new]| Ok((texture(old)?, texture(new)?)))
                    .collect::<Result<Vec<_>, Error>>()
            });
            parts.push(Part {
                part: p.part,
                model: p.model(at, pack)?,
                textures: textures.transpose()?,
                remove: p.remove,
            });
        }
        Ok(Body {
            setup: named(at, pack, &self.setup, Kind::Setup)?,
            like: self.like.map(|n| id(at, n, Kind::Setup)).transpose()?,
            remove: self.remove,
            parts,
        })
    }
}

impl SchemeRow {
    fn read(&self, at: &Loc, pack: &str) -> Result<Scheme, Error> {
        if self.scheme == 0 {
            let why = "color scheme 0 is no color scheme: the clothing as its models have it";
            return Err(Error::source(at, why));
        }
        let colors = self.colors.as_ref().map(|all| {
            all.iter()
                .map(|c| {
                    let whole = || vec![[0, RETAIL_PALETTE_ENTRIES]];
                    let ranges = c.ranges.clone().unwrap_or_else(whole);
                    for [start, long] in &ranges {
                        let end = start.checked_add(*long);
                        let fits = end.is_some_and(|e| e <= RETAIL_PALETTE_ENTRIES);
                        if *long == 0
                            || !fits
                            || [start, long].iter().any(|n| **n % RANGE_STEP != 0)
                        {
                            let why = format!(
                                "a range is where it starts and how long it is, in multiples of \
                                 {RANGE_STEP} up to {RETAIL_PALETTE_ENTRIES}, not [{start}, {long}]"
                            );
                            return Err(Error::source(at, why));
                        }
                    }
                    Ok(Colors {
                        set: named(at, pack, &c.set, Kind::PaletteSet)?,
                        ranges: ranges.iter().map(|[start, long]| (*start, *long)).collect(),
                    })
                })
                .collect::<Result<Vec<_>, Error>>()
        });
        let icon = self.icon.as_ref().map(|v| match v {
            toml::Value::Integer(0) => Ok(RecordRef::Id(DataId(0))),
            v => named(at, pack, v, Kind::RenderSurface),
        });
        Ok(Scheme {
            scheme: self.scheme,
            like: self.like,
            remove: self.remove,
            icon: icon.transpose()?,
            colors: colors.transpose()?,
        })
    }
}

impl NewClothing {
    /// It without the bodies that the files it is made over don't hold, `is_there` says which: a
    /// month from before a body was in the game has nobody to dress in it. One that the table it
    /// starts as dresses stays. `None` when that is all of it, or when none is left and it is wrong.
    pub(crate) fn of_month(
        &self,
        era: EraId,
        record: &dyn Fn(DataId) -> Option<Vec<u8>>,
        is_there: &dyn Fn(DataId) -> bool,
    ) -> Option<Self> {
        let gone = |b: &Body| matches!(b.setup, RecordRef::Id(id) if !is_there(id));
        if !self.bodies.iter().any(gone) {
            return None;
        }
        let table = self.starts_as().and_then(|like| {
            let bytes = record(like)?;
            ClothingTable::decode_payload_for(era, like, &bytes).ok()
        });
        let dressed = |b: &Body| match (&table, &b.setup) {
            (Some(t), RecordRef::Id(id)) => t.clothing_bases.contains_key(id),
            _ => false,
        };
        let mut out = self.clone();
        out.bodies.retain(|b| !gone(b) || dressed(b));
        (!out.bodies.is_empty()).then_some(out)
    }

    /// The table it starts as.
    fn starts_as(&self) -> Option<DataId> {
        self.like.or(match &self.target {
            Target::Replace(own) => Some(*own),
            Target::New(_) => None,
        })
    }

    /// The records it names, with the kind each must be.
    pub fn references(&self) -> Vec<(Kind, &RecordRef)> {
        let mut out = Vec::new();
        for b in &self.bodies {
            out.push((Kind::Setup, &b.setup));
            for p in &b.parts {
                out.extend(p.model.iter().map(|m| (Kind::GfxObj, m)));
                for (old, new) in p.textures.iter().flatten() {
                    out.extend([(Kind::SurfaceTexture, old), (Kind::SurfaceTexture, new)]);
                }
            }
        }
        for c in self.schemes.iter().flat_map(|s| s.colors.iter().flatten()) {
            out.push((Kind::PaletteSet, &c.set));
        }
        let icons = self.schemes.iter().filter_map(|s| s.icon.as_ref());
        out.extend(icons.map(|icon| (Kind::RenderSurface, icon)));
        out
    }
}

/// What the records are made from: a record of the files as the world has them, and the id a name
/// stands for.
pub(crate) struct Files<'a> {
    pub at: &'a Loc,
    pub era: EraId,
    pub record: &'a dyn Fn(DataId) -> Option<Vec<u8>>,
    pub resolve: &'a dyn Fn(Kind, &RecordRef) -> Result<DataId, Error>,
}

impl Files<'_> {
    fn read<T: Decode>(&self, id: DataId) -> Result<T, Error> {
        let bytes = (self.record)(id).ok_or_else(|| self.no(id))?;
        T::decode_payload_for(self.era, id, &bytes)
            .map_err(|e| Error::source(self.at, format!("{:#010X} does not read: {e}", id.raw())))
    }

    fn no(&self, id: DataId) -> Error {
        let why = format!("{:#010X} is not in the files", id.raw());
        Error::source(self.at, why)
    }

    /// The id `r` stands for, which the files hold when it is one of theirs.
    fn id(&self, kind: Kind, r: &RecordRef) -> Result<DataId, Error> {
        let id = (self.resolve)(kind, r)?;
        match r {
            RecordRef::Id(_) if (self.record)(id).is_none() => Err(self.no(id)),
            _ => Ok(id),
        }
    }
}

impl NewPalette {
    pub(crate) fn make(&self, id: DataId, from: &Files<'_>) -> Result<Vec<u8>, Error> {
        let like: Palette = from.read(self.like)?;
        let colors = like.colors_argb.iter();
        let colors = colors.map(|c| recolored(*c, self.tint, self.brightness));
        let palette = Palette {
            id,
            colors_argb: colors.collect(),
        };
        Ok(palette.encode())
    }
}

impl NewPaletteSet {
    /// The symbols of the palettes it makes with it, and what each is made as: none for a set that
    /// lists its palettes. They are named after it, as no row can name one: `pack:azure.1`.
    pub(crate) fn dyed(&self, from: &Files<'_>) -> Result<Vec<(String, NewPalette)>, Error> {
        let Palettes::Dyed {
            like,
            tint,
            brightness,
        } = &self.palettes
        else {
            return Ok(Vec::new());
        };
        let own = match &self.target {
            Target::New(sym) => sym.clone(),
            Target::Replace(id) => format!("replaced:{:08x}", id.raw()),
        };
        let set: PaletteSet = from.read(*like)?;
        // A set may hold a palette more than once.
        let mut all: Vec<DataId> = Vec::new();
        for p in set.palette_ids {
            if !all.contains(&p) {
                all.push(p);
            }
        }
        let made = all.into_iter().zip(1..).map(|(like, n): (DataId, u32)| {
            let sym = format!("{own}.{n}");
            let palette = NewPalette {
                target: Target::New(sym.clone()),
                like,
                tint: *tint,
                brightness: *brightness,
            };
            (sym, palette)
        });
        Ok(made.collect())
    }

    /// The set, `dyed` what [`Self::dyed`] gives.
    pub(crate) fn make(
        &self,
        id: DataId,
        dyed: &[(String, NewPalette)],
        from: &Files<'_>,
    ) -> Result<Vec<u8>, Error> {
        let palette_ids = match &self.palettes {
            Palettes::Listed(all) => {
                let ids = all.iter().map(|p| from.id(Kind::Palette, p));
                ids.collect::<Result<_, _>>()?
            }
            Palettes::Dyed { like, .. } => {
                let set: PaletteSet = from.read(*like)?;
                let of = |p: &DataId| {
                    let (sym, _) = dyed.iter().find(|(_, d)| d.like == *p)?;
                    let sym = RecordRef::Symbol(sym.clone());
                    Some((from.resolve)(Kind::Palette, &sym))
                };
                set.palette_ids
                    .iter()
                    .filter_map(of)
                    .collect::<Result<_, _>>()?
            }
        };
        Ok(PaletteSet { id, palette_ids }.encode())
    }
}

impl NewClothing {
    pub(crate) fn make(&self, id: DataId, from: &Files<'_>) -> Result<Vec<u8>, Error> {
        let mut t = match self.starts_as() {
            Some(like) => from.read(like)?,
            None => ClothingTable {
                id,
                clothing_base_buckets: BODY_BUCKETS,
                clothing_bases: BTreeMap::new(),
                palette_template_buckets: SCHEME_BUCKETS,
                palette_templates: BTreeMap::new(),
            },
        };
        t.id = id;
        if let Some(other) = self.dyes_like {
            let other: ClothingTable = from.read(other)?;
            t.palette_templates = other.palette_templates;
            // Scheme 0 is a table's own colors, whichever they are.
            t.palette_templates.remove(&0);
            for s in t.palette_templates.values_mut() {
                s.icon = DataId(0);
            }
        }
        let was = t.clone();
        let no = |what: String| Error::source(from.at, what);
        for b in &self.bodies {
            // Tables of the files dress bodies the files don't hold: those may be named too.
            let setup = (from.resolve)(Kind::Setup, &b.setup)?;
            if !t.clothing_bases.contains_key(&setup) {
                from.id(Kind::Setup, &b.setup)?;
            }
            if b.remove {
                if t.clothing_bases.remove(&setup).is_none() {
                    let why = format!("it doesn't dress body {:#010X} anyway", setup.raw());
                    return Err(no(why));
                }
                continue;
            }
            let mut effects = match b.like {
                Some(other) => (was.clothing_bases.get(&other).cloned()).ok_or_else(|| {
                    no(format!(
                        "it dresses no body {:#010X} to be like",
                        other.raw()
                    ))
                })?,
                None => t.clothing_bases.get(&setup).cloned().unwrap_or_default(),
            };
            for p in &b.parts {
                p.put(&mut effects, from)?;
            }
            t.clothing_bases.insert(setup, effects);
        }
        for s in &self.schemes {
            if s.remove {
                if t.palette_templates.remove(&s.scheme).is_none() {
                    return Err(no(format!("it has no color scheme {} anyway", s.scheme)));
                }
                continue;
            }
            let mut scheme = match s.like {
                Some(other) => (was.palette_templates.get(&other).cloned())
                    .ok_or_else(|| no(format!("it has no color scheme {other} to be like")))?,
                None => match t.palette_templates.get(&s.scheme) {
                    Some(own) => own.clone(),
                    None => PaletteTemplate {
                        icon: DataId(0),
                        subpalette_effects: Vec::new(),
                    },
                },
            };
            if let Some(icon) = &s.icon {
                scheme.icon = match icon {
                    RecordRef::Id(none @ DataId(0)) => *none,
                    icon => from.id(Kind::RenderSurface, icon)?,
                };
            }
            if let Some(colors) = &s.colors {
                scheme.subpalette_effects = colors
                    .iter()
                    .map(|c| {
                        Ok(PaletteEffect {
                            ranges: c
                                .ranges
                                .iter()
                                .map(|&(offset, length)| PaletteRange { offset, length })
                                .collect(),
                            palette_set: from.id(Kind::PaletteSet, &c.set)?,
                        })
                    })
                    .collect::<Result<_, Error>>()?;
            }
            t.palette_templates.insert(s.scheme, scheme);
        }
        t.encode_for(from.era).map_err(|e| no(e.to_string()))
    }
}

impl Part {
    /// Changes the part's line in `effects`, or adds one.
    fn put(&self, effects: &mut Vec<ObjectEffect>, from: &Files<'_>) -> Result<(), Error> {
        let at = effects.iter().position(|e| e.part_num == self.part);
        if self.remove {
            let at = at.ok_or_else(|| {
                let why = format!("it doesn't change part {} of this body anyway", self.part);
                Error::source(from.at, why)
            })?;
            effects.remove(at);
            return Ok(());
        }
        let model = self.model.as_ref().map(|m| from.id(Kind::GfxObj, m));
        let model = model.transpose()?;
        let textures = self.textures.as_ref().map(|all| {
            all.iter()
                .map(|(old, new)| {
                    Ok(TextureEffect {
                        old_texture: from.id(Kind::SurfaceTexture, old)?,
                        new_texture: from.id(Kind::SurfaceTexture, new)?,
                    })
                })
                .collect::<Result<Vec<_>, Error>>()
        });
        let textures = textures.transpose()?;
        match (at.and_then(|i| effects.get_mut(i)), model) {
            (Some(e), model) => {
                e.object_id = model.unwrap_or(e.object_id);
                if let Some(t) = textures {
                    e.texture_effects = t;
                }
            }
            (None, Some(object_id)) => effects.push(ObjectEffect {
                part_num: self.part,
                object_id,
                texture_effects: textures.unwrap_or_default(),
            }),
            (None, None) => {
                let why = format!(
                    "part {} needs a model: the table has none for it",
                    self.part
                );
                return Err(Error::source(from.at, why));
            }
        }
        Ok(())
    }
}

/// The color `argb` with the hue and saturation of `tint`, as light as it was, its brightness times
/// `brightness`; its alpha stays.
#[must_use]
pub fn recolored(argb: u32, tint: Option<u32>, brightness: f32) -> u32 {
    let rgb = |c: u32| [16, 8, 0].map(|s| f32::from(u8::try_from(c >> s & 0xFF).unwrap_or(0)));
    let own = rgb(argb);
    let colored = match tint {
        None => own,
        Some(tint) => {
            // The lightness is the middle of the strongest and the weakest channel: from black over
            // the tint at its own to white.
            let light = |c: [f32; 3]| {
                let (lo, hi) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
                (lo + hi) / 2.0
            };
            let tint = rgb(tint);
            let (l, of) = (light(own), light(tint));
            tint.map(|t| {
                if l <= of {
                    // A black tint has only shades of its own to give.
                    t * if of > 0.0 { l / of } else { 0.0 }
                } else {
                    t + (255.0 - t) * (l - of) / (255.0 - of)
                }
            })
        }
    };
    let byte = |c: f32| {
        to_i32((c * brightness).round())
            .clamp(0, 255)
            .cast_unsigned()
    };
    let [r, g, b] = colored.map(byte);
    argb & 0xFF00_0000 | r << 16 | g << 8 | b
}
