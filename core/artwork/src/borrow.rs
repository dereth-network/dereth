//! What a world borrows from another month of the game: the look of a creature of 2010, or an armor
//! of the end of retail, in a world whose own month is June 2003.
//!
//! ```toml
//! # records/looks.toml
//! [[borrowed]]
//! name = "guard"
//! from = "2010-06-shifting-gears"                 # a month of the game, or a whole set of files
//! records = [0x02001234, 0x09000123, 0x10000123]  # a setup, a motion table, a clothing table
//! ```
//!
//! A row is one thing, and names at most one record of each kind a weenie names: a setup, a palette,
//! a motion table, a combat table, a clothing table, a sound table, a script table and a picture.
//! Each has the row's name in its own kind, so that a weenie says `{{setup:guard}}`. All that those
//! need comes with them: models with their detail, surfaces, textures, pictures, palettes and
//! animations, and the waves, scripts and particle emitters of sounds and effects.
//!
//! **Where from.** A month is put together from several files. [`pin`] looks every record up once and
//! says which file has it; the world's `world.lock` keeps that ([`dereth_pack::borrowed`]), and
//! [`make`] reads from those files alone.
//!
//! **Ids.** The same number is often another thing in another month. So each record that could be
//! brought has an id of the world's own ([`symbols`]), called after the row and the number it had;
//! and where the month it comes to has the same record under the old number, with the same in all it
//! names, that one is used and nothing is written. The records the row names are always written: a
//! weenie's number is the same in every month.
//!
//! **Colors.** A color scheme reaches only the parts of a body whose pictures are in the palette
//! the body's weenie names. So clothing for the month's own bodies stays in the palette those have
//! there, by its number, whatever colors it has in either month; and a body that is brought has its
//! palette brought, which the row names for its weenie to name. What nothing recolors keeps its own.
//!
//! **Layouts.** A record is written as the files it comes to have theirs: [`picture`] says what that
//! does to colors, and a motion's command, a sound and a script get the number that month gives
//! them.
//!
//! **What can't come along** is said, never passed over ([`LeftOut`]).

mod effect;
mod files;
mod picture;
mod thing;

use std::collections::{BTreeMap, BTreeSet};

use dereth_assets::effect_numbering::{EffectNumbering, HUMAN_SCRIPT_TABLE, HUMAN_SOUND_TABLE};
use dereth_assets::{AnimHook, AssetError, ClothingTable, HookData, MotionTable, Setup};
use dereth_assets::{Decode as _, Palette, SurfaceTexture};
use dereth_dat::ContainerEra;
use dereth_pack::borrowed::{Borrowed, PinnedFile, Source};
use dereth_pack::error::{Error, Loc};
use dereth_pack::provenance::Provenance;
use dereth_primitives::{DataId, EraId};
use dereth_world_data::command_numbering::{
    combat_maneuver_table_between, motion_table_between, of_human_table, CommandNumbering,
    HUMAN_MOTION_TABLE,
};
use serde::Deserialize;

use crate::make::{Made, NEW_RECORD_VERSION};
use crate::model_import::nearest_level;
use crate::own::Without;
use crate::symbol::{qualify, Kind};
pub use files::{Opened, Sources};
use picture::Used;
use thing::{detail_of, kind_of, of_hook, Image, Thing};

/// The kinds of records a row may name, one of each.
pub const NAMED: [Kind; 8] = [
    Kind::Setup,
    Kind::Palette,
    Kind::MotionTable,
    Kind::CombatTable,
    Kind::Clothing,
    Kind::SoundTable,
    Kind::ScriptTable,
    Kind::RenderSurface,
];

/// A `[[borrowed]]` row.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BorrowedRow {
    name: String,
    from: String,
    records: Vec<u32>,
    /// What people call it, which nothing that is made has.
    pub title: Option<String>,
    /// Where the row came from.
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// A thing the world borrows, as its row says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Borrow {
    /// Its full symbol.
    pub symbol: String,
    /// The month or the set of files it is from.
    pub from: String,
    /// The records the row names.
    pub named: Vec<DataId>,
}

impl BorrowedRow {
    /// The row at `at` of the pack `pack`.
    ///
    /// # Errors
    /// A name that is none, and records a row can't name.
    pub fn read(&self, at: &Loc, pack: &str) -> Result<Borrow, Error> {
        let wrong = |why: String| Error::source(at, why);
        let symbol = qualify(pack, &self.name).map_err(&wrong)?;
        let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if self.from.is_empty() || !self.from.chars().all(word) {
            return Err(wrong(format!("{:?} is no month", self.from)));
        }
        if self.records.is_empty() {
            return Err(wrong("it names no records".into()));
        }
        let mut kinds = BTreeSet::new();
        for id in &self.records {
            match kind_of(DataId(*id)).filter(|k| NAMED.contains(k)) {
                None => {
                    let why = "is no setup, palette, motion table, combat table, clothing, sound \
                               table, script table or picture";
                    return Err(wrong(format!("{id:#010X} {why}")));
                }
                Some(kind) if !kinds.insert(kind) => {
                    return Err(wrong(format!("it names two records of the kind {kind}")))
                }
                Some(_) => {}
            }
        }
        Ok(Borrow {
            symbol,
            from: self.from.clone(),
            named: self.records.iter().copied().map(DataId).collect(),
        })
    }
}

impl Borrow {
    /// The symbols of the records the row names.
    pub fn names(&self) -> impl Iterator<Item = (Kind, &str)> + '_ {
        let kinds = self.named.iter().filter_map(|id| kind_of(*id));
        kinds.map(|kind| (kind, self.symbol.as_str()))
    }

    /// Whether `pinned` says where this is, and not where something the row said before is.
    #[must_use]
    pub fn is_at(&self, pinned: &Borrowed) -> bool {
        let named = self.named.iter().map(|id| id.raw());
        self.from == pinned.from && named.eq(pinned.named.iter().copied())
    }
}

/// A record of the month something is borrowed from, and the file that month has it from.
#[derive(Clone, Debug)]
pub struct Found {
    pub bytes: Vec<u8>,
    pub era: ContainerEra,
    pub source: Source,
}

/// A record of a month by its number, when the month has it; in words why it can't be said.
pub type Month<'a> = &'a dyn Fn(DataId) -> Result<Option<Found>, String>;

/// A record of a file the lock names, with the layout it has.
pub type Others<'a> = &'a dyn Fn(&PinnedFile, DataId) -> Result<(ContainerEra, Vec<u8>), String>;

/// Whoever reads no other month's files: what is borrowed isn't made, and that is said.
///
/// # Errors
/// Always.
pub fn nowhere(file: &PinnedFile, _: DataId) -> Result<(ContainerEra, Vec<u8>), String> {
    Err(format!("{} isn't at hand", file.source.id()))
}

/// Where `b` is in the month `month`: every record it names, and all that those need.
///
/// # Errors
/// A record the row names that the month lacks, and one that doesn't read, in words.
pub fn pin(b: &Borrow, month: Month<'_>) -> Result<Borrowed, String> {
    let mut files: BTreeMap<Source, BTreeMap<u32, Vec<u8>>> = BTreeMap::new();
    let mut file = |id: DataId, found: Found| {
        let its = files.entry(found.source).or_default();
        its.insert(id.raw(), found.bytes);
    };
    let (mut seen, mut todo) = (BTreeSet::new(), b.named.clone());
    let mut bodies = BTreeSet::new();
    let mut garment = false;
    let mut plays = None;
    loop {
        let Some(id) = todo.pop() else {
            // The bodies its clothing is for are only looked at: whether the month has them too.
            // A creature's is for the body it has.
            if !garment && b.named.iter().any(|id| bodies.contains(id)) {
                break;
            }
            let Some(body) = bodies.pop_first() else {
                break;
            };
            if seen.insert(body) {
                if let Some(found) = month(body)? {
                    file(body, found);
                }
            }
            continue;
        };
        if !seen.insert(id) || kind_of(id).is_none() {
            continue;
        }
        let Some(found) = month(id)? else {
            if b.named.contains(&id) {
                return Err(format!("{} has no {:#010X}", b.from, id.raw()));
            }
            continue;
        };
        let thing = Thing::read(found.era, id, &found.bytes)
            .map_err(|e| format!("{:#010X} of {}: {e}", id.raw(), b.from))?;
        todo.extend(thing.names(found.era));
        if thing.numbers_effects() {
            plays = Some(found.era);
        }
        if let Thing::Clothing(t) = &thing {
            bodies.extend(t.clothing_bases.keys());
            garment = is_garment(t, &b.named);
        }
        file(id, found);
    }
    let files = files.into_iter().map(|(source, its)| PinnedFile {
        source,
        sha256: files::sum(its.iter().map(|(id, bytes)| (*id, &**bytes))),
        records: its.into_keys().collect(),
    });
    let moves = b.named.iter().any(|id| {
        let kind = kind_of(*id);
        matches!(
            kind,
            Some(Kind::MotionTable | Kind::CombatTable | Kind::Setup)
        )
    });
    let commands = if moves {
        let human = month(HUMAN_MOTION_TABLE)?;
        numbering(human.map(|f| (f.era, f.bytes)))
    } else {
        CommandNumbering::Final
    };
    let effects = if let Some(era) = plays {
        let table = |id| month(id).map(|f| f.map(|f| (f.era, f.bytes)));
        effect::numbering(era, table(HUMAN_SCRIPT_TABLE)?, table(HUMAN_SOUND_TABLE)?)
    } else {
        EffectNumbering::LATER
    };
    let effects = effect::word_of(effects).map_err(|e| format!("{}: {e}", b.from))?;
    Ok(Borrowed {
        from: b.from.clone(),
        named: b.named.iter().map(|id| id.raw()).collect(),
        commands: word_of(commands).map(str::to_owned),
        effects: effects.map(str::to_owned),
        files: files.collect(),
    })
}

/// How the files whose human motion table is `human` number motions: as the last ones where they
/// have none.
fn numbering(human: Option<(ContainerEra, Vec<u8>)>) -> CommandNumbering {
    let table = human.and_then(|(era, bytes)| {
        MotionTable::decode_payload_in(era, HUMAN_MOTION_TABLE, &bytes).ok()
    });
    table.map_or(CommandNumbering::Final, |t| of_human_table(&t))
}

/// The lock's word for a numbering; nothing for the last.
const fn word_of(n: CommandNumbering) -> Option<&'static str> {
    match n {
        CommandNumbering::Final => None,
        CommandNumbering::Before2015 => Some("before-2014"),
        CommandNumbering::January2002 => Some("january-2002"),
    }
}

fn of_word(word: Option<&str>) -> Result<CommandNumbering, String> {
    use CommandNumbering::{Before2015, Final, January2002};
    let mut all = [Final, Before2015, January2002].into_iter();
    all.find(|n| word_of(*n) == word)
        .ok_or_else(|| format!("{:?} is no numbering of motions", word.unwrap_or_default()))
}

/// What the record `id` of the thing `symbol` is called when it is brought. A model is named as the
/// nearest level of the detail record it may have, which is found by it.
fn called(symbol: &str, kind: Kind, id: DataId) -> String {
    let plain = format!("{symbol}-{:08x}", id.raw());
    if kind == Kind::GfxObj {
        nearest_level(&plain)
    } else {
        plain
    }
}

/// Every symbol the thing `symbol` needs an id for, by what `pinned` says is read for it: of all
/// that could be brought, whether or not a month needs it.
#[must_use]
pub fn symbols(symbol: &str, pinned: &Borrowed) -> BTreeSet<(Kind, String)> {
    let mut out = BTreeSet::new();
    for (id, _) in pinned.records() {
        let id = DataId(id);
        let Some(kind) = kind_of(id) else { continue };
        if pinned.named.contains(&id.raw()) {
            out.insert((kind, symbol.to_owned()));
            continue;
        }
        match kind {
            // Each model has a detail record of its own, so one goes by its model's number.
            Kind::Degrade => continue,
            // A body the row doesn't name is looked at only.
            Kind::Setup => continue,
            Kind::GfxObj => {
                let detail = format!("{symbol}-{:08x}", id.raw());
                out.insert((Kind::Degrade, detail));
            }
            // A texture that holds its picture is two records in the later files, and may have a
            // palette of its own in the older.
            Kind::SurfaceTexture => {
                out.insert((Kind::Palette, called(symbol, kind, id)));
                out.insert((Kind::RenderSurface, called(symbol, kind, id)));
            }
            _ => {}
        }
        out.insert((kind, called(symbol, kind, id)));
    }
    out
}

/// Something of a borrowed thing that the month it comes to can't have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    /// The record it was in, by the number it had.
    pub record: DataId,
    pub what: What,
}

/// What was left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    /// A motion whose command, by this number of the month it is from, came later.
    Motion(u32),
    /// What goes on a part of a body that the body doesn't have.
    Part { body: DataId, part: u32 },
    /// What goes on so many bodies there aren't.
    Bodies(usize),
    /// Some of a picture's colors: the files hold fewer.
    Colors,
    /// A picture's larger version.
    LargerPicture(DataId),
    /// A sound that, by this number of the month it is from, came later.
    Sound(u32),
    /// A script that did.
    Script(u32),
    /// A record that the month it is from didn't have itself.
    Missing(DataId),
}

impl std::fmt::Display for LeftOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let of = self.record.raw();
        match self.what {
            What::Motion(c) => write!(f, "{of:#010X}: a motion the month doesn't have ({c:#010X})"),
            What::Part { body, part } => {
                let body = body.raw();
                write!(
                    f,
                    "{of:#010X}: part {part}, which the body {body:#010X} doesn't have"
                )
            }
            What::Bodies(1) => write!(f, "{of:#010X}: one body the month doesn't have"),
            What::Bodies(n) => write!(f, "{of:#010X}: {n} bodies the month doesn't have"),
            What::Colors => write!(f, "{of:#010X}: some colors of the picture"),
            What::LargerPicture(id) => {
                write!(f, "{of:#010X}: the larger picture {:#010X}", id.raw())
            }
            What::Sound(n) => write!(f, "{of:#010X}: a sound the month doesn't have ({n:#X})"),
            What::Script(n) => write!(f, "{of:#010X}: an effect the month doesn't have ({n})"),
            What::Missing(id) => {
                write!(
                    f,
                    "{of:#010X}: {:#010X}, which its own month lacks",
                    id.raw()
                )
            }
        }
    }
}

/// What of each borrowed thing was left out, for a person: a line for each thing.
#[must_use]
pub fn summary(all: &[Without]) -> Vec<String> {
    let mut by: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
    for w in all {
        let (kind, n) = match w.left_out.what {
            What::Motion(_) => ("motions", 1),
            What::Part { .. } => ("parts of bodies", 1),
            What::Bodies(n) => ("bodies", n),
            What::Colors => ("some of the colors of pictures", 1),
            What::LargerPicture(_) => ("larger pictures", 1),
            What::Sound(_) => ("sounds", 1),
            What::Script(_) => ("effects", 1),
            What::Missing(_) => ("records its own month lacks", 1),
        };
        *by.entry(&w.symbol).or_default().entry(kind).or_default() += n;
    }
    let line = |(symbol, kinds): (&str, BTreeMap<&str, usize>)| {
        let list: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} ({n})")).collect();
        format!("{symbol} is without {}.", list.join(", "))
    };
    by.into_iter().map(line).collect()
}

/// The month something is brought to.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub era: EraId,
    /// A record of its portal file.
    pub below: &'a dyn Fn(DataId) -> Option<Vec<u8>>,
}

impl std::fmt::Debug for Target<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut f = f.debug_struct("Target");
        f.field("era", &self.era).finish_non_exhaustive()
    }
}

/// A record as it was in the files it is from.
struct Was {
    era: ContainerEra,
    bytes: Vec<u8>,
    thing: Thing,
}

/// The records `pinned` says of the thing `symbol`, made for the month `to`; and what was left out.
///
/// # Errors
/// A file that doesn't give a record the lock says it has, one that doesn't read or can't be
/// written there, and a symbol without an id, in words.
pub fn make(
    symbol: &str,
    pinned: &Borrowed,
    to: Target<'_>,
    others: Others<'_>,
    id: &dyn Fn(Kind, &str) -> Option<u32>,
) -> Result<(Vec<Made>, Vec<LeftOut>), String> {
    let mut all = BTreeMap::new();
    for file in &pinned.files {
        let name = file.source.id();
        for id in file.records.iter().copied().map(DataId) {
            let (era, bytes) = others(file, id)?;
            let thing = Thing::read(era, id, &bytes)
                .map_err(|e| format!("{:#010X} of {name}: {e}", id.raw()))?;
            all.insert(id, Was { era, bytes, thing });
        }
        let its = file
            .records
            .iter()
            .map(|id| (*id, &*all[&DataId(*id)].bytes));
        if files::sum(its) != file.sha256 {
            return Err(format!(
                "{name} has other records than the lockfile was made from"
            ));
        }
    }
    if let Some(gone) = pinned
        .named
        .iter()
        .find(|id| !all.contains_key(&DataId(**id)))
    {
        return Err(format!("no file is said for {gone:#010X}"));
    }
    let era = to.era.container_era();
    let held = |id| (to.below)(id).map(|b| (era, b));
    let from = of_word(pinned.commands.as_deref())?;
    let here = numbering(held(HUMAN_MOTION_TABLE));
    let effects = (
        effect::of_word(pinned.effects.as_deref())?,
        effect::numbering(era, held(HUMAN_SCRIPT_TABLE), held(HUMAN_SOUND_TABLE)),
    );
    let mut left = Vec::new();
    renumber(&mut all, (from, here), effects, &mut left);
    let colors = Colors::of(&all, pinned, to);
    let one = Numbered {
        motions: from == here,
        effects: effects.0 == effects.1,
    };
    let same = same(&all, pinned, to, one, &colors);
    let brought = brought(&all, pinned, &same, &colors);
    let mut ids = BTreeMap::new();
    for old in &brought {
        let Some(kind) = kind_of(*old) else { continue };
        let name = if pinned.named.contains(&old.raw()) {
            symbol.to_owned()
        } else {
            called(symbol, kind, *old)
        };
        let new = id(kind, &name).ok_or_else(|| format!("{kind} {name} has no id"))?;
        ids.insert(*old, DataId(new));
    }
    let mut work = Work {
        symbol,
        all: &all,
        same: &same,
        colors: &colors,
        ids: &ids,
        to,
        id,
        made: Vec::new(),
        left,
    };
    for old in &brought {
        work.make(*old)
            .map_err(|e| format!("{:#010X} of {}: {e}", old.raw(), pinned.from))?;
    }
    // What was left out of a record nothing needed is no loss.
    let of_these = |l: &LeftOut| brought.contains(&l.record);
    let mut left = work.left;
    left.retain(of_these);
    Ok((work.made, left))
}

/// Give the motions, sounds and scripts of `all` the numbers of the month they come to, and leave
/// out those it lacks.
fn renumber(
    all: &mut BTreeMap<DataId, Was>,
    motions: (CommandNumbering, CommandNumbering),
    effects: (EffectNumbering, EffectNumbering),
    left: &mut Vec<LeftOut>,
) {
    let (from, to) = motions;
    for (id, was) in all {
        let without = match &mut was.thing {
            Thing::Motions(t) => motion_table_between(t, from, to),
            Thing::Attacks(t) => combat_maneuver_table_between(t, from, to),
            _ => BTreeSet::new(),
        };
        let mut lost: Vec<What> = without.into_iter().map(What::Motion).collect();
        lost.extend(was.thing.renumber_effects(effects.0, effects.1));
        let record = *id;
        left.extend(lost.into_iter().map(|what| LeftOut { record, what }));
    }
}

/// What two months number the same way.
#[derive(Clone, Copy)]
struct Numbered {
    motions: bool,
    effects: bool,
}

/// The records of `all` that the month has under the same number, with the same in all they name.
fn same(
    all: &BTreeMap<DataId, Was>,
    pinned: &Borrowed,
    to: Target<'_>,
    one: Numbered,
    colors: &Colors,
) -> BTreeSet<DataId> {
    let layout = to.era.container_era();
    let alone = |id: &DataId, was: &Was| {
        let Some(there) = (to.below)(*id) else {
            return false;
        };
        if colors.worn.contains(id) {
            return true;
        }
        let moves = matches!(was.thing, Thing::Motions(_) | Thing::Attacks(_));
        let renumbered = moves && !one.motions || was.thing.numbers_effects() && !one.effects;
        if was.era == layout && !renumbered {
            return there == was.bytes;
        }
        let read = Thing::read(layout, *id, &there);
        match (&was.thing, read) {
            (Thing::Motions(a), Ok(Thing::Motions(b))) => *a == b,
            (Thing::Attacks(a), Ok(Thing::Attacks(b))) => *a == b,
            (Thing::PaletteSet(a), Ok(Thing::PaletteSet(b))) => *a == b,
            (Thing::Animation(a), Ok(Thing::Animation(b))) => *a == b,
            (Thing::Palette(a), Ok(Thing::Palette(b))) => {
                in_layout(layout, &a.colors_argb, &Used::default()) == b.colors_argb
            }
            (Thing::Wave(..), Ok(_)) => there == was.bytes,
            (Thing::Sounds(a), Ok(Thing::Sounds(b))) => *a == b,
            (Thing::Emitter(a), Ok(Thing::Emitter(b))) => *a == b,
            (Thing::Script(a), Ok(Thing::Script(b))) => *a == b,
            (Thing::Scripts(a), Ok(Thing::Scripts(b))) => *a == b,
            // The rest name pictures or are some, and those were all made anew for the later files.
            _ => false,
        }
    };
    let mut same: BTreeSet<DataId> = all
        .iter()
        // What the row names is always written, so nothing that names it is as it was.
        .filter(|(id, _)| !pinned.named.contains(&id.raw()))
        .filter(|(id, was)| alone(id, was))
        .map(|(id, _)| *id)
        .collect();
    // One that names another thing than it did isn't the same, and so on up; those that name each
    // other, as a model and its detail do, stay as long as nothing else speaks against them.
    let missing_there_too = |id: &DataId| !all.contains_key(id) && (to.below)(*id).is_none();
    loop {
        let wrong: Vec<DataId> = same
            .iter()
            .filter(|id| {
                let was = &all[*id];
                let mut names = was.thing.names(was.era).into_iter();
                names.any(|n| !same.contains(&n) && !missing_there_too(&n))
            })
            .copied()
            .collect();
        if wrong.is_empty() {
            break;
        }
        same.retain(|id| !wrong.contains(id));
    }
    same
}

/// The records to write: those the row names, and what of their needs the month hasn't the same.
fn brought(
    all: &BTreeMap<DataId, Was>,
    pinned: &Borrowed,
    same: &BTreeSet<DataId>,
    colors: &Colors,
) -> BTreeSet<DataId> {
    let mut out = BTreeSet::new();
    let mut todo: Vec<DataId> = pinned.named.iter().copied().map(DataId).collect();
    while let Some(id) = todo.pop() {
        let Some(was) = all.get(&id).filter(|_| !same.contains(&id)) else {
            continue;
        };
        let mut names = was.thing.names(was.era);
        if let (Thing::Texture(t), true) = (&was.thing, colors.older) {
            // It holds its picture there.
            let its = held(all, t).filter(|i| !colors.fits(all, i));
            names = its
                .and_then(|i| i.head.default_palette_id)
                .into_iter()
                .collect();
        }
        if let Thing::Detail(_) = was.thing {
            // Written with each model that has it.
            todo.extend(names.into_iter().filter(|n| !out.contains(n)));
        } else if kind_of(id).is_some() && out.insert(id) {
            todo.extend(names);
        }
    }
    out
}

/// `colors` as a palette of files of `layout` holds them, for pictures that use it so.
fn in_layout(layout: ContainerEra, colors: &[u32], used: &Used) -> Vec<u32> {
    match layout {
        ContainerEra::Classic => picture::older_palette(colors, used),
        ContainerEra::Modern => picture::later_palette(colors),
    }
}

/// The picture the texture `t` shows: the first that is in the month's portal file.
fn held<'a>(all: &'a BTreeMap<DataId, Was>, t: &SurfaceTexture) -> Option<&'a Image> {
    let first = t.source_levels.iter().find_map(|l| all.get(l))?;
    match &first.thing {
        Thing::Picture(i) => Some(i),
        _ => None,
    }
}

/// Which palettes something may be laid over, and how the pictures in them use them.
struct Colors {
    /// Whether the files something comes to hold fewer colors than the later ones.
    older: bool,
    /// The palettes of the month's own bodies that the clothing is for, by their numbers.
    worn: BTreeSet<DataId>,
    /// The palette the row names.
    named: Option<DataId>,
    /// Whether the clothing is for people to wear.
    garment: bool,
    /// Whether a scheme may be laid over any: a body is brought with clothing that has some, and no
    /// palette is named.
    any: bool,
    used: Used,
}

impl Colors {
    fn of(all: &BTreeMap<DataId, Was>, pinned: &Borrowed, to: Target<'_>) -> Self {
        let named = |kind: Kind| {
            let mut ids = pinned.named.iter().copied().map(DataId);
            ids.find(|id| kind_of(*id) == Some(kind))
        };
        let mut out = Self {
            older: to.era.container_era() == ContainerEra::Classic,
            worn: BTreeSet::new(),
            named: named(Kind::Palette),
            garment: false,
            any: false,
            used: Used::default(),
        };
        let clothing = named(Kind::Clothing).and_then(|id| all.get(&id));
        if let Some(Thing::Clothing(t)) = clothing.map(|was| &was.thing) {
            let mut templates = t.palette_templates.values();
            let schemes = templates.any(|t| !t.subpalette_effects.is_empty());
            let all: Vec<DataId> = pinned.named.iter().copied().map(DataId).collect();
            out.garment = is_garment(t, &all);
            let body = named(Kind::Setup).is_some() && !out.garment;
            out.any = schemes && body && out.named.is_none();
            let bodies = t.clothing_bases.keys().copied().chain([PEOPLE]);
            out.worn = bodies.flat_map(|b| palettes_of(b, to)).collect();
            out.worn.retain(|p| (to.below)(*p).is_some());
        }
        for was in all.values() {
            if let Thing::Picture(i) = &was.thing {
                if i.head.default_palette_id.is_some_and(|p| out.may_change(p)) {
                    out.used.add(i);
                }
            }
        }
        out
    }

    /// Whether something may be laid over the palette `p`.
    fn may_change(&self, p: DataId) -> bool {
        self.any || self.named == Some(p) || self.worn.contains(&p)
    }

    /// Whether the picture `i` gets a palette of its own.
    fn fits(&self, all: &BTreeMap<DataId, Was>, i: &Image) -> bool {
        let its = i.head.default_palette_id;
        let has = its.is_some_and(|p| all.contains_key(&p) && !self.may_change(p));
        self.older && i.is_later_indexed() && has
    }
}

/// The body of the month's people.
const PEOPLE: DataId = DataId(0x0200_0001);

/// Whether the clothing `t` of a thing whose row names `named` is for people to wear, so that a body
/// the row names is its own, as it lies on the ground. A creature is known by its motion table: one
/// that has people's body has their clothing too.
fn is_garment(t: &ClothingTable, named: &[DataId]) -> bool {
    let moves = |id: &DataId| kind_of(*id) == Some(Kind::MotionTable);
    t.clothing_bases.contains_key(&PEOPLE) && !named.iter().any(moves)
}

/// The palettes that a record of a body's looks is laid over, for the month's own body `body`: of
/// each part the one of its first surface that has one.
fn palettes_of(body: DataId, to: Target<'_>) -> BTreeSet<DataId> {
    let era = to.era.container_era();
    let read = |id: DataId| Thing::read(era, id, &(to.below)(id)?).ok();
    let of_surface = |id: DataId| {
        let Some(Thing::Surface(s)) = read(id) else {
            return None;
        };
        match read(s.orig_texture_id?)? {
            Thing::Holding(i) => i.head.default_palette_id,
            Thing::Texture(t) => t.source_levels.iter().find_map(|l| match read(*l)? {
                Thing::Picture(i) => i.head.default_palette_id,
                _ => None,
            }),
            _ => None,
        }
    };
    let Some(Thing::Setup(s)) = read(body) else {
        return BTreeSet::new();
    };
    let parts: BTreeSet<DataId> = s.parts.into_iter().collect();
    let of_part = |id: DataId| match read(id)? {
        Thing::Model(m) => m.surfaces.iter().find_map(|s| of_surface(*s)),
        _ => None,
    };
    parts.into_iter().filter_map(of_part).collect()
}

/// The records of one thing, as they are made.
struct Work<'a> {
    symbol: &'a str,
    all: &'a BTreeMap<DataId, Was>,
    same: &'a BTreeSet<DataId>,
    colors: &'a Colors,
    /// The new ids of those that are written.
    ids: &'a BTreeMap<DataId, DataId>,
    to: Target<'a>,
    id: &'a dyn Fn(Kind, &str) -> Option<u32>,
    made: Vec<Made>,
    left: Vec<LeftOut>,
}

impl Work<'_> {
    fn leave(&mut self, record: DataId, what: What) {
        let l = LeftOut { record, what };
        if !self.left.contains(&l) {
            self.left.push(l);
        }
    }

    /// What `named`, in the record `record`, is called where it comes to: nothing when it isn't
    /// there.
    fn there(&mut self, record: DataId, named: DataId) -> Option<DataId> {
        if named.raw() == 0 || self.same.contains(&named) {
            return Some(named);
        }
        if self.colors.garment && self.colors.worn.contains(&named) {
            // What people wear stays in the palette they have, also when the row names it.
            return Some(named);
        }
        if let Some(new) = self.ids.get(&named) {
            return Some(*new);
        }
        if !self.all.contains_key(&named) && (self.to.below)(named).is_none() {
            // Nowhere at all, as it was before.
            return Some(named);
        }
        self.leave(record, What::Missing(named));
        None
    }

    fn or_none(&mut self, record: DataId, named: DataId) -> DataId {
        self.there(record, named).unwrap_or(DataId(0))
    }

    fn put(&mut self, id: DataId, bytes: Vec<u8>, kind: Kind) {
        let clothing = matches!(kind, Kind::Palette | Kind::PaletteSet | Kind::Clothing);
        self.made.push(Made {
            id,
            bytes,
            version: NEW_RECORD_VERSION,
            clothing,
        });
    }

    /// The colors of the palette `id`, which a picture is in.
    fn palette(&self, id: Option<DataId>) -> Option<Vec<u32>> {
        match &self.all.get(&id?)?.thing {
            Thing::Palette(p) => Some(p.colors_argb.clone()),
            _ => None,
        }
    }

    fn new_id(&self, kind: Kind, name: &str) -> Result<DataId, AssetError> {
        (self.id)(kind, name)
            .map(DataId)
            .ok_or(AssetError::Unsupported {
                what: "borrowed record without an id",
                value: 0,
            })
    }

    #[allow(clippy::too_many_lines)]
    fn make(&mut self, old: DataId) -> Result<(), AssetError> {
        let (all, era) = (self.all, self.to.era);
        let layout = era.container_era();
        let (was, new) = (&all[&old], self.ids[&old]);
        let Some(kind) = kind_of(old) else {
            return Ok(());
        };
        let bytes = match &was.thing {
            Thing::Model(m) => {
                let mut m = (**m).clone();
                let detail = detail_of(&m, was.era).and_then(|d| match &all.get(&d)?.thing {
                    Thing::Detail(detail) => Some(detail),
                    _ => None,
                });
                m.did_degrade = None;
                m.flags &= !8;
                if let Some(detail) = detail {
                    let name = format!("{}-{:08x}", self.symbol, old.raw());
                    let mut d = detail.clone();
                    d.id = self.new_id(Kind::Degrade, &name)?;
                    for level in &mut d.degrades {
                        level.gfxobj_id = self.or_none(old, level.gfxobj_id);
                    }
                    m.did_degrade = Some(d.id);
                    m.flags |= 8;
                    self.put(d.id, d.encode_for(era)?, Kind::Degrade);
                }
                m.id = new;
                for s in &mut m.surfaces {
                    *s = self.or_none(old, *s);
                }
                m.encode_for(era)?
            }
            Thing::Setup(s) => self.setup(old, new, s).encode_for(era)?,
            Thing::Animation(a) => {
                let mut a = a.clone();
                a.id = new;
                for f in &mut a.part_frames {
                    f.hooks = self.hooks(old, &f.hooks);
                }
                a.encode_for(era)?
            }
            Thing::Palette(p) => Palette {
                id: new,
                colors_argb: if was.era == layout {
                    p.colors_argb.clone()
                } else {
                    in_layout(layout, &p.colors_argb, &self.colors.used)
                },
            }
            .encode(),
            Thing::Picture(i) => self.picture(old, new, was.era, i)?,
            Thing::Texture(t) => {
                let here = |l: &DataId| all.contains_key(l);
                // A larger one is in a file of its own, which the other month has its own of.
                for l in t.source_levels.iter().take_while(|l| !here(l)) {
                    self.leave(old, What::LargerPicture(*l));
                }
                if layout == ContainerEra::Modern {
                    let mut t = t.clone();
                    t.id = new;
                    t.source_levels.retain(here);
                    for l in &mut t.source_levels {
                        *l = self.or_none(old, *l);
                    }
                    if t.source_levels.is_empty() {
                        return Err(AssetError::NotFound(old));
                    }
                    t.encode_for(era)?
                } else {
                    let image = held(all, t).ok_or(AssetError::NotFound(old))?;
                    self.holding(old, new, image)?
                }
            }
            Thing::Holding(i) => {
                if layout == ContainerEra::Classic {
                    self.holding(old, new, i)?
                } else {
                    let name = called(self.symbol, Kind::SurfaceTexture, old);
                    let picture = self.new_id(Kind::RenderSurface, &name)?;
                    let its = i.head.default_palette_id.map(|p| self.or_none(old, p));
                    let [(_, texture), (_, bytes)] =
                        picture::later_texture((new, picture), i, its)?;
                    self.put(picture, bytes, Kind::RenderSurface);
                    texture
                }
            }
            Thing::Surface(s) => {
                let mut s = *s;
                s.orig_texture_id = s.orig_texture_id.map(|t| self.or_none(old, t));
                s.orig_palette_id = s.orig_palette_id.map(|p| self.or_none(old, p));
                s.encode_for(era, new)?
            }
            Thing::Motions(t) => {
                let mut t = (**t).clone();
                t.id = new;
                let lists = t.cycles.iter_mut().chain(&mut t.modifiers);
                for m in lists.chain(t.links.values_mut().flatten()) {
                    for a in &mut m.anims {
                        a.anim_id = self.or_none(old, a.anim_id);
                    }
                }
                let order = MotionTable::order(&was.bytes).unwrap_or_default();
                t.encode_for(era, &order)?
            }
            Thing::Attacks(t) => {
                let mut t = t.clone();
                t.id = new;
                t.encode()
            }
            Thing::PaletteSet(s) => {
                let mut s = s.clone();
                s.id = new;
                for p in &mut s.palette_ids {
                    *p = self.or_none(old, *p);
                }
                s.encode()
            }
            Thing::Clothing(t) => self.clothing(old, new, t).encode_for(era)?,
            Thing::Wave(w, samples) => {
                let mut w = w.clone();
                w.id = new;
                w.encode(samples)
            }
            Thing::Sounds(t) => {
                let mut t = t.clone();
                t.id = new;
                for row in t.nodes.iter_mut().flat_map(|n| &mut n.data) {
                    row.sound_id = self.or_none(old, row.sound_id);
                }
                t.encode()
            }
            Thing::Emitter(e) => {
                let mut e = **e;
                e.id = new;
                e.gfxobj_id = self.or_none(old, e.gfxobj_id);
                e.hw_gfxobj_id = self.or_none(old, e.hw_gfxobj_id);
                e.encode_for(era)?
            }
            Thing::Script(s) => {
                let mut s = s.clone();
                s.id = new;
                s.script_data
                    .retain_mut(|step| self.hook(old, &mut step.hook));
                s.encode_for(era)?
            }
            Thing::Scripts(t) => {
                let mut t = t.clone();
                t.id = new;
                for row in t.script_table.values_mut().flatten() {
                    row.script_id = self.or_none(old, row.script_id);
                }
                t.encode()
            }
            Thing::Detail(_) => return Ok(()),
        };
        self.put(new, bytes, kind);
        Ok(())
    }

    /// A picture that isn't a texture's: an item's icon.
    fn picture(
        &mut self,
        old: DataId,
        new: DataId,
        from: ContainerEra,
        i: &Image,
    ) -> Result<Vec<u8>, AssetError> {
        match (from, self.to.era.container_era()) {
            (ContainerEra::Classic, ContainerEra::Modern) => picture::later_picture(new, i),
            (ContainerEra::Modern, ContainerEra::Classic) => {
                let palette = self.palette(i.head.default_palette_id);
                let written = picture::older_picture(self.to.era, new, i, palette.as_deref())?;
                if written.fewer {
                    self.leave(old, What::Colors);
                }
                Ok(written.bytes)
            }
            _ => {
                let mut head = i.head.clone();
                head.id = new;
                head.default_palette_id = head.default_palette_id.map(|p| self.or_none(old, p));
                head.encode_for(self.to.era, &i.pixels)
            }
        }
    }

    /// The texture `old` that holds its picture `i`.
    fn holding(&mut self, old: DataId, new: DataId, i: &Image) -> Result<Vec<u8>, AssetError> {
        let was = i.head.default_palette_id;
        if self.colors.fits(self.all, i) {
            let suits = picture::fitted(i, &self.palette(was).unwrap_or_default());
            let name = called(self.symbol, Kind::SurfaceTexture, old);
            let id = self.new_id(Kind::Palette, &name)?;
            let written = picture::fitted_texture(self.to.era, new, i, &suits, id)?;
            let colors_argb = suits.colors;
            self.put(id, Palette { id, colors_argb }.encode(), Kind::Palette);
            if written.fewer {
                self.leave(old, What::Colors);
            }
            return Ok(written.bytes);
        }
        let its = was.map(|p| self.or_none(old, p));
        let colors = self.palette(was);
        let written = picture::older_texture(self.to.era, new, i, colors.as_deref(), its)?;
        if written.fewer {
            self.leave(old, What::Colors);
        }
        Ok(written.bytes)
    }

    fn setup(&mut self, old: DataId, new: DataId, s: &Setup) -> Setup {
        let mut s = s.clone();
        s.id = new;
        for p in &mut s.parts {
            *p = self.or_none(old, *p);
        }
        for f in s.placement_frames.values_mut() {
            f.hooks = self.hooks(old, &f.hooks);
        }
        for named in [
            &mut s.default_anim_id,
            &mut s.default_script_id,
            &mut s.default_mtable_id,
            &mut s.default_stable_id,
            &mut s.default_phstable_id,
        ] {
            *named = self.or_none(old, *named);
        }
        s
    }

    /// `hooks` of the record `old` without those that name what isn't there.
    fn hooks(&mut self, old: DataId, hooks: &[AnimHook]) -> Vec<AnimHook> {
        let mut out = hooks.to_vec();
        out.retain_mut(|h| self.hook(old, h));
        out
    }

    /// Have the hook `h` of the record `old` name what it does where that comes to; false when it
    /// isn't there.
    fn hook(&mut self, old: DataId, h: &mut AnimHook) -> bool {
        let Some(named) = of_hook(h).first().copied() else {
            return true;
        };
        let Some(there) = self.there(old, named) else {
            return false;
        };
        match &mut h.data {
            HookData::ReplaceObject { part_id: id, .. } | HookData::Sound { sound_id: id } => {
                *id = there;
            }
            HookData::SoundTweaked(s) => s.sound_id = there,
            HookData::CreateParticle(p) => p.emitter_info_id = there,
            HookData::CallPes(p) => p.pes = there,
            _ => {}
        }
        true
    }

    /// A clothing table for the bodies there are, each with the parts it has.
    fn clothing(&mut self, old: DataId, new: DataId, t: &ClothingTable) -> ClothingTable {
        let mut t = t.clone();
        t.id = new;
        let own = |id: &DataId| self.ids.contains_key(id) && !self.colors.garment;
        let only = t.clothing_bases.keys().copied().find(|b| own(b));
        let mut without = 0;
        for (body, mut effects) in std::mem::take(&mut t.clothing_bases) {
            let parts = match (self.ids.get(&body), only) {
                (Some(new), _) => Some((*new, None)),
                // A creature's table is for the body that is brought with it.
                (None, Some(_)) => continue,
                (None, None) => self.parts_of(body).map(|n| (body, Some(n))),
            };
            let Some((to, most)) = parts else {
                without += 1;
                continue;
            };
            effects.retain(|e| {
                let has = most.is_none_or(|n| (e.part_num as usize) < n);
                if !has {
                    let part = e.part_num;
                    self.leave(old, What::Part { body, part });
                }
                has
            });
            for e in &mut effects {
                e.object_id = self.or_none(old, e.object_id);
                for t in &mut e.texture_effects {
                    t.old_texture = self.or_none(old, t.old_texture);
                    t.new_texture = self.or_none(old, t.new_texture);
                }
            }
            t.clothing_bases.insert(to, effects);
        }
        if without > 0 {
            self.leave(old, What::Bodies(without));
        }
        for t in t.palette_templates.values_mut() {
            t.icon = self.or_none(old, t.icon);
            for e in &mut t.subpalette_effects {
                e.palette_set = self.or_none(old, e.palette_set);
            }
        }
        t
    }

    /// How many parts the month's own body `body` has, when it is the same body: every part that
    /// it has in both months is the same model there.
    fn parts_of(&self, body: DataId) -> Option<usize> {
        let bytes = (self.to.below)(body)?;
        let setup = Setup::decode_payload_in(self.to.era.container_era(), body, &bytes);
        let here = setup.ok()?.parts;
        let Thing::Setup(was) = &self.all.get(&body)?.thing else {
            return None;
        };
        let mut both = here.iter().zip(&was.parts);
        both.all(|(a, b)| a == b).then_some(here.len())
    }
}
