//! Pictures that dyes color: a pack's `dye = "…"`, a second picture that is white where a dye
//! colors the first.
//!
//! A dye is a color scheme of a clothing table ([`crate::clothing`]). It swaps a stretch of the
//! palette a character is drawn with, and only what is drawn with that palette follows. So such a
//! picture isn't written as colors. Each of its pixels is a place in a palette:
//!
//! - where the dye picture is white, a shade from dark to light in the stretch the dyes swap;
//! - elsewhere, one of the picture's own colors, in a stretch they leave.
//!
//! The palette is the picture's own, so it looks like itself wherever nothing colors it. A
//! character's palette has other colors in those places, so every scheme of a table that wears the
//! picture brings its own colors too: those of the places its own models show ([`Areas`]), in
//! stretches the armor of those parts of a body is drawn in. So the pieces of a suit can share one
//! picture, and one of them leaves the colors of what is worn beside it alone. Boots' and gloves'
//! dyes take all of the stretch their armor has. Those go without some of its shades ([`Ramp`]), so
//! that no piece changes the colors of a shirt; only in the older files they can't.
//!
//! The pack never says which stretch that is. [`Dyes::finish`] follows the tables to the pictures
//! they put on, and takes the stretch their schemes swap. Where pieces whose tables swap different
//! ones share a picture, the places each shows are in its own, and they are dyed apart. So a picture
//! is painted last, once every table that may wear it is made.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use dereth_assets::material::{PFID_INDEX16, PFID_P8, RETAIL_PALETTE_ENTRIES};
use dereth_assets::motion::{
    ClothingTable, ObjectEffect, PaletteEffect, PaletteRange, PaletteTemplate,
};
use dereth_assets::{
    AssetError, Decode, GfxObj, GfxObjDegradeInfo, Palette, PaletteSet, RenderSurface, Setup,
    Surface, SurfaceTexture,
};
use dereth_dat::ContainerEra;
use dereth_pack::error::{Error, Loc};
use dereth_primitives::{DataId, EraId};

use crate::areas::Areas;
use crate::clothing::NewClothing;
use crate::era::files_of;
use crate::make::{read_picture, Made, Over, Resources, NEW_RECORD_VERSION};
use crate::model_import::Record;
use crate::pictures::{self, Rgba};
use crate::ramp::Ramp;
use crate::records::{Located, NewRecord, RecordRef, Target};
use crate::reduce::{self, Rgb};
use crate::symbol::Kind;

/// The palette characters are drawn with, and what they wear.
pub const BODY_PALETTE: DataId = DataId(0x0400_007E);

/// Stretches of the palette are told in blocks of this many entries: a server sends them so.
const BLOCK: u32 = 8;
const BLOCKS: usize = (RETAIL_PALETTE_ENTRIES / BLOCK) as usize;

/// Where a character's skin, hair and eyes end: a picture leaves those blocks alone.
const SKIN: usize = 40;

/// The blocks shirts, trousers and robes are drawn in, whatever parts they cover.
const CLOTH: (usize, usize) = (40, 72);

/// Those blocks in the order a picture that has to take some takes them: those the files' own shirts
/// show the least of come first. In the older files the first five are in no pixel of the plain
/// shirts, and the next three in one of thirty. The blocks of trousers come last there.
const CLOTH_OLDER: [usize; CLOTH.1 - CLOTH.0] = [
    63, 53, 47, 49, 43, 58, 61, 40, 62, 55, 41, 51, 42, 46, 59, 60, 52, 44, 45, 48, 50, 54, 57, 56,
    71, 64, 70, 69, 65, 68, 67, 66,
];
const CLOTH_LATER: [usize; CLOTH.1 - CLOTH.0] = [
    57, 71, 40, 41, 59, 63, 55, 56, 58, 60, 64, 61, 70, 43, 42, 54, 69, 53, 52, 62, 51, 50, 68, 65,
    44, 67, 49, 48, 46, 45, 47, 66,
];

/// The blocks the armor of each limb of a body is drawn in, by the limb's parts. Armor that keeps
/// to its own limbs' leaves the colors of what is worn with it alone.
const ARMOR: [(&[u32], (usize, usize)); 8] = [
    // The four after the belly's are a shirt's.
    (&[0], (72, 92)),
    (&[11, 14], (96, 116)),
    (&[10, 13], (116, 136)),
    (&[1, 2, 5, 6], (136, 160)),
    (&[3, 4, 7, 8], (160, 168)),
    (&[12, 15], (168, 174)),
    (&[9], (174, 240)),
    (&[16, 22], (240, 256)),
];

/// The limb of `part`, as [`ARMOR`] counts them; the one after its last for a part no armor is for.
fn limb(part: u32) -> usize {
    let of = ARMOR.iter().position(|(parts, _)| parts.contains(&part));
    of.unwrap_or(ARMOR.len())
}

/// The stretch of a picture no clothing wears.
const UNWORN: (usize, usize) = (40, 64);

/// How many entries the own colors of a place in a picture take: the first of these that comes
/// close to it, or all there are.
const ROOM: [usize; 4] = [64, 128, 256, 512];

/// The own colors of a place are sure of half the entries the armor of its smallest limb is drawn in,
/// but of no more than the first of these and no fewer than the second. A dye that leaves them less
/// goes without some of its own, and only what it can't spare is taken from what other clothing is
/// drawn in.
const ENOUGH: usize = 48;
const FEW: usize = 4;

/// Two pieces may share one in this many of the pixels they show where their models meet, whatever
/// their dyes: those take the first one's.
const SEAM: usize = 50;

/// A dye needs this many shades.
const FEWEST: usize = 4;

/// The shade the middle of a dyed area takes, from 0 (black) to 1. The files' own armor is about
/// there, so a dye comes out as light on a new picture as on theirs.
const MIDDLE: f32 = 0.45;
/// The lightest shade a dyed area takes.
const LIGHTEST: f32 = 0.98;
/// How far a step of lightness (of 255) may go in the shades: a nearly black picture stays dark in
/// every dye instead of its noise becoming light and dark spots.
const STEEPEST: f32 = 0.016;

/// A picture that takes its colors from a palette.
#[derive(Clone, Debug, PartialEq)]
pub struct NewPicture {
    pub target: Target,
    pub source: Source,
    pub category: u32,
    /// The name of its palette, and of the set that holds it. No row can name them.
    own: Option<String>,
}

/// What such a picture is made from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A picture of the pack, and its dye picture.
    File { picture: PathBuf, dye: PathBuf },
    /// A model's own picture, and the dye picture its row names.
    Model { picture: Rgba, dye: PathBuf },
    /// None: a small one, drawn with the characters' palette. A model's first surface has it, and
    /// no triangle does. The client recolors a model part when the first palette among its surfaces
    /// is the one a character is drawn with.
    Body,
}

impl NewPicture {
    /// The picture of a row that names a dye picture: `(picture, dye)` their paths.
    ///
    /// # Errors
    /// A row that says over a picture of the files, or in which format of colors.
    pub fn read(
        at: &Loc,
        target: Target,
        (picture, dye): (PathBuf, PathBuf),
        format: Option<&str>,
        category: u32,
    ) -> Result<Self, Error> {
        if matches!(target, Target::Replace(_)) {
            let why = "a picture with a dye picture is a new one: give it a name, not a replace";
            return Err(Error::source(at, why));
        }
        if format.is_some() {
            let why = "a picture with a dye picture is written with a palette: it has no format";
            return Err(Error::source(at, why));
        }
        Ok(Self::new(target, Source::File { picture, dye }, category))
    }

    fn new(target: Target, source: Source, category: u32) -> Self {
        let own = (source != Source::Body).then(|| format!("{}.own", name_of(&target)));
        Self {
            target,
            source,
            category,
            own,
        }
    }

    fn symbol(&self) -> String {
        name_of(&self.target)
    }

    /// The name of the palette it brings, and of the set that holds it.
    pub(crate) fn own(&self) -> Option<&str> {
        self.own.as_deref()
    }
}

fn name_of(target: &Target) -> String {
    match target {
        Target::New(sym) => sym.clone(),
        Target::Replace(id) => format!("{:#010X}", id.raw()),
    }
}

/// The records of the model `name`, whose row says `dye`: its picture becomes one a dye colors, and
/// its parts ones a dye reaches.
///
/// # Errors
/// A model with more than one material, or whose material has no picture or a see-through one.
pub fn of_model(
    mut records: Vec<Located<NewRecord>>,
    at: &Loc,
    name: &str,
    dye: PathBuf,
) -> Result<Vec<Located<NewRecord>>, Error> {
    // A scene has a material beside its own, for what names none.
    let mut used: BTreeSet<&RecordRef> = BTreeSet::new();
    for r in &records {
        if let NewRecord::Geometry { record, .. } = &r.item {
            if let Record::Mesh {
                model, surfaces, ..
            } = record.as_ref()
            {
                let sides = model.polygons.iter().map(|p| p.pos_surface);
                used.extend(sides.filter_map(|s| surfaces.get(usize::from(s))));
            }
        }
    }
    let material = match (used.len(), used.first()) {
        (1, Some(RecordRef::Symbol(sym))) => sym.clone(),
        (n, _) => {
            let why = format!("a model with a dye picture has one material, and this one has {n}");
            return Err(Error::source(at, why));
        }
    };
    let picture = records.iter_mut().find_map(|r| match &r.item {
        NewRecord::Geometry { target, record } if name_of(target) == material => {
            let picture = record.picture()?;
            Some((target.clone(), picture, r))
        }
        _ => None,
    });
    let Some((target, picture, row)) = picture else {
        let why = "a dye picture goes with a picture, and the model's material has only a color";
        return Err(Error::source(at, why));
    };
    if picture
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[3] != 255)
    {
        let why = "a model's picture has no see-through pixels when it has a dye picture";
        return Err(Error::source(at, why));
    }
    let source = Source::Model { picture, dye };
    row.item = NewRecord::Dyed(Box::new(NewPicture::new(target, source, 4)));

    let first = format!("{name}-material-palette");
    for r in &mut records {
        let NewRecord::Geometry { record, .. } = &mut r.item else {
            continue;
        };
        if let Record::Mesh {
            model, surfaces, ..
        } = record.as_mut()
        {
            surfaces.insert(0, RecordRef::Symbol(first.clone()));
            model.surfaces.insert(0, DataId(0));
            for p in model.polygons.iter_mut().chain(&mut model.physics_polygons) {
                p.pos_surface += 1;
                p.neg_surface += 1;
            }
        }
    }
    let target = || Target::New(first.clone());
    let own = || RecordRef::Symbol(first.clone());
    let items = [
        NewRecord::Dyed(Box::new(NewPicture::new(target(), Source::Body, 4))),
        NewRecord::SurfaceTexture {
            target: target(),
            levels: vec![own()],
            category: 0,
        },
        NewRecord::Surface {
            target: target(),
            surface_type: 2,
            texture: Some(own()),
            palette: None,
            color: None,
            translucency: 0.0,
            luminosity: 0.0,
            diffuse: 1.0,
        },
    ];
    records.extend(items.map(|item| Located {
        at: at.clone(),
        item,
    }));
    Ok(records)
}

/// Some of the palette's blocks.
type Blocks = [bool; BLOCKS];

fn blocks((from, to): (usize, usize)) -> Blocks {
    std::array::from_fn(|k| (from..to).contains(&k))
}

/// The stretches `of` makes, from its first block to the one after its last.
fn stretches(of: &Blocks) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for k in (0..BLOCKS).filter(|k| of[*k]) {
        match out.last_mut() {
            Some((_, to)) if *to == k => *to += 1,
            _ => out.push((k, k + 1)),
        }
    }
    out
}

fn range((from, to): (usize, usize)) -> PaletteRange {
    let entries = |blocks: usize| u32::try_from(blocks).unwrap_or(0) * BLOCK;
    PaletteRange {
        offset: entries(from),
        length: entries(to - from),
    }
}

/// The stretches as a person reads them: where each starts, and how long it is.
fn told(of: &Blocks) -> String {
    let mut out = String::new();
    for s in stretches(of) {
        let r = range(s);
        let _ = write!(out, "({}, {}) ", r.offset, r.length);
    }
    out.trim_end().to_owned()
}

/// The blocks `ranges` cover.
fn covered(ranges: &[PaletteRange]) -> Blocks {
    let mut out = [false; BLOCKS];
    for r in ranges {
        let from = (r.offset / BLOCK) as usize;
        let to = (r.offset.saturating_add(r.length)).div_ceil(BLOCK) as usize;
        for b in out.iter_mut().take(to).skip(from) {
            *b = true;
        }
    }
    out
}

fn swapped(scheme: &PaletteTemplate) -> Blocks {
    let mut out = [false; BLOCKS];
    for e in &scheme.subpalette_effects {
        let e = covered(&e.ranges);
        for k in 0..BLOCKS {
            out[k] |= e[k];
        }
    }
    out
}

/// The blocks every scheme of `tables` swaps.
fn common<'t, 'a: 't>(tables: impl Iterator<Item = &'t Table<'a>>) -> Blocks {
    let mut out = blocks((SKIN, BLOCKS));
    for s in tables.flat_map(|t| t.table.palette_templates.values()) {
        let s = swapped(s);
        for k in 0..BLOCKS {
            out[k] &= s[k];
        }
    }
    out
}

/// A picture made: which entry of its palette each pixel is.
#[derive(Clone, Debug)]
struct Painted {
    picture: Rgba,
    entries: Vec<u16>,
    category: u32,
    palette: DataId,
    /// Its palette's colors, and the set that holds the palette alone, when it brings them.
    own: Option<(Rc<Vec<u32>>, DataId)>,
}

/// Records, each with its id.
type Records = Vec<(DataId, Vec<u8>)>;

/// What a table that wears a picture brings beside its schemes.
#[derive(Clone, Debug)]
struct Wears {
    /// The blocks the dyes color, and the picture's own colors.
    dyed: Blocks,
    room: Blocks,
    /// The set of the picture's palette.
    set: DataId,
    /// Nothing else of the table takes its schemes' colors, so they keep to the dyed blocks, and
    /// scheme 0 can be the picture's own colors.
    alone: bool,
}

/// The pictures of the packs that dyes color: read where their rows are made
/// ([`crate::make::make`]), and painted with the tables that wear them once all of those are.
#[derive(Clone, Debug, Default)]
pub struct Dyes {
    read: BTreeMap<u32, Pixels>,
}

/// The pictures painted, and what the tables that wear them bring.
#[derive(Default)]
struct Colored {
    pictures: BTreeMap<u32, Painted>,
    tables: BTreeMap<u32, Wears>,
}

impl Dyes {
    /// Read the picture `item`, described at `at`, whose id is `id`; it is as it looks without a dye.
    pub(crate) fn read(
        &mut self,
        files: &dyn Resources,
        at: &Loc,
        id: DataId,
        item: &NewPicture,
    ) -> Result<&Rgba, Error> {
        let pixels = Pixels::read(files, at, item)?;
        self.read.insert(id.raw(), pixels);
        Ok(&self.read[&id.raw()].picture)
    }

    /// Paint the pictures read, and color the tables that wear them: the records that are to stand
    /// in place of those made of the same `rows`. Those are all the rows of the packs, in the order
    /// their records lie over each other, and `over` has what was made of them.
    ///
    /// # Errors
    /// Clothing whose dyes can't color what it wears, said where its row is, so that the picture
    /// and the rest of what wears it can be made without it.
    pub fn finish<'r>(
        &self,
        rows: impl IntoIterator<Item = &'r Located<NewRecord>>,
        over: &Over<'_>,
    ) -> Result<Vec<Made>, Error> {
        let rows: Vec<&Located<NewRecord>> = rows.into_iter().collect();
        let concerned = |r: &&Located<NewRecord>| match &r.item {
            NewRecord::Dyed(_) => true,
            NewRecord::Clothing(c) => c.dyes_like.is_some(),
            _ => false,
        };
        if !rows.iter().any(concerned) {
            return Ok(Vec::new());
        }
        let packs = Packs::new(&rows, over, &self.read)?;
        let tables = packs.tables(&rows)?;
        let mut groups = Vec::new();
        for group in packs.groups(&tables) {
            let worn: Vec<&Table> = tables
                .iter()
                .filter(|t| !t.pictures.is_disjoint(&group))
                .collect();
            let plan = packs.plan(&group, &worn)?;
            groups.push((group, worn, plan));
        }
        let mut colored = Colored::default();
        for (group, worn, plan) in groups {
            packs.paint(&group, &worn, &plan, &mut colored)?;
        }
        for (id, p) in &packs.pictures {
            if p.item.source == Source::Body {
                colored.pictures.insert(*id, body(p.item.category));
            }
        }
        packs.made(&tables, &colored)
    }
}

impl Colored {
    /// The records the dyed picture `id` is.
    fn picture(&self, era: EraId, id: u32) -> Option<Result<Records, AssetError>> {
        let (p, id) = (self.pictures.get(&id)?, DataId(id));
        let mut out = Vec::new();
        if let Some((colors, set)) = &p.own {
            let palette = Palette {
                id: p.palette,
                colors_argb: colors.to_vec(),
            };
            out.push((p.palette, palette.encode()));
            let holds = PaletteSet {
                id: *set,
                palette_ids: vec![p.palette],
            };
            out.push((*set, holds.encode()));
        }
        let bytes = match era.container_era() {
            // The older files' pictures have no palettes: their image textures do.
            ContainerEra::Classic => {
                pictures::image_record(era, id, &p.picture, || (0, 0, Vec::new()))
            }
            ContainerEra::Modern => {
                let px: Vec<u8> = p.entries.iter().flat_map(|e| e.to_le_bytes()).collect();
                p.record(id, PFID_INDEX16, p.category, &px)
                    .encode_for(era, &px)
            }
        };
        Some(bytes.map(|b| {
            out.push((id, b));
            out
        }))
    }

    /// The image texture `id` whose first picture is the dyed `first`, for the files whose image
    /// textures hold their pixels.
    fn texture(&self, era: EraId, id: u32, first: u32) -> Option<Result<Records, AssetError>> {
        let (p, id) = (self.pictures.get(&first)?, DataId(id));
        let px: Vec<u8> = p.entries.iter().map(|e| e.to_le_bytes()[0]).collect();
        let bytes = p.record(id, PFID_P8, 0, &px).encode_texture_for(era, &px);
        Some(bytes.map(|b| vec![(id, b)]))
    }

    /// The table `t` with what the pictures it wears need of it; nothing when it wears none.
    fn table(&self, t: &ClothingTable) -> Option<ClothingTable> {
        let wears = self.tables.get(&t.id.raw())?;
        let mut t = t.clone();
        let of = |b: &Blocks| PaletteEffect {
            ranges: stretches(b).into_iter().map(range).collect(),
            palette_set: wears.set,
        };
        let bare = wears.room.iter().all(|b| !b);
        for s in t.palette_templates.values_mut() {
            if wears.alone {
                s.subpalette_effects = s
                    .subpalette_effects
                    .iter()
                    .filter_map(|e| {
                        let both = covered(&e.ranges);
                        let both = std::array::from_fn(|k| both[k] && wears.dyed[k]);
                        let ranges: Vec<_> = stretches(&both).into_iter().map(range).collect();
                        (!ranges.is_empty()).then_some(PaletteEffect {
                            ranges,
                            palette_set: e.palette_set,
                        })
                    })
                    .collect();
            }
            if !bare {
                s.subpalette_effects.push(of(&wears.room));
            }
        }
        if wears.alone {
            let all = std::array::from_fn(|k| wears.dyed[k] || wears.room[k]);
            let own = PaletteTemplate {
                icon: DataId(0),
                subpalette_effects: vec![of(&all)],
            };
            t.palette_templates.insert(0, own);
        }
        Some(t)
    }
}

impl Painted {
    fn record(&self, id: DataId, format: u32, category: u32, px: &[u8]) -> RenderSurface {
        RenderSurface {
            id,
            data_category: category,
            width: self.picture.width,
            height: self.picture.height,
            format,
            image_size: u32::try_from(px.len()).unwrap_or(u32::MAX),
            data_offset: 0x18,
            default_palette_id: Some(self.palette),
        }
    }
}

/// The small picture drawn with the characters' palette.
fn body(category: u32) -> Painted {
    const SIDE: u32 = 8;
    let pixels = (SIDE * SIDE) as usize;
    Painted {
        picture: Rgba {
            width: SIDE,
            height: SIDE,
            pixels: [0, 0, 0, 255].repeat(pixels),
        },
        entries: vec![0; pixels],
        category,
        palette: BODY_PALETTE,
        own: None,
    }
}

/// A clothing table of the packs, and what it puts on.
struct Table<'a> {
    at: &'a Loc,
    name: String,
    table: ClothingTable,
    /// It wears the packs' own models only.
    alone: bool,
    limbs: BTreeSet<usize>,
    pictures: BTreeSet<u32>,
    shows: Vec<Shown>,
}

/// Where a table puts a dyed picture: on a surface of a mesh, on a limb.
struct Shown {
    picture: u32,
    limb: usize,
    /// The mesh and its surface; `None` for a mesh that doesn't read.
    on: Option<(Rc<Mesh>, usize)>,
}

/// What the same limbs show of some pictures in its own colors.
#[derive(Clone)]
struct Place {
    /// The limbs: a set of them, or several that share their colors.
    shown: Vec<BTreeSet<usize>>,
    /// All of those.
    limbs: BTreeSet<usize>,
    /// How many colors it has, as far as that matters.
    colors: usize,
}

impl Place {
    /// Let the two of `places` that several limbs show and that have the fewest colors share
    /// theirs. Every piece brings the colors of all that it shows, so what is shared is the same in
    /// each. Whether there were two.
    fn share(places: &mut Vec<Self>) -> bool {
        let mut of: Vec<usize> = (0..places.len())
            .filter(|n| places[*n].limbs.len() > 1)
            .collect();
        of.sort_by_key(|n| (places[*n].colors, *n));
        let [a, b, ..] = of[..] else { return false };
        let less = places.remove(a.max(b));
        let more = &mut places[a.min(b)];
        more.shown.extend(less.shown);
        more.limbs.extend(less.limbs);
        more.colors = (more.colors + less.colors).min(ENOUGH);
        places.sort_by_key(Self::order);
        true
    }

    /// What one limb shows comes first, and what nobody does last.
    fn order(&self) -> (bool, usize) {
        (self.limbs.is_empty(), self.limbs.len())
    }
}

/// The stretches of the palette some pictures are dyed in, none in another.
struct Plan {
    /// Each with the tables whose dyes color it, by their place among those that wear the pictures.
    stretches: Vec<((usize, usize), BTreeSet<usize>)>,
    /// For each picture, which of them each of its pixels would be dyed in.
    of: Vec<Vec<usize>>,
}

/// A mesh, a pack's or the files'.
struct Mesh {
    model: GfxObj,
    surfaces: Vec<u32>,
    /// The record that says what is drawn for it from afar.
    degrade: Option<u32>,
}

/// A dyed picture of the packs.
struct Row<'a> {
    at: &'a Loc,
    item: &'a NewPicture,
}

/// The packs' records by id, as far as a table is followed through them, over the files.
struct Packs<'a> {
    over: &'a Over<'a>,
    pixels: &'a BTreeMap<u32, Pixels>,
    pictures: BTreeMap<u32, Row<'a>>,
    meshes: BTreeMap<u32, Rc<Mesh>>,
    /// What meshes are drawn from afar, a model's meshes, a surface's texture, and a texture's
    /// pictures with where its row is.
    degrades: BTreeMap<u32, Vec<u32>>,
    setups: BTreeMap<u32, Vec<u32>>,
    surfaces: BTreeMap<u32, u32>,
    textures: BTreeMap<u32, (&'a Loc, Vec<u32>)>,
    /// The files' meshes, read once.
    read: RefCell<BTreeMap<u32, Option<Rc<Mesh>>>>,
    /// How light each block of a palette set's middle palette is.
    lights: RefCell<BTreeMap<u32, Option<Rc<Vec<f32>>>>>,
}

impl<'a> Packs<'a> {
    /// A later row's record stands in place of an earlier one's.
    fn new(
        rows: &[&'a Located<NewRecord>],
        over: &'a Over<'a>,
        pixels: &'a BTreeMap<u32, Pixels>,
    ) -> Result<Self, Error> {
        let mut out = Self {
            over,
            pixels,
            pictures: BTreeMap::new(),
            meshes: BTreeMap::new(),
            degrades: BTreeMap::new(),
            setups: BTreeMap::new(),
            surfaces: BTreeMap::new(),
            textures: BTreeMap::new(),
            read: RefCell::default(),
            lights: RefCell::default(),
        };
        for r in rows {
            let id = || out.id(&r.at, r.item.kind(), r.item.target());
            let all = |kind, of: &[RecordRef]| {
                let ids = of.iter().map(|x| Ok(over.resolve(&r.at, kind, x)?.raw()));
                ids.collect::<Result<Vec<u32>, Error>>()
            };
            match &r.item {
                NewRecord::Dyed(item) => {
                    let id = id()?;
                    out.pictures.insert(id, Row { at: &r.at, item });
                }
                NewRecord::RenderSurface { .. } => {
                    let id = id()?;
                    out.pictures.remove(&id);
                }
                NewRecord::SurfaceTexture { levels, .. } => {
                    let (id, levels) = (id()?, all(Kind::RenderSurface, levels)?);
                    out.textures.insert(id, (&r.at, levels));
                }
                NewRecord::Surface { texture, .. } => {
                    let id = id()?;
                    let texture = all(Kind::SurfaceTexture, texture.as_slice())?;
                    out.surfaces
                        .insert(id, texture.first().copied().unwrap_or(0));
                }
                NewRecord::Geometry { record, .. } => match record.as_ref() {
                    Record::Mesh {
                        model,
                        surfaces,
                        degrade,
                        ..
                    } => {
                        let mesh = Mesh {
                            model: model.clone(),
                            surfaces: all(Kind::Surface, surfaces)?,
                            degrade: all(Kind::Degrade, degrade.as_slice())?.first().copied(),
                        };
                        let id = id()?;
                        out.meshes.insert(id, Rc::new(mesh));
                    }
                    Record::Degrade { levels, .. } => {
                        let (id, levels) = (id()?, all(Kind::GfxObj, levels)?);
                        out.degrades.insert(id, levels);
                    }
                    Record::Setup { parts, .. } => {
                        let (id, parts) = (id()?, all(Kind::GfxObj, parts)?);
                        out.setups.insert(id, parts);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        Ok(out)
    }

    fn id(&self, at: &Loc, kind: Kind, target: &Target) -> Result<u32, Error> {
        Ok(match target {
            Target::New(sym) => {
                let sym = RecordRef::Symbol(sym.clone());
                self.over.resolve(at, kind, &sym)?.raw()
            }
            Target::Replace(id) => id.raw(),
        })
    }

    /// The files' record `id`, when they have one that reads.
    fn file<T: Decode>(&self, id: u32) -> Option<T> {
        let (bytes, _) = (self.over.record)(DataId(id))?;
        T::decode_payload_for(self.over.era, DataId(id), &bytes).ok()
    }

    /// The mesh `id`, a pack's or the files'.
    fn mesh(&self, id: u32) -> Option<Rc<Mesh>> {
        if let Some(own) = self.meshes.get(&id) {
            return Some(Rc::clone(own));
        }
        let read = || {
            let model: GfxObj = self.file(id)?;
            Some(Rc::new(Mesh {
                surfaces: model.surfaces.iter().map(|s| s.raw()).collect(),
                degrade: model.did_degrade.map(|d| d.raw()),
                model,
            }))
        };
        let mut all = self.read.borrow_mut();
        all.entry(id).or_insert_with(read).clone()
    }

    /// The mesh `id` and those drawn for it from afar.
    fn levels(&self, id: u32) -> Vec<Rc<Mesh>> {
        let Some(near) = self.mesh(id) else {
            return Vec::new();
        };
        let far = near.degrade.map(|d| match self.degrades.get(&d) {
            Some(own) => own.clone(),
            None => {
                let of = self.file::<GfxObjDegradeInfo>(d).into_iter();
                of.flat_map(|d| d.degrades)
                    .map(|l| l.gfxobj_id.raw())
                    .collect()
            }
        });
        let far = far.into_iter().flatten().filter(|l| *l != id);
        let far: Vec<_> = far.filter_map(|l| self.mesh(l)).collect();
        std::iter::once(near).chain(far).collect()
    }

    fn texture_of(&self, surface: u32) -> Option<u32> {
        match self.surfaces.get(&surface) {
            Some(own) => Some(*own),
            None => Some(self.file::<Surface>(surface)?.orig_texture_id?.raw()),
        }
    }

    /// The dyed pictures of the texture `id`.
    fn dyed(&self, id: u32) -> impl Iterator<Item = u32> + '_ {
        let levels = self.textures.get(&id).into_iter().flat_map(|t| &t.1);
        let levels = levels.copied();
        levels.filter(|l| self.pictures.get(l).is_some_and(|p| p.item.own().is_some()))
    }

    /// The palette the surface `id` is drawn with.
    fn palette_of(&self, id: u32) -> Option<DataId> {
        let texture = self.texture_of(id)?;
        if let Some((_, levels)) = self.textures.get(&texture) {
            let first = self.pictures.get(levels.first()?)?;
            // Any other has a palette of its own, which is no character's.
            return Some(match first.item.source {
                Source::Body => BODY_PALETTE,
                _ => DataId(0),
            });
        }
        let named = || self.file::<Surface>(id)?.orig_palette_id;
        let own = match self.over.era.container_era() {
            ContainerEra::Classic => {
                let (bytes, _) = (self.over.record)(DataId(texture))?;
                RenderSurface::from_classic_texture(DataId(texture), &bytes).ok()?
            }
            ContainerEra::Modern => {
                let levels = self.file::<SurfaceTexture>(texture)?.source_levels;
                self.file(levels.first()?.raw())?
            }
        };
        let own = own.default_palette_id.or_else(named);
        own.filter(|p| p.raw() != 0)
    }

    /// The tables of `rows` as they were made, in the order of the last row of each.
    fn tables(&self, rows: &[&'a Located<NewRecord>]) -> Result<Vec<Table<'a>>, Error> {
        let mut all: Vec<(u32, &'a Loc, &'a NewClothing)> = Vec::new();
        for r in rows {
            if let NewRecord::Clothing(c) = &r.item {
                let id = self.id(&r.at, Kind::Clothing, &c.target)?;
                all.retain(|t| t.0 != id);
                all.push((id, &r.at, c));
            }
        }
        let each = all.into_iter();
        each.map(|(id, at, c)| self.table(id, at, c)).collect()
    }

    /// The table `id`, whose row `c` is at `at`, followed to the pictures it puts on.
    fn table(&self, id: u32, at: &'a Loc, c: &NewClothing) -> Result<Table<'a>, Error> {
        let table: ClothingTable =
            (self.file(id)).ok_or_else(|| Error::source(at, format!("{id:#010X} was not made")))?;
        let mut out = Table {
            at,
            name: name_of(&c.target),
            alone: !table.palette_templates.contains_key(&0),
            table,
            limbs: BTreeSet::new(),
            pictures: BTreeSet::new(),
            shows: Vec::new(),
        };
        let bare = ObjectEffect {
            part_num: 0,
            object_id: DataId(0),
            texture_effects: Vec::new(),
        };
        // An item on the ground is a model of one part, which is the belly's only by its number: what
        // it shows belongs to the limb the same mesh is worn on.
        let lies = |setup: DataId| match self.setups.get(&setup.raw()) {
            Some(parts) => parts.len() == 1,
            None => (self.file::<Setup>(setup.raw())).is_some_and(|s| s.parts.len() == 1),
        };
        let mut worn_on: BTreeMap<u32, usize> = BTreeMap::new();
        for (setup, effects) in &out.table.clothing_bases {
            for e in effects.iter().filter(|_| !lies(*setup)) {
                worn_on.entry(e.object_id.raw()).or_insert(limb(e.part_num));
            }
        }
        for (setup, effects) in &out.table.clothing_bases {
            let lies = lies(*setup);
            // What a pack's own model already wears, where the table leaves it.
            let own = self.setups.get(&setup.raw()).into_iter().flatten();
            let own = (0..).zip(own).filter(|(part, _)| {
                let changes = |e: &ObjectEffect| e.part_num == *part;
                !effects.iter().any(changes)
            });
            let worn = (effects.iter().map(|e| (e.part_num, e.object_id.raw(), e)))
                .chain(own.map(|(part, mesh)| (part, *mesh, &bare)));
            for (part, mesh, effect) in worn {
                let its = worn_on.get(&mesh).or(worn_on.values().next());
                let limb = its.filter(|_| lies).map_or_else(|| limb(part), |l| *l);
                out.limbs.insert(limb);
                out.alone &= self.meshes.contains_key(&mesh);
                let laid = |t: u32| {
                    let over = effect.texture_effects.iter();
                    let mut over = over.filter(|e| e.old_texture.raw() == t);
                    over.next().map_or(t, |e| e.new_texture.raw())
                };
                let levels = self.levels(mesh);
                let mut shows = Vec::new();
                for level in &levels {
                    for (i, s) in level.surfaces.iter().enumerate() {
                        let dyed = self.texture_of(*s).map(laid);
                        shows.extend(dyed.into_iter().flat_map(|t| self.dyed(t)).map(|picture| {
                            let on = Some((Rc::clone(level), i));
                            Shown { picture, limb, on }
                        }));
                    }
                }
                let Some(near) = levels.first() else {
                    let laid = effect.texture_effects.iter();
                    let laid = laid.flat_map(|e| self.dyed(e.new_texture.raw()));
                    out.shows.extend(laid.map(|picture| {
                        let on = None;
                        Shown { picture, limb, on }
                    }));
                    continue;
                };
                let palette = near.surfaces.iter().find_map(|s| self.palette_of(*s));
                let reached = palette == Some(BODY_PALETTE);
                if let (Some(Shown { picture: first, .. }), false) = (shows.first(), reached) {
                    let why = format!(
                        "no dye reaches {} on part {part} of body {:#010X}: the model there isn't \
                         drawn with a character's palette. Give the model's row a dye picture",
                        self.pictures[first].item.symbol(),
                        setup.raw()
                    );
                    return Err(Error::source(at, why));
                }
                out.shows.append(&mut shows);
            }
        }
        out.pictures = out.shows.iter().map(|s| s.picture).collect();
        if out.pictures.is_empty() && c.dyes_like.is_some() && out.alone && !out.limbs.is_empty() {
            let why = "nothing it puts on takes a dye: give the model, or its picture, a dye \
                       picture (dye = \"art/…\")";
            return Err(Error::source(at, why));
        }
        Ok(out)
    }

    /// The dyed pictures, those that share a texture or a table together: they are made at once,
    /// with one palette.
    fn groups(&self, tables: &[Table<'_>]) -> Vec<BTreeSet<u32>> {
        let mut out: Vec<BTreeSet<u32>> = Vec::new();
        let each = (self.pictures.iter())
            .filter(|(_, p)| p.item.own().is_some())
            .map(|(id, _)| BTreeSet::from([*id]));
        let textures = self.textures.keys().map(|t| self.dyed(*t).collect());
        let worn = tables.iter().map(|t| t.pictures.clone());
        for mut together in each.chain(textures).chain(worn) {
            if together.is_empty() {
                continue;
            }
            out.retain(|g| {
                let apart = g.is_disjoint(&together);
                if !apart {
                    together.extend(g);
                }
                apart
            });
            out.push(together);
        }
        out
    }

    /// How light each block of set `id`'s middle palette is; `None` for one that isn't the files'.
    fn lights(&self, id: DataId) -> Option<Rc<Vec<f32>>> {
        let read = || {
            let set: PaletteSet = self.file(id.raw())?;
            let middle = set.palette_ids.get(set.palette_ids.len() / 2)?;
            let colors = self.file::<Palette>(middle.raw())?.colors_argb;
            let each = colors.len() / BLOCKS;
            let light = |of: &[u32]| {
                let of = of.iter().map(|c| {
                    let [_, r, g, b] = c.to_be_bytes();
                    reduce::light([r, g, b])
                });
                #[allow(clippy::cast_precision_loss)]
                let light = of.sum::<f32>() / each as f32;
                light
            };
            (each > 0).then(|| Rc::new(colors.chunks_exact(each).map(light).collect()))
        };
        let mut all = self.lights.borrow_mut();
        all.entry(id.raw()).or_insert_with(read).clone()
    }

    /// The stretch of `common` a picture is dyed in: the longest that goes from dark to light
    /// without starting over. The files' larger pieces have several of those side by side, one for
    /// each of their colors. Of those, one that keeps its color in most schemes isn't a dye's: armor
    /// of the lower arms has purple beside each color it is found in.
    fn longest(&self, common: &Blocks, tables: &[&Table<'_>]) -> Option<(usize, usize)> {
        let mut starts = [(0usize, 0usize); BLOCKS];
        for s in tables
            .iter()
            .flat_map(|t| t.table.palette_templates.values())
        {
            let mut light = [None; BLOCKS];
            for e in &s.subpalette_effects {
                let of = self.lights(e.palette_set);
                for k in (0..BLOCKS).filter(|k| covered(&e.ranges)[*k]) {
                    light[k] = of.as_ref().and_then(|l| l.get(k).copied());
                }
            }
            for (from, to) in stretches(common) {
                let of = light[from..to].iter().flatten();
                let (low, high) = of.fold((f32::MAX, 0.0f32), |(a, b), l| (a.min(*l), b.max(*l)));
                let falls = ((high - low) * 0.25).max(4.0);
                for k in from + 1..to {
                    if let (Some(a), Some(b)) = (light[k - 1], light[k]) {
                        starts[k].0 += 1;
                        starts[k].1 += usize::from(a - b > falls);
                    }
                }
            }
        }
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for (mut from, to) in stretches(common) {
            let within = from + 1..to;
            for (k, (read, over)) in starts.iter().enumerate() {
                if within.contains(&k) && over * 2 > *read {
                    runs.push((from, k));
                    from = k;
                }
            }
            runs.push((from, to));
        }
        let colors = |(from, _): (usize, usize)| {
            let schemes = tables
                .iter()
                .flat_map(|t| t.table.palette_templates.values());
            let effects = schemes.flat_map(|s| &s.subpalette_effects);
            let of = effects.filter(|e| covered(&e.ranges)[from]);
            of.map(|e| e.palette_set).collect::<BTreeSet<_>>().len()
        };
        let most = runs.iter().map(|r| colors(*r)).max()?;
        runs.retain(|r| colors(*r) * 2 > most);
        // The first of the longest.
        runs.into_iter().rev().max_by_key(|(from, to)| to - from)
    }

    /// Where the pictures `group`, which `tables` wear, are dyed: each place in a stretch of the
    /// palette that the schemes of all the tables that show it swap. Tables that swap the same are
    /// dyed in the same, and others apart, so that the pieces of a suit that share a picture can
    /// take dyes of their own. Where that leaves one too little, all are dyed in one.
    fn plan(&self, group: &BTreeSet<u32>, tables: &[&Table<'_>]) -> Result<Plan, Error> {
        let name = |id: &u32| self.pictures[id].item.symbol();
        let bare = |t: &&&Table| t.table.palette_templates.is_empty();
        if let (Some(t), Some(id)) = (tables.iter().find(bare), group.first()) {
            let why = format!(
                "it wears {}, which a dye colors, and has no color schemes: take those of a table \
                 of the files (dyes_like = 0x100002C3)",
                name(id)
            );
            return Err(Error::source(t.at, why));
        }
        let one = || {
            let pixels = |id| self.pixels[id].dyed.len();
            Ok(Plan {
                stretches: vec![(self.stretch(group, tables)?, (0..tables.len()).collect())],
                of: group.iter().map(|id| vec![0; pixels(id)]).collect(),
            })
        };
        let mut areas: Vec<Areas> = (group.iter())
            .map(|id| Self::areas(*id, &self.pixels[id].picture, tables, |table, _| table))
            .collect();
        // How much of what is dyed the tables show, together and each. What nobody shows doesn't
        // count: beside a trim that all the pieces of a suit show, it would be all of theirs.
        let mut shown: BTreeMap<BTreeSet<usize>, usize> = BTreeMap::new();
        let mut each = vec![0; tables.len()];
        for (id, areas) in group.iter().zip(&areas) {
            let dyed = &self.pixels[id].dyed;
            for (by, n) in areas.count(|i| dyed[i].is_some()) {
                *shown.entry(by.clone()).or_default() += n;
                by.iter().for_each(|t| each[*t] += n);
            }
        }
        areas.iter_mut().for_each(Areas::fill);
        let seam = |by: &BTreeSet<usize>, n: usize| {
            by.len() > 1 && by.iter().all(|t| n * SEAM <= each[*t])
        };
        let size = |b: &Blocks| b.iter().filter(|b| **b).count();
        // Those with the least to choose from first. Each takes its best stretch, or one that is taken
        // and that it swaps too, or what is left.
        let mut places: Vec<(Blocks, &BTreeSet<usize>)> = (shown.iter())
            .filter(|(by, n)| !by.is_empty() && !seam(by, **n))
            .map(|(by, _)| (common(by.iter().map(|t| tables[*t])), by))
            .collect();
        places.sort_by_key(|(swaps, by)| (size(swaps), *by));
        let mut stretches: Vec<((usize, usize), BTreeSet<usize>)> = Vec::new();
        let mut chosen: BTreeMap<&BTreeSet<usize>, usize> = BTreeMap::new();
        for (mut swaps, by) in places {
            chosen.insert(by, stretches.len());
            let its: Vec<&Table> = by.iter().map(|t| tables[*t]).collect();
            let best = self.stretch(group, &its)?;
            if stretches
                .iter()
                .all(|(s, _)| s.1 <= best.0 || best.1 <= s.0)
            {
                stretches.push((best, by.clone()));
                continue;
            }
            let within = |s: (usize, usize)| (s.0..s.1).all(|k| swaps[k]);
            if let Some(n) = stretches.iter().position(|(s, _)| within(*s)) {
                stretches[n].1.extend(by);
                chosen.insert(by, n);
                continue;
            }
            for ((from, to), _) in &stretches {
                swaps[*from..*to].fill(false);
            }
            match self.longest(&swaps, &its) {
                Some(s) if self.colors(s.1 - s.0) >= FEWEST => stretches.push((s, by.clone())),
                _ => return one(),
            }
        }
        if stretches.is_empty() {
            return one();
        }
        let of = |by: &BTreeSet<usize>| {
            let first = || {
                let first = by.first()?;
                stretches.iter().position(|(_, t)| t.contains(first))
            };
            chosen.get(by).copied().or_else(first).unwrap_or(0)
        };
        let of = areas.iter().map(|a| a.each(of)).collect();
        Ok(Plan { stretches, of })
    }

    /// The stretch of the palette the pictures `group` are dyed in, which every scheme of the
    /// tables that wear them swaps.
    fn stretch(
        &self,
        group: &BTreeSet<u32>,
        tables: &[&Table<'_>],
    ) -> Result<(usize, usize), Error> {
        let Some(first) = group.first().map(|id| &self.pictures[id]) else {
            return Ok(UNWORN);
        };
        if tables.is_empty() {
            return Ok(UNWORN);
        }
        let name = first.item.symbol();
        let mut common = blocks((SKIN, BLOCKS));
        // What each scheme swaps, and the schemes that do.
        let mut ways: Vec<(String, String, u32, usize)> = Vec::new();
        let shades = |(from, to)| self.colors(to - from);
        let mut found = None;
        let mut at = None;
        for (n, t) in tables.iter().enumerate() {
            for (n, s) in &t.table.palette_templates {
                let swaps = swapped(s);
                for k in 0..BLOCKS {
                    common[k] &= swaps[k];
                }
                let swaps = told(&swaps);
                match ways.iter_mut().find(|w| w.0 == t.name && w.1 == swaps) {
                    Some(w) => w.3 += 1,
                    None => ways.push((t.name.clone(), swaps, *n, 1)),
                }
            }
            found = self.longest(&common, &tables[..=n]);
            if found.is_none_or(|s| shades(s) < FEWEST) {
                at = Some(t.at);
                break;
            }
        }
        let Some(at) = at else {
            return Ok(found.unwrap_or(UNWORN));
        };
        let mut why = match found {
            Some(s) => format!(
                "the color schemes of what wears {name} have {} shade(s) in common in {}, too few \
                 to color it with",
                shades(s),
                files_of(self.over.era)
            ),
            None => {
                format!(
                    "the color schemes of what wears {name} swap no part of the palette in common"
                )
            }
        };
        for (n, (table, swaps, scheme, more)) in ways.iter().enumerate() {
            if n == 6 {
                let _ = write!(why, "; and {} more", ways.len() - n);
                break;
            }
            let _ = write!(why, "; {table} scheme {scheme}");
            if *more > 1 {
                let _ = write!(why, " and {} more", more - 1);
            }
            let swaps = if swaps.is_empty() { "nothing" } else { swaps };
            let _ = write!(why, ": {swaps}");
        }
        why.push_str(
            ". Pieces that show the same place of a picture take their dyes from one table \
             (dyes_like), and a scheme that doesn't fit is taken out (remove = true)",
        );
        Err(Error::source(at, why))
    }

    /// How many colors `blocks` of a palette hold in this era's files.
    fn colors(&self, blocks: usize) -> usize {
        match self.over.era.container_era() {
            ContainerEra::Classic => blocks,
            ContainerEra::Modern => blocks * BLOCK as usize,
        }
    }

    /// The blocks no picture's own colors may take whatever its dyes are: those the schemes of a
    /// table that wears more than the packs' models swap.
    fn swapped_whole(tables: &[&Table<'_>]) -> Blocks {
        let mut out = [false; BLOCKS];
        for t in tables.iter().filter(|t| !t.alone) {
            for s in t.table.palette_templates.values() {
                let s = swapped(s);
                for k in 0..BLOCKS {
                    out[k] |= s[k];
                }
            }
        }
        out
    }

    /// The blocks the own colors of what `limbs` show can have without changing the colors of other
    /// armor: those the armor of these limbs is drawn in, of the limbs that each of the `tables`
    /// with any of them covers. All armor's for what nothing is known to show.
    fn armor(limbs: &BTreeSet<usize>, tables: &[&Table<'_>]) -> Vec<usize> {
        if limbs.is_empty() {
            return (CLOTH.1..BLOCKS).collect();
        }
        let covers = |l: &&usize| {
            let mut with = tables.iter().filter(|t| !t.limbs.is_disjoint(limbs));
            with.all(|t| t.limbs.contains(l))
        };
        let of = limbs.iter().filter(covers).filter_map(|l| ARMOR.get(*l));
        of.flat_map(|(_, (from, to))| *from..*to).collect()
    }

    /// How many blocks the `colors` own colors of what `limbs` show are sure of.
    fn wants(&self, limbs: &BTreeSet<usize>, colors: usize) -> usize {
        let of = limbs.iter().filter_map(|l| ARMOR.get(*l));
        let armor = of.map(|(_, (from, to))| to - from).min();
        let armor = self.colors(armor.unwrap_or(CLOTH.1 - CLOTH.0));
        let sure = (armor / 2).clamp(FEW, ENOUGH);
        sure.min(colors).div_ceil(self.colors(1))
    }

    /// The blocks for the own colors of each of `places`. Its armor's first, for which the dyes `ramps` go without some of theirs; then
    /// cloth's; then those of the armor of any of its limbs, or of all.
    fn rooms(
        &self,
        ramps: &mut [Ramp],
        places: &[Place],
        tables: &[&Table<'_>],
    ) -> Vec<Vec<usize>> {
        let cloth = match self.over.era.container_era() {
            ContainerEra::Classic => CLOTH_OLDER,
            ContainerEra::Modern => CLOTH_LATER,
        };
        let dyed = |ramps: &[Ramp], k: usize| ramps.iter().any(|r| r.blocks().any(|b| b == k));
        let mut taken = Self::swapped_whole(tables);
        let mut out = Vec::new();
        for Place { limbs, colors, .. } in places {
            let wants = self.wants(limbs, *colors);
            let mut armor = Self::armor(limbs, tables);
            armor.retain(|k| !taken[*k]);
            let mut own: Vec<usize>;
            loop {
                let free = armor.iter().filter(|k| !dyed(ramps, **k));
                own = free.take(wants).copied().collect();
                if own.len() == wants {
                    break;
                }
                // The block that is missed the least, of whichever dye.
                let blocks = (0..ramps.len()).flat_map(|n| armor.iter().map(move |k| (n, *k)));
                let can = blocks.filter_map(|(n, k)| Some((n, k, ramps[n].without(k)?)));
                let Some((n, k, _)) = can.min_by(|a, b| a.2.total_cmp(&b.2)) else {
                    break;
                };
                ramps[n].leave(k);
            }
            let more = |own: &mut Vec<usize>, of: &mut dyn Iterator<Item = usize>| {
                let free = of.filter(|k| !taken[*k] && !own.contains(k) && !dyed(ramps, *k));
                let free: Vec<usize> = free.take(wants - own.len()).collect();
                own.extend(free);
            };
            more(&mut own, &mut cloth.into_iter());
            let any = limbs.iter().filter_map(|l| ARMOR.get(*l));
            more(&mut own, &mut any.flat_map(|(_, (from, to))| *from..*to));
            if own.is_empty() {
                more(&mut own, &mut (CLOTH.1..BLOCKS));
            }
            own.iter().for_each(|k| taken[*k] = true);
            out.push(own);
        }
        // What is left of the armor is for those that have more colors yet.
        for (place, own) in places.iter().zip(&mut out) {
            for k in Self::armor(&place.limbs, tables) {
                if !taken[k] && !dyed(ramps, k) {
                    taken[k] = true;
                    own.push(k);
                }
            }
        }
        out
    }

    /// What shows each pixel of the picture `id`, of the size of `picture`: the pieces `by` names, of
    /// a table's place among `tables` and a limb.
    fn areas(
        id: u32,
        picture: &Rgba,
        tables: &[&Table<'_>],
        by: impl Fn(usize, usize) -> usize,
    ) -> Areas {
        let mut out = Areas::new(picture.width as usize, picture.height as usize);
        for (n, t) in tables.iter().enumerate() {
            for s in t.shows.iter().filter(|s| s.picture == id) {
                let piece = by(n, s.limb);
                match &s.on {
                    Some((mesh, surface)) => out.shown(piece, &mesh.model, *surface),
                    None => out.whole(piece),
                }
            }
        }
        out
    }

    /// The places of the pictures `sources` with own colors, each with the limbs that show it.
    fn places(sources: &[(u32, &Row<'_>, &Pixels, Areas)]) -> Vec<Place> {
        let mut colors: BTreeMap<&BTreeSet<usize>, BTreeSet<Rgb>> = BTreeMap::new();
        for (_, _, p, a) in sources {
            for (i, c) in p.rest.iter().enumerate() {
                if let Some(c) = c {
                    let of = colors.entry(a.at(i)).or_default();
                    if of.len() < ENOUGH {
                        of.insert(*c);
                    }
                }
            }
        }
        let each = colors.into_iter();
        let each = each.map(|(limbs, of)| Place {
            shown: vec![limbs.clone()],
            limbs: limbs.clone(),
            colors: of.len(),
        });
        let mut out: Vec<Place> = each.collect();
        out.sort_by_key(Place::order);
        out
    }

    /// Paint the pictures `group`, which `tables` wear, with their dyes where `plan` says.
    fn paint(
        &self,
        group: &BTreeSet<u32>,
        tables: &[&Table<'_>],
        plan: &Plan,
        out: &mut Colored,
    ) -> Result<(), Error> {
        let mut sources = Vec::new();
        for id in group {
            let row = &self.pictures[id];
            let pixels = &self.pixels[id];
            let mut areas = Self::areas(*id, &pixels.picture, tables, |_, limb| limb);
            areas.fill();
            sources.push((*id, row, pixels, areas));
        }
        // The dyed area's shades.
        let shade = Shades::new(
            sources
                .iter()
                .flat_map(|(_, _, p, _)| p.dyed.iter().flatten()),
        );
        let lights: Vec<Vec<Option<f32>>> = (sources.iter())
            .map(|(_, _, p, _)| {
                let each = p.dyed.iter();
                each.map(|c| c.map(|c| shade.of(reduce::light(c))))
                    .collect()
            })
            .collect();
        let each = plan.stretches.iter();
        let mut ramps: Vec<Ramp> = each.map(|(s, _)| Ramp::new(*s, self.colors(1))).collect();
        for (light, n) in lights.iter().flatten().zip(plan.of.iter().flatten()) {
            if let Some(light) = light {
                ramps[*n].colors(*light);
            }
        }
        // The rest's own colors: each place's in the stretches of the limbs that show it, those one
        // limb shows first.
        let mut palette = vec![[0, 0, 0]; self.colors(BLOCKS)];
        let mut own: Vec<Vec<usize>> = (sources.iter())
            .map(|(_, _, p, _)| vec![0; p.rest.len()])
            .collect();
        let mut places = Self::places(&sources);
        let (ramps, own_rooms) = loop {
            let mut left = ramps.clone();
            let rooms = self.rooms(&mut left, &places, tables);
            // A suit whose pieces share much has more places than the palette has room for.
            let short =
                |(p, room): (&Place, &Vec<usize>)| room.len() < self.wants(&p.limbs, p.colors);
            if !places.iter().zip(&rooms).any(short) || !Place::share(&mut places) {
                break (left, rooms);
            }
        };
        let mut rooms: Vec<(BTreeSet<usize>, Blocks)> = Vec::new();
        for (Place { shown, limbs, .. }, mut room) in places.into_iter().zip(own_rooms) {
            let of: Vec<Vec<Option<Rgb>>> = (sources.iter())
                .map(|(_, _, p, a)| {
                    let each = p.rest.iter().enumerate();
                    each.map(|(i, c)| c.filter(|_| shown.contains(a.at(i))))
                        .collect()
                })
                .collect();
            let rest: Vec<Rgb> = of.iter().flatten().flatten().copied().collect();
            if room.is_empty() {
                let row = &sources[0].1;
                let why = "the dyes of this look change every color, so none is left for what no \
                           dye changes. Use no dye areas, or make all of them white"
                    .to_owned();
                let more = tables.iter().rfind(|t| !t.alone).or(tables.last());
                return Err(Error::source(more.map_or(row.at, |t| t.at), why));
            }
            let most = self.colors(room.len());
            let sizes = ROOM.iter().map(|n| self.colors(n / BLOCK as usize));
            let sizes: BTreeSet<usize> = sizes.map(|n| n.min(most)).collect();
            let sizes: Vec<usize> = sizes.into_iter().collect();
            let colors = reduce::colors(&rest, &sizes);
            room.truncate(colors.len().div_ceil(self.colors(1)));
            room.sort_unstable();
            let each = self.colors(1);
            let places: Vec<usize> = (room.iter())
                .flat_map(|k| k * each..(k + 1) * each)
                .collect();
            for (at, c) in places.iter().zip(&colors) {
                palette[*at] = *c;
            }
            for (own, ((_, _, p, _), of)) in own.iter_mut().zip(sources.iter().zip(&of)) {
                let nearest = reduce::place(p.picture.width as usize, of, &colors);
                for ((own, n), c) in own.iter_mut().zip(nearest).zip(of) {
                    if c.is_some() {
                        *own = places[n];
                    }
                }
            }
            let mut blocks = [false; BLOCKS];
            for k in room {
                blocks[k] = true;
            }
            rooms.push((limbs, blocks));
        }
        let mut painted = Vec::new();
        for ((id, row, a, _), own) in sources.iter().zip(own) {
            // See-through: a surface that cuts out leaves the palette's first entries out.
            let own = own.into_iter().zip(&a.rest);
            let entries: Vec<usize> = own.map(|(e, c)| c.map_or(0, |_| e)).collect();
            painted.push((*id, *row, a.picture.clone(), entries));
        }
        for (n, ramp) in ramps.iter().enumerate() {
            let shades = ramp.shades();
            let mut sums = vec![([0.0f64; 3], 0.0f64); shades.len()];
            let pictures = (sources.iter().zip(&lights)).zip(plan.of.iter().zip(&mut painted));
            for (((_, _, a, _), lights), (of, (_, _, _, entries))) in pictures {
                let its = lights.iter().zip(of);
                let its: Vec<Option<f32>> = its.map(|(l, of)| l.filter(|_| *of == n)).collect();
                let steps = reduce::steps(a.picture.width as usize, &its, ramp.last(), &shades);
                let each = entries.iter_mut().zip(steps).zip(a.dyed.iter().zip(&its));
                for ((e, step), (c, its)) in each {
                    if let (Some(c), Some(_)) = (c, its) {
                        let (sum, n) = &mut sums[step];
                        *sum = [0, 1, 2].map(|k| sum[k] + f64::from(c[k]));
                        *n += 1.0;
                        *e = ramp.first() + usize::from(shades[step]);
                    }
                }
            }
            for (shade, c) in shades.iter().zip(between(&sums)) {
                palette[ramp.first() + usize::from(*shade)] = c;
            }
        }
        let palette: Vec<u32> = (palette.iter())
            .map(|[r, g, b]| u32::from_be_bytes([255, *r, *g, *b]))
            .collect();
        let palette = Rc::new(palette);
        let mut set = None;
        for (id, row, picture, entries) in painted {
            let own = RecordRef::Symbol(row.item.own().unwrap_or_default().to_owned());
            let own_set = self.over.resolve(row.at, Kind::PaletteSet, &own)?;
            set.get_or_insert(own_set);
            let entry = |e| u16::try_from(e).unwrap_or(0);
            let made = Painted {
                picture,
                entries: entries.into_iter().map(entry).collect(),
                category: row.item.category,
                palette: self.over.resolve(row.at, Kind::Palette, &own)?,
                own: Some((Rc::clone(&palette), own_set)),
            };
            out.pictures.insert(id, made);
        }
        if let Some(set) = set {
            for (n, t) in tables.iter().enumerate() {
                // The colors of the places its limbs show, and of what nothing is known to show.
                let its = |l: &BTreeSet<usize>| l.is_empty() || !l.is_disjoint(&t.limbs);
                let mut room = [false; BLOCKS];
                for (_, of) in rooms.iter().filter(|(l, _)| its(l)) {
                    for k in 0..BLOCKS {
                        room[k] |= of[k];
                    }
                }
                let its = plan.stretches.iter().zip(&ramps);
                let its = its.filter(|((_, tables), _)| tables.contains(&n));
                let mut dyed = [false; BLOCKS];
                its.flat_map(|(_, r)| r.blocks())
                    .for_each(|k| dyed[k] = true);
                let wears = Wears {
                    dyed,
                    room,
                    set,
                    alone: t.alone,
                };
                out.tables.insert(t.table.id.raw(), wears);
            }
        }
        Ok(())
    }

    /// The records of the painted pictures, of the image textures that hold one, and of `tables` as
    /// they wear them.
    fn made(&self, tables: &[Table<'_>], colored: &Colored) -> Result<Vec<Made>, Error> {
        let era = self.over.era;
        let mut out = Vec::new();
        let mut put = |at: &Loc, id: u32, records: Result<Records, AssetError>| {
            let records = records.map_err(|e| {
                let files = files_of(era);
                Error::source(at, format!("{id:#010X} cannot be written in {files}: {e}"))
            })?;
            out.extend(records.into_iter().map(|(id, bytes)| {
                let was = (self.over.record)(id);
                Made {
                    id,
                    bytes,
                    version: was.map_or(NEW_RECORD_VERSION, |(_, version)| version),
                    clothing: true,
                }
            }));
            Ok::<_, Error>(())
        };
        for (id, p) in &self.pictures {
            if let Some(records) = colored.picture(era, *id) {
                put(p.at, *id, records)?;
            }
        }
        if era.container_era() == ContainerEra::Classic {
            for (id, (at, levels)) in &self.textures {
                let first = levels.first().copied().unwrap_or(0);
                if let Some(record) = colored.texture(era, *id, first) {
                    put(at, *id, record)?;
                }
            }
        }
        for t in tables {
            if let Some(table) = colored.table(&t.table) {
                let bytes = table.encode_for(era).map(|b| vec![(table.id, b)]);
                put(t.at, table.id.raw(), bytes)?;
            }
        }
        Ok(out)
    }
}

/// A picture's pixels: each in the dyed area, in the rest, or in neither when it is see-through.
#[derive(Clone, Debug)]
struct Pixels {
    picture: Rgba,
    dyed: Vec<Option<Rgb>>,
    rest: Vec<Option<Rgb>>,
}

impl Pixels {
    fn read(files: &dyn Resources, at: &Loc, item: &NewPicture) -> Result<Self, Error> {
        let of = |path: &Path| {
            let (width, height, pixels) = read_picture(files, at, path)?;
            Ok::<_, Error>(Rgba {
                width,
                height,
                pixels,
            })
        };
        let (picture, dye) = match &item.source {
            Source::File { picture, dye } => (of(picture)?, dye),
            Source::Model { picture, dye } => (picture.clone(), dye),
            Source::Body => {
                return Ok(Self {
                    picture: body(0).picture,
                    dyed: Vec::new(),
                    rest: Vec::new(),
                })
            }
        };
        let mask = of(dye)?;
        if (mask.width, mask.height) != (picture.width, picture.height) {
            let why = format!(
                "{} is {} x {}, and the picture it is for {} x {}: a dye picture is as large as its \
                 picture",
                dye.display(),
                mask.width,
                mask.height,
                picture.width,
                picture.height
            );
            return Err(Error::source(at, why));
        }
        let each = |p: &Rgba, f: &dyn Fn([u8; 4]) -> bool| -> Vec<bool> {
            p.pixels.as_chunks::<4>().0.iter().map(|p| f(*p)).collect()
        };
        // A palette has no half-dyed colors, so a soft edge is cut at its middle. The game smooths
        // the texture where it draws it, and the cut with it.
        let white = each(&mask, &|[r, g, b, a]| {
            reduce::light([r, g, b]) * f32::from(a) >= 127.5 * 255.0
        });
        let seen = each(&picture, &|p| p[3] >= 128);
        let area = |of: bool| -> Vec<Option<Rgb>> {
            let pixels = picture.pixels.as_chunks::<4>().0.iter();
            (pixels.zip(&white).zip(&seen))
                .map(|((p, white), seen)| (*seen && *white == of).then_some([p[0], p[1], p[2]]))
                .collect()
        };
        let (dyed, rest) = (area(true), area(false));
        if !dyed.iter().any(Option::is_some) {
            let why = format!(
                "nothing in {} is white, so no dye colors anything",
                dye.display()
            );
            return Err(Error::source(at, why));
        }
        Ok(Self {
            picture,
            dyed,
            rest,
        })
    }
}

/// Which shade a dyed pixel takes for how light it is.
struct Shades {
    middle: f32,
    below: f32,
    above: f32,
}

impl Shades {
    fn new<'c>(pixels: impl Iterator<Item = &'c Rgb>) -> Self {
        let mut all: Vec<f32> = pixels.map(|c| reduce::light(*c)).collect();
        all.sort_by(f32::total_cmp);
        let at = |share: usize| {
            let last = all.len().saturating_sub(1);
            all.get(last * share / 1000).copied().unwrap_or(0.0)
        };
        let (middle, top) = (at(500), at(998));
        // As light beside the middle as in the picture, unless its lightest wouldn't fit.
        let below = (MIDDLE / middle.max(1.0)).min(STEEPEST);
        let left = LIGHTEST - middle * below;
        let above = (left / (top - middle).max(1.0)).min(below);
        Self {
            middle,
            below,
            above,
        }
    }

    fn of(&self, light: f32) -> f32 {
        let shade = if light <= self.middle {
            light * self.below
        } else {
            self.middle * self.below + (light - self.middle) * self.above
        };
        shade.clamp(0.0, LIGHTEST)
    }
}

/// The color of each shade: the middle of the pixels that take it; for one that none does, what is
/// between those beside it.
fn between(sums: &[([f64; 3], f64)]) -> Vec<Rgb> {
    let own = |i: usize| {
        let (sum, n) = sums[i];
        (n > 0.0).then(|| sum.map(|s| s / n))
    };
    let taken: Vec<usize> = (0..sums.len()).filter(|i| own(*i).is_some()).collect();
    let byte = |v: f64| {
        let v = dereth_primitives::num::to_i32_f64(v.round()).clamp(0, 255);
        u8::try_from(v).unwrap_or(0)
    };
    (0..sums.len())
        .map(|i| {
            let low = taken.iter().rev().find(|t| **t <= i).or(taken.first());
            let high = taken.iter().find(|t| **t >= i).or(taken.last());
            let (Some(low), Some(high)) = (low, high) else {
                return [0, 0, 0];
            };
            let (Some(a), Some(b)) = (own(*low), own(*high)) else {
                return [0, 0, 0];
            };
            #[allow(clippy::cast_precision_loss)]
            let t = if high > low && (*low..*high).contains(&i) {
                (i - low) as f64 / (high - low) as f64
            } else {
                0.0
            };
            [0, 1, 2].map(|k| byte(a[k] + (b[k] - a[k]) * t))
        })
        .collect()
}
