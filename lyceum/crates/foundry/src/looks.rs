//! What each spawn is drawn as: its weenie at its size and in its clothing.
//!
//! The editor stands a spawn in its landblock as a fixed object, whose record holds a model and a
//! place and nothing more. A weenie of another size than its setup's, or one whose clothing
//! changes the setup's parts, is therefore given a **stand-in**: the setup written again under an
//! id of its own, its parts swapped and everything in it made larger or smaller. The view, a
//! click, a dragged spawn's outline and the flying camera's collision all read that one record.
//! What a record can't hold, each part's texture swaps and palette, is kept beside it for the
//! view to draw the parts with ([`Session::worn_by_models`]).
//!
//! A look is what the server's own tools make ([`crate::dresser`]) of what the SQL says of the
//! weenie ([`LookFacts`]) and of what its create list always wields. Until they have answered, a
//! spawn is drawn as it was, or plain ([`plain`]), as it is where no tools answer. Stand-ins are
//! the editor's own: they are written to its scratch overlay alone, never by a build.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use dereth_animation::data::AnimAssets;
use dereth_animation::parts::{
    AnimPartChange, ObjDesc, PaletteRange, PartArray, SurfaceOverrides, TextureMapChange,
};
use dereth_animation::seq::Sequence;
use dereth_assets::motion::ClothingTable;
use dereth_assets::tables::CharGen;
use dereth_assets::{Animation, Decode, Setup};
use dereth_dat::{DbType, ModernDat, RetailDatStore};
use dereth_primitives::shape::Sphere;
use dereth_primitives::{DataId, Vec3};
use dereth_rules::appearance::{id, Look, LookFiles, OwnChanges, Properties, Wield};
use dereth_scene::preview::{
    add_anim_part_change, add_subpalette, add_texture_map_change, build_obj_desc,
};
use dereth_world_data::anim_assets::DatAnimAssets;

use crate::compile::{Records, Staged, NEW_RECORD_VERSION};
use crate::dresser::{self, Dresser, Question, Reply};
use crate::edit::{token_symbol, Session, Weenie};
use crate::sql_ids::{self, Row, WeenieFacts};

/// A create list row's destination bits: wielded, and chosen by chance.
const WIELD: u32 = 2;
const TREASURE: u32 = 8;

/// The properties a look reads, by the table that holds each, but those [`WeenieFacts`] keeps for
/// others too: the setup, the clothing table, the base palette and where it may be worn.
const NUMBERS: [(Kind, &[u32]); 4] = [
    (
        Kind::Int,
        &[
            id::ITEM_TYPE,
            id::PALETTE_TEMPLATE,
            id::CLOTHING_PRIORITY,
            id::ARMOR_LEVEL,
            id::GENDER,
            id::HERITAGE,
            id::HAIR_STYLE,
        ],
    ),
    (Kind::Float, &[id::SHADE, id::DEFAULT_SCALE]),
    (
        Kind::DataId,
        &[
            id::EYES_TEXTURE,
            id::NOSE_TEXTURE,
            id::MOUTH_TEXTURE,
            id::DEFAULT_EYES_TEXTURE,
            id::DEFAULT_NOSE_TEXTURE,
            id::DEFAULT_MOUTH_TEXTURE,
            id::HAIR_PALETTE,
            id::EYES_PALETTE,
            id::SKIN_PALETTE,
            id::HEAD_OBJECT,
        ],
    ),
    (Kind::Bool, &[id::TOP_LAYER_PRIORITY]),
];
const STRINGS: [u32; 2] = [id::SEX, id::HERITAGE_NAME];

/// Which of a weenie's property tables a number is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Int,
    Float,
    DataId,
    Bool,
}

/// What a weenie's create list always wields: a row's class as the SQL writes it (a pack's own by
/// its symbol in full once its pack is known), its color scheme and its shade.
#[derive(Clone, Debug, PartialEq)]
struct Wielded {
    class: String,
    palette: i32,
    shade: f32,
    treasure: bool,
}

/// What the SQL says of a weenie's look beyond what [`WeenieFacts`] keeps for others too: its
/// size, the properties a server dresses it by, its own part, texture and palette changes, and
/// what its create list always wields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LookFacts {
    /// Ints, floats, data ids and bools; an `f64` holds each of them as it is.
    numbers: Vec<(Kind, u32, f64)>,
    strings: Vec<(u32, String)>,
    own: OwnChanges,
    wields: Vec<Wielded>,
}

impl LookFacts {
    fn number(&self, kind: Kind, id: u32) -> Option<f64> {
        self.numbers
            .iter()
            .find(|(k, i, _)| (*k, *i) == (kind, id))
            .map(|(_, _, v)| *v)
    }

    /// These facts with the classes of a pack's own weenies named by their symbols in full, as
    /// pack `pack`'s SQL writes them.
    fn in_pack(mut self: Arc<Self>, pack: &str) -> Arc<Self> {
        if self.wields.iter().any(|w| w.class.starts_with("{{")) {
            for w in &mut Arc::make_mut(&mut self).wields {
                if let Some(s) = token_symbol(pack, &w.class) {
                    w.class = s;
                }
            }
        }
        self
    }
}

/// A row's column as a number, its bits kept whatever its sign.
fn bits(row: &Row<'_>, column: &str) -> Option<u32> {
    let v = row.get(column)?;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    sql_ids::number(v).or_else(|| v.trim().parse::<i64>().ok().map(|n| n as u32))
}

/// What `row`, of the weenie `out` is of, says of its look.
pub(crate) fn fact(out: &mut WeenieFacts, row: &Row<'_>) {
    let kind = match row.table {
        "weenie_properties_int" => Kind::Int,
        "weenie_properties_float" => Kind::Float,
        "weenie_properties_d_i_d" => Kind::DataId,
        "weenie_properties_bool" => Kind::Bool,
        "weenie_properties_string" => {
            let ty = bits(row, "type").filter(|t| STRINGS.contains(t));
            if let (Some(ty), Some(v)) = (ty, row.get("value")) {
                let strings = &mut look_of(out).strings;
                strings.retain(|(t, _)| *t != ty);
                strings.push((ty, sql_ids::unquote_string(v)));
            }
            return;
        }
        table => {
            changes(out, table, row);
            return;
        }
    };
    let Some(ty) =
        bits(row, "type").filter(|t| NUMBERS.iter().any(|(k, ids)| *k == kind && ids.contains(t)))
    else {
        return;
    };
    let Some(v) = row.get("value").and_then(|v| match kind {
        Kind::Bool => Some(f64::from(u8::from(sql_ids::truth(v)))),
        Kind::DataId => sql_ids::number(v).map(f64::from),
        // Bits written as an unsigned number are the same bits.
        Kind::Int => bits(row, "value").map(|n| f64::from(n.cast_signed())),
        Kind::Float => v.trim().parse().ok(),
    }) else {
        return;
    };
    let numbers = &mut look_of(out).numbers;
    numbers.retain(|(k, t, _)| (*k, *t) != (kind, ty));
    numbers.push((kind, ty, v));
}

/// What a row of the weenie's own changes, or of its create list, says of its look.
fn changes(out: &mut WeenieFacts, table: &str, row: &Row<'_>) {
    let byte = |c: &str| u8::try_from(bits(row, c).unwrap_or(0) & 0xFF).unwrap_or(0);
    let half = |c: &str| u16::try_from(bits(row, c).unwrap_or(0) & 0xFFFF).unwrap_or(0);
    let whole = |c: &str| bits(row, c).unwrap_or(0);
    match table {
        "weenie_properties_anim_part" => look_of(out)
            .own
            .parts
            .push((byte("index"), whole("animation_Id"))),
        "weenie_properties_texture_map" => {
            look_of(out)
                .own
                .textures
                .push((byte("index"), whole("old_Id"), whole("new_Id")));
        }
        "weenie_properties_palette" => look_of(out).own.palettes.push((
            whole("sub_Palette_Id"),
            half("offset"),
            half("length"),
        )),
        "weenie_properties_create_list" => {
            let destination = whole("destination_Type");
            let shade: f32 = row
                .get("shade")
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0.0);
            let treasure = destination & TREASURE != 0;
            // A treasure row with a chance is made by chance: what is always worn is drawn.
            if destination & WIELD == 0 || (treasure && shade != 0.0) {
                return;
            }
            let Some(class) = row.get("weenie_Class_Id").map(str::trim) else {
                return;
            };
            if sql_ids::number(class) == Some(0) {
                return;
            }
            look_of(out).wields.push(Wielded {
                class: class.to_owned(),
                palette: whole("palette").cast_signed(),
                shade,
                treasure,
            });
        }
        _ => {}
    }
}

fn look_of(f: &mut WeenieFacts) -> &mut LookFacts {
    Arc::make_mut(f.look.get_or_insert_with(Arc::default))
}

/// The tables beside [`WeenieFacts`]' own whose rows say something of a look.
pub(crate) const TABLES: [&str; 4] = [
    "weenie_properties_anim_part",
    "weenie_properties_texture_map",
    "weenie_properties_palette",
    "weenie_properties_create_list",
];

/// `f`, read from pack `pack`'s SQL, with what it wields named in full.
pub(crate) fn in_pack(f: &mut WeenieFacts, pack: &str) {
    f.look = f.look.take().map(|l| l.in_pack(pack));
}

/// What `more`, read from another of a pack's files, says of a weenie's look put over what `f`
/// says: what it writes of its own, and all else `f` keeps.
pub(crate) fn merge(f: &mut WeenieFacts, more: Option<Arc<LookFacts>>) {
    let Some(more) = more else { return };
    if f.look.is_none() {
        f.look = Some(more);
        return;
    }
    let l = look_of(f);
    for (k, t, v) in &more.numbers {
        l.numbers.retain(|(a, b, _)| (a, b) != (k, t));
        l.numbers.push((*k, *t, *v));
    }
    for (t, v) in &more.strings {
        l.strings.retain(|(a, _)| a != t);
        l.strings.push((*t, v.clone()));
    }
    l.own.parts.extend(&more.own.parts);
    l.own.textures.extend(&more.own.textures);
    l.own.palettes.extend(&more.own.palettes);
    l.wields.extend(more.wields.iter().cloned());
}

/// A weenie's properties as its facts have them.
struct Facts<'a>(&'a WeenieFacts);

impl Facts<'_> {
    fn number(&self, kind: Kind, id: u32) -> Option<f64> {
        self.0.look.as_ref()?.number(kind, id)
    }
}

impl Properties for Facts<'_> {
    fn int(&self, id: u32) -> Option<i32> {
        if id == id::VALID_LOCATIONS {
            return self.0.locations.map(u32::cast_signed);
        }
        #[allow(clippy::cast_possible_truncation)] // held as the int it was read as
        self.number(Kind::Int, id).map(|v| v as i32)
    }

    fn float(&self, id: u32) -> Option<f64> {
        self.number(Kind::Float, id)
    }

    fn data_id(&self, id: u32) -> Option<u32> {
        match id {
            id::SETUP => self.0.setup,
            id::CLOTHING_BASE => self.0.clothing_base,
            id::PALETTE_BASE => self.0.palette_base,
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // held as the id it was read as
            _ => self.number(Kind::DataId, id).map(|v| v as u32),
        }
    }

    fn bool(&self, id: u32) -> Option<bool> {
        self.number(Kind::Bool, id).map(|v| v != 0.0)
    }

    fn string(&self, id: u32) -> Option<String> {
        let strings = &self.0.look.as_ref()?.strings;
        strings
            .iter()
            .find(|(t, _)| *t == id)
            .map(|(_, v)| v.clone())
    }
}

/// The look `f` says its weenie has.
#[must_use]
pub fn look(f: &WeenieFacts) -> Look {
    let own = f.look.as_ref().map(|l| l.own.clone()).unwrap_or_default();
    Look::of(f.kind.unwrap_or(0), &Facts(f), own)
}

/// What the create list of the weenie `f` is of always wields, as the server makes each piece, in
/// the list's order: each class as the SQL writes it read by `item`. A piece `item` has nothing
/// of is left out.
pub fn wields<'a>(
    f: &WeenieFacts,
    item: &mut dyn FnMut(&str) -> Option<&'a WeenieFacts>,
) -> Vec<Wield> {
    f.look
        .iter()
        .flat_map(|l| &l.wields)
        .filter_map(|w| {
            let i = item(&w.class)?;
            Some(Wield::of(i.kind.unwrap_or(0), &Facts(i)).made(w.palette, w.shade, w.treasure))
        })
        .collect()
}

/// A weenie's size: 1 where the SQL gives none, or none a thing can have.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // a size
pub fn size(f: &WeenieFacts) -> f32 {
    Facts(f)
        .float(id::DEFAULT_SCALE)
        .map(|s| s as f32)
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0)
}

/// A clothing table read, and the color scheme its file lists first.
type Table = Option<(Arc<ClothingTable>, Option<u32>)>;

/// The data files a look is read from: `store`'s clothing tables, palette sets, setups and
/// character creation table, each read once.
pub struct DatFiles {
    records: dresser::Records,
    tables: RefCell<HashMap<u32, Table>>,
    sets: RefCell<HashMap<u32, Vec<u32>>>,
    setups: RefCell<HashMap<u32, Vec<u32>>>,
    palettes: RefCell<HashMap<u32, Option<Arc<Vec<u32>>>>>,
    char_gen: OnceCell<Option<CharGen>>,
}

impl std::fmt::Debug for DatFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatFiles")
            .field("tables", &self.tables.borrow().len())
            .finish_non_exhaustive()
    }
}

impl DatFiles {
    #[must_use]
    pub fn new(store: Arc<RetailDatStore>) -> Self {
        Self::of(dresser::Records::new(store))
    }

    /// The files whose records are `records`.
    #[must_use]
    pub fn of(records: dresser::Records) -> Self {
        Self {
            records,
            tables: RefCell::default(),
            sets: RefCell::default(),
            setups: RefCell::default(),
            palettes: RefCell::default(),
            char_gen: OnceCell::new(),
        }
    }

    /// The files read.
    #[must_use]
    pub fn store(&self) -> &Arc<RetailDatStore> {
        self.records.store()
    }

    /// The same records, as a look is asked with them.
    #[must_use]
    pub fn records(&self) -> &dresser::Records {
        &self.records
    }

    /// Record `id`, decoded in its files' layout, and its bytes.
    fn read<T: Decode>(&self, kind: DbType, id: u32) -> Option<(T, Vec<u8>)> {
        let bytes = self.records.read(kind, id)?;
        let era = self.store().era_of(DataId(id));
        let v = T::decode_payload_in(era, DataId(id), &bytes).ok()?;
        Some((v, bytes))
    }

    /// Read `records` in the place of the store's.
    fn read_over(&mut self, records: BTreeMap<u32, Arc<[u8]>>) {
        *self = Self::of(dresser::Records::with(Arc::clone(self.store()), records));
    }

    fn table(&self, id: u32) -> Table {
        if let Some(t) = self.tables.borrow().get(&id) {
            return t.clone();
        }
        let t = self
            .read::<ClothingTable>(DbType::Clothing, id)
            .map(|(t, bytes)| {
                let first =
                    ClothingTable::palette_template_order(&bytes).and_then(|o| o.first().copied());
                (Arc::new(t), first)
            });
        self.tables.borrow_mut().insert(id, t.clone());
        t
    }

    /// Palette `id`'s colors, each `0xAARRGGBB`; `None` for one the files do not have.
    #[must_use]
    pub fn palette(&self, id: u32) -> Option<Arc<Vec<u32>>> {
        if let Some(p) = self.palettes.borrow().get(&id) {
            return p.clone();
        }
        let p = self
            .read::<dereth_assets::material::Palette>(DbType::Palette, id)
            .map(|(p, _)| Arc::new(p.colors_argb));
        self.palettes.borrow_mut().insert(id, p.clone());
        p
    }
}

impl LookFiles for DatFiles {
    fn clothing(&self, id: u32) -> Option<Arc<ClothingTable>> {
        self.table(id).map(|(t, _)| t)
    }

    fn first_palette_template(&self, id: u32) -> Option<u32> {
        self.table(id).and_then(|(_, f)| f)
    }

    fn palette_set(&self, id: u32) -> Vec<u32> {
        if let Some(s) = self.sets.borrow().get(&id) {
            return s.clone();
        }
        let s: Vec<u32> = self
            .read::<dereth_assets::material::PaletteSet>(DbType::PalSet, id)
            .map(|(s, _)| s.palette_ids.iter().map(|p| p.0).collect())
            .unwrap_or_default();
        self.sets.borrow_mut().insert(id, s.clone());
        s
    }

    fn setup_parts(&self, id: u32) -> Vec<u32> {
        if let Some(s) = self.setups.borrow().get(&id) {
            return s.clone();
        }
        let s: Vec<u32> = self
            .read::<Setup>(DbType::Setup, id)
            .map(|(s, _)| s.parts.iter().map(|p| p.0).collect())
            .unwrap_or_default();
        self.setups.borrow_mut().insert(id, s.clone());
        s
    }

    fn char_gen(&self) -> Option<&CharGen> {
        self.char_gen
            .get_or_init(|| {
                self.read::<CharGen>(DbType::CharGen, 0x0E00_0002)
                    .map(|(c, _)| c)
            })
            .as_ref()
    }
}

/// The files looks are worked out from, and the same files as the client dresses an object's
/// parts from them.
#[derive(Debug)]
struct Files {
    look: DatFiles,
    parts: DatAnimAssets,
}

/// What each part of a model wears: its texture swaps and palette, `None` for one that keeps its
/// own.
pub type Worn = Arc<[Option<SurfaceOverrides>]>;

/// What a weenie's drawing was worked out from: compared with what the SQL says now before it is
/// worked out again.
#[derive(Clone, Debug, PartialEq)]
struct From {
    setup: Option<u32>,
    kind: Option<u32>,
    clothing_base: Option<u32>,
    palette_base: Option<u32>,
    locations: Option<u32>,
    look: Option<Arc<LookFacts>>,
}

impl From {
    fn of(f: &WeenieFacts) -> Self {
        Self {
            setup: f.setup,
            kind: f.kind,
            clothing_base: f.clothing_base,
            palette_base: f.palette_base,
            locations: f.locations,
            look: f.look.clone(),
        }
    }
}

#[derive(Debug)]
struct Known {
    /// The [`Drawing::round`] it was last found to hold in.
    round: u64,
    from: From,
    wielded: Vec<Option<From>>,
    /// The setup's record, where a pack made it.
    made: Option<Arc<[u8]>>,
    drawn: DataId,
    /// Whether the server's tools have yet to say what it looks like: `drawn` is what it was.
    waits: bool,
}

/// The stand-ins made so far. An id is never given to another record while the session lasts: the
/// view keeps what it read of a model by its id.
#[derive(Debug, Default)]
struct StandIns {
    /// Each by its record (its id left 0) and what its parts wear.
    by_content: HashMap<Vec<u8>, DataId>,
    records: BTreeMap<u32, Staged>,
    /// The animation each plays, where it has one of its own size.
    plays: HashMap<DataId, u32>,
    worn: Arc<HashMap<DataId, Worn>>,
}

/// What the session's spawns are drawn as.
#[derive(Debug, Default)]
pub(crate) struct Drawing {
    files: Option<Files>,
    /// What says what each wears.
    dresser: Arc<Dresser>,
    /// Whether any look drawn since it was last asked still waits.
    waits: bool,
    round: u64,
    known: HashMap<Weenie, Known>,
    stand_ins: StandIns,
}

impl Drawing {
    /// The SQL or a pack's models changed: what each weenie is drawn as is looked at again when
    /// it is next wanted.
    pub(crate) fn changed(&mut self) {
        self.round += 1;
    }
}

/// The description of palette `palette` with the palette ranges `(palette, offset, length)`, the
/// texture changes `(part, old, new)` and the part changes `(part, model)`, as the client has it
/// once it has read them: each is added to those before it, and takes the place of one it
/// replaces.
pub(crate) fn description(
    palette: u32,
    ranges: impl Iterator<Item = (u32, u32, u32)>,
    textures: impl Iterator<Item = (u8, u32, u32)>,
    parts: impl Iterator<Item = (u8, u32)>,
) -> ObjDesc {
    let mut od = ObjDesc {
        palette_id: DataId(palette),
        ..ObjDesc::default()
    };
    for (palette, offset, length) in ranges {
        add_subpalette(
            &mut od,
            PaletteRange {
                palette_set: DataId(palette),
                offset,
                // Sent in a byte, the whole palette's length is 0.
                length: if length == 0 { 256 } else { length },
            },
        );
    }
    for (part, old, new) in textures {
        add_texture_map_change(
            &mut od,
            TextureMapChange {
                part_index: u32::from(part),
                old_texture: DataId(old),
                new_texture: DataId(new),
            },
        );
    }
    for (part, model) in parts {
        add_anim_part_change(
            &mut od,
            AnimPartChange {
                part_index: u32::from(part),
                part_id: DataId(model),
            },
        );
    }
    od
}

/// Dresses `out`, a description of the body `setup`, in `table` and its color `scheme`, as
/// [`build_obj_desc`] does. Scheme 0 of a pack's table is its own colors. The rule for making a
/// character takes 0 for no color at all, so here they are laid on as any other scheme.
pub fn dress(
    table: &ClothingTable,
    setup: DataId,
    scheme: u32,
    shade: f64,
    palettes: &mut dyn FnMut(DataId) -> Vec<DataId>,
    out: &mut ObjDesc,
) -> bool {
    const OWN: u32 = u32::MAX;
    match table.palette_templates.get(&0).filter(|_| scheme == 0) {
        None => build_obj_desc(table, setup, scheme, shade, palettes, out),
        Some(own) => {
            let table = ClothingTable {
                palette_templates: BTreeMap::from([(OWN, own.clone())]),
                ..table.clone()
            };
            build_obj_desc(&table, setup, OWN, shade, palettes, out)
        }
    }
}

/// Look `l` in the parts of its own, for where no server says what it wears: a creature in its
/// setup's parts and its own changes, and anything else in its clothing look, as the client dresses
/// a body in a clothing table.
#[must_use]
pub fn plain(l: &Look, files: &dyn LookFiles) -> ObjDesc {
    let ranges = l.own.palettes.iter();
    let mut od = description(
        l.palette_base.unwrap_or(0),
        ranges.map(|(p, offset, length)| (*p, u32::from(*offset), u32::from(*length))),
        l.own.textures.iter().copied(),
        l.own.parts.iter().copied(),
    );
    let clothing = l.clothing_base.filter(|_| !l.is_creature());
    if let (Some(table), Some(setup)) = (clothing.and_then(|t| files.clothing(t)), l.setup) {
        let scheme = l.palette_template.and_then(|t| u32::try_from(t).ok());
        dress(
            &table,
            DataId(setup),
            scheme.unwrap_or(0),
            l.shade.unwrap_or(0.0),
            &mut |set| {
                files
                    .palette_set(set.raw())
                    .into_iter()
                    .map(DataId)
                    .collect()
            },
            &mut od,
        );
    }
    od
}

/// `setup`'s parts dressed as the client dresses them in the description `d`: each part's model,
/// and what it wears. `None` where the description changes nothing, or the setup's parts will not
/// load.
fn dressed(
    files: &Files,
    setup: DataId,
    d: &ObjDesc,
) -> Option<Vec<(DataId, Option<SurfaceOverrides>)>> {
    if d.part_changes.is_empty() && d.texture_changes.is_empty() && d.subpalettes.is_empty() {
        return None;
    }
    let record = files.parts.setup(setup)?;
    let mut array = PartArray::create_setup(record, true, &mut Sequence::new(), &files.parts)?;
    array.do_obj_desc_changes_from_default_with(d, &files.parts);
    Some(
        array
            .parts
            .into_iter()
            .map(|p| (p.gfxobj_id, p.surface_overrides))
            .collect(),
    )
}

/// `s` made `by` times its size.
fn scale_setup(s: &mut Setup, by: f32) {
    let to = |v: &mut Vec3| *v = Vec3::new(v.x * by, v.y * by, v.z * by);
    let ball = |b: &mut Sphere| {
        *b = Sphere::new(
            Vec3::new(b.center.x * by, b.center.y * by, b.center.z * by),
            b.radius * by,
        );
    };
    let n = s.parts.len();
    let own = s.default_scale.get_or_insert_with(Vec::new);
    own.resize(n, Vec3::new(1.0, 1.0, 1.0));
    own.iter_mut().for_each(to);
    s.flags |= 2;
    let places = s.holding_locations.values_mut();
    for l in places.chain(s.connection_points.values_mut()) {
        to(&mut l.frame.origin);
    }
    for f in s.placement_frames.values_mut().flat_map(|p| &mut p.frames) {
        to(&mut f.origin);
    }
    for c in &mut s.cylspheres {
        to(&mut c.low_pt);
        c.radius *= by;
        c.height *= by;
    }
    s.spheres.iter_mut().for_each(ball);
    for v in [
        &mut s.height,
        &mut s.radius,
        &mut s.step_up_height,
        &mut s.step_down_height,
    ] {
        *v *= by;
    }
    ball(&mut s.sorting_sphere);
    ball(&mut s.selection_sphere);
    for l in s.lights.values_mut() {
        to(&mut l.frame.origin);
    }
}

/// What the parts wear, in words, for telling one stand-in from another.
fn words(worn: &[Option<SurfaceOverrides>], out: &mut Vec<u8>) {
    let mut put = |v: usize| out.extend(u32::try_from(v).unwrap_or(u32::MAX).to_le_bytes());
    let id = |d: DataId| usize::try_from(d.raw()).unwrap_or(0);
    for w in worn {
        let Some(w) = w else {
            put(0);
            continue;
        };
        put(1);
        put(w.texture_maps.len());
        for (a, b) in &w.texture_maps {
            put(id(*a));
            put(id(*b));
        }
        put(w.shift_palette.map_or(0, id));
        put(w.subpalettes.len());
        for r in &w.subpalettes {
            put(id(r.palette_set));
            put(usize::try_from(r.offset).unwrap_or(0));
            put(usize::try_from(r.length).unwrap_or(0));
        }
    }
}

impl StandIns {
    /// The stand-in for setup `s` with parts `parts` at size `by`, each part wearing what `worn`
    /// says: the one made for the same before, else a new one. `free` says whether the world
    /// leaves an id unused, and `animation` reads one. `None` where the files of `era` can't be
    /// written, or no id is left.
    fn of(
        &mut self,
        mut s: Setup,
        by: f32,
        worn: Vec<Option<SurfaceOverrides>>,
        era: dereth_primitives::EraId,
        free: &dyn Fn(DataId) -> bool,
        animation: &dyn Fn(DataId) -> Option<Animation>,
    ) -> Option<DataId> {
        if by != 1.0 {
            scale_setup(&mut s, by);
        }
        s.id = DataId(0);
        let mut content = s.encode_for(era).ok()?;
        let record = content.len();
        words(&worn, &mut content);
        // The size too: the record holds the animation's id, not the size it plays at.
        content.extend(by.to_bits().to_le_bytes());
        if let Some(id) = self.by_content.get(&content) {
            return Some(*id);
        }
        // From the top of the band down, where a land's own records come last.
        let next = |records: &BTreeMap<u32, Staged>, kind: u32| {
            let (first, last) = dereth_dat::bands::land(kind);
            let taken = records
                .range(first..=last)
                .next()
                .map_or(last + 1, |r| *r.0);
            (first..taken).rev().find(|id| free(DataId(*id)))
        };
        let staged = |bytes: Vec<u8>| Staged {
            bytes: bytes.into(),
            version: NEW_RECORD_VERSION,
        };
        let id = next(&self.records, 0x02)?;
        let mut bytes = content[..record].to_vec();
        // The animation its setup plays, whose frames place the parts for a thing of size 1.
        let plays = (by != 1.0)
            .then(|| animation(s.default_anim_id))
            .flatten()
            .and_then(|mut a| {
                let of = next(&self.records, 0x03)?;
                a.id = DataId(of);
                let frames = a.part_frames.iter_mut().flat_map(|f| &mut f.frames);
                for f in frames.chain(a.pos_frames.iter_mut().flatten()) {
                    let o = f.origin;
                    f.origin = Vec3::new(o.x * by, o.y * by, o.z * by);
                }
                Some((of, a.encode()))
            });
        if let Some((of, a)) = plays {
            s.default_anim_id = DataId(of);
            bytes = s.encode_for(era).ok()?;
            self.records.insert(of, staged(a));
            self.plays.insert(DataId(id), of);
        }
        bytes[..4].copy_from_slice(&id.to_le_bytes());
        self.records.insert(id, staged(bytes));
        if worn.iter().any(Option::is_some) {
            Arc::make_mut(&mut self.worn).insert(DataId(id), worn.into());
        }
        self.by_content.insert(content, DataId(id));
        Some(DataId(id))
    }
}

impl Session {
    /// Read the spawns' looks from `store`: the world's files with its imports, and have `dresser`
    /// say what each wears. Without it a spawn is drawn at its size, in its setup's own colors.
    pub fn draw_from(&mut self, store: Arc<RetailDatStore>, dresser: Arc<Dresser>) {
        let d = self.drawing.get_mut();
        d.dresser = dresser;
        d.files = Some(Files {
            look: DatFiles::new(Arc::clone(&store)),
            parts: DatAnimAssets::new(store),
        });
        self.wear_clothing();
    }

    /// Have the spawns' looks read the packs' own clothing as it is compiled now.
    pub(crate) fn wear_clothing(&mut self) {
        let portal = self.compiled().records.get(&ModernDat::Portal);
        let own = self.compiled().clothing_below.keys();
        let own = own
            .filter_map(|id| Some((*id, Arc::clone(&portal?.get(id)?.bytes))))
            .collect();
        let d = self.drawing.get_mut();
        if let Some(files) = &mut d.files {
            files.look.read_over(own);
        }
        d.known.clear();
    }

    /// Whether every look the spawns waited for has come since this was last asked: some may be
    /// drawn as something else now.
    pub fn looks_came(&mut self) -> bool {
        let d = self.drawing.get_mut();
        let came = d.waits && d.dresser.idle();
        d.waits &= !came;
        came
    }

    /// Waits for the looks of every spawn there is, but no longer than `most`.
    pub fn settle_looks(&mut self, most: std::time::Duration) {
        drop(self.spawns());
        self.drawing.get_mut().dresser.settle(most);
    }

    /// What weenie `w` is drawn as: its setup, or the stand-in for it at its size and in its
    /// clothing. `None` for one with no setup, or one the session knows nothing of.
    #[must_use]
    pub fn drawn(&self, w: &Weenie) -> Option<DataId> {
        let facts = match w {
            Weenie::Class(c) => self.facts_of_class(*c)?,
            Weenie::Symbol(s) => self.pack_weenie_facts().get(s)?,
        };
        let setup = DataId(facts.setup?);
        let mut d = self.drawing.borrow_mut();
        let round = d.round;
        if let Some(k) = d.known.get(w).filter(|k| k.round == round && !k.waits) {
            return Some(k.drawn);
        }
        let item = |class: &str| match sql_ids::number(class) {
            Some(c) => self.facts_of_class(c),
            None => self.pack_weenie_facts().get(class),
        };
        let from = From::of(facts);
        let wielded: Vec<Option<From>> = facts
            .look
            .iter()
            .flat_map(|l| &l.wields)
            .map(|w| item(&w.class).map(From::of))
            .collect();
        let made = self
            .compiled()
            .records
            .get(&ModernDat::Portal)
            .and_then(|r| r.get(&setup.raw()))
            .map(|s| Arc::clone(&s.bytes));
        if let Some(k) = d.known.get_mut(w) {
            if k.from == from && k.wielded == wielded && k.made == made && !k.waits {
                k.round = round;
                return Some(k.drawn);
            }
        }
        let Drawing {
            files,
            stand_ins,
            dresser,
            known,
            ..
        } = &mut *d;
        let is = files.as_ref().map(|files| {
            let look = look(facts);
            let wields = if look.is_creature() {
                wields(facts, &mut |c| item(c))
            } else {
                Vec::new()
            };
            let q = Question { look, wields };
            match dresser.ask(&format!("spawn {w:?}"), &q, files.look.records()) {
                Reply::Here(a) => (a.description.clone(), false),
                Reply::NoServer => (plain(&q.look, &files.look), false),
                Reply::Waiting => (plain(&q.look, &files.look), true),
            }
        });
        let waits = is.as_ref().is_some_and(|(_, waits)| *waits);
        // What it was stays until what it is now has come.
        let was = known
            .get(w)
            .filter(|k| waits && k.from.setup == facts.setup && k.made == made)
            .map(|k| k.drawn);
        let drawn = was.unwrap_or_else(|| {
            let is = files.as_ref().zip(is.as_ref().map(|(od, _)| od));
            self.worked_out(facts, setup, is, stand_ins)
                .unwrap_or(setup)
        });
        d.waits |= waits;
        d.known.insert(
            w.clone(),
            Known {
                round,
                from,
                wielded,
                made,
                drawn,
                waits,
            },
        );
        Some(drawn)
    }

    /// Whether weenie `w`, or a thing it always wields, wears one of the clothing tables
    /// `tables`.
    #[must_use]
    pub fn wears(&self, w: &Weenie, tables: &BTreeSet<u32>) -> bool {
        let facts = match w {
            Weenie::Class(c) => self.facts_of_class(*c),
            Weenie::Symbol(s) => self.pack_weenie_facts().get(s),
        };
        let Some(facts) = facts else { return false };
        let of = |f: &WeenieFacts| f.clothing_base.is_some_and(|t| tables.contains(&t));
        let item = |class: &str| match sql_ids::number(class) {
            Some(c) => self.facts_of_class(c),
            None => self.pack_weenie_facts().get(class),
        };
        let mut wields = facts.look.iter().flat_map(|l| &l.wields);
        of(facts) || wields.any(|w| item(&w.class).is_some_and(of))
    }

    /// The stand-in the weenie `f` is of is drawn as, dressed in the description `is` of its look;
    /// `None` where its setup serves as it is.
    fn worked_out(
        &self,
        f: &WeenieFacts,
        setup: DataId,
        is: Option<(&Files, &ObjDesc)>,
        stand_ins: &mut StandIns,
    ) -> Option<DataId> {
        if setup.raw() >> 24 != 0x02 {
            return None;
        }
        let by = size(f);
        let parts = is.and_then(|(files, od)| dressed(files, setup, od));
        if by == 1.0 && parts.is_none() {
            return None;
        }
        let read = |id: DataId| {
            crate::compile::read_compiled(self.compiled(), self.base(), ModernDat::Portal, id.raw())
        };
        let mut s: Setup = self.base().decode(setup, &read(setup)?).ok()?;
        let mut worn = Vec::new();
        if let Some(parts) = parts.filter(|p| p.len() == s.parts.len()) {
            worn.extend(parts.iter().map(|(_, w)| w.clone()));
            let models: Vec<DataId> = parts.into_iter().map(|(m, _)| m).collect();
            if by == 1.0 && models == s.parts && worn.iter().all(Option::is_none) {
                return None;
            }
            s.parts = models;
        }
        stand_ins.of(
            s,
            by,
            worn,
            self.base().era,
            &|id| read(id).is_none(),
            &|id| self.base().decode(id, &read(id)?).ok(),
        )
    }

    /// What the SQL says of server class `c`: a pack's copy of it, else the server's own.
    fn facts_of_class(&self, c: u32) -> Option<&WeenieFacts> {
        self.pack_class_facts()
            .get(&c)
            .or_else(|| self.server_facts(c))
    }

    /// The record of stand-in `id`.
    pub(crate) fn stand_in(&self, id: DataId) -> Option<Vec<u8>> {
        let d = self.drawing.borrow();
        d.stand_ins.records.get(&id.raw()).map(|s| s.bytes.to_vec())
    }

    /// Put the stand-ins among `drawn` in `records`, with what they play.
    pub(crate) fn put_stand_ins(&self, drawn: &BTreeSet<DataId>, records: &mut Records) {
        let d = self.drawing.borrow();
        for id in drawn {
            let ids = std::iter::once(id.raw()).chain(d.stand_ins.plays.get(id).copied());
            for id in ids {
                if let Some(s) = d.stand_ins.records.get(&id) {
                    records
                        .entry(ModernDat::Portal)
                        .or_default()
                        .insert(id, s.clone());
                }
            }
        }
    }

    /// What the parts of each stand-in made so far wear, by the stand-in's id: what a record
    /// can't hold of a spawn's look, for the view to draw them in.
    #[must_use]
    pub fn worn_by_models(&self) -> Arc<HashMap<DataId, Worn>> {
        Arc::clone(&self.drawing.borrow().stand_ins.worn)
    }
}
