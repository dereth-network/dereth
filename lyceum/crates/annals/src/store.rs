//! A world's layers put together: every row of every layer, the rows of one item side by side in
//! the order of their layers, so an item's whole history is one short run of memory.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use dereth_pack::begun::Begun;
use dereth_pack::conflict::{Override, Scope};
use dereth_pack::error::Loc;
use dereth_pack::lineage::{Ack, LayerDef, Lineage};
use dereth_pack::provenance::Provenance;
use dereth_pack::records::RowKinds;
use rayon::prelude::*;

use crate::apart::Apart;
use crate::brought::{Numbers, Place};
use crate::compile::{self, kind_of, Compiled, Does, Packs, NONE};
use crate::far::Far;
use crate::habits::Habits;
use crate::intern::{small, Interned};
use crate::refs::Refs;
use crate::run::Read;
use crate::schema::Schema;
use crate::systems::Systems;
use crate::value::Val;
use crate::words::Words;
use crate::writing::Stood;

/// An item's place in the annals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(pub(crate) u32);

/// A field's name, by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NameId(pub(crate) u16);

impl NameId {
    /// Its place among the names, those of a draft after the world's.
    #[must_use]
    pub fn place(self) -> usize {
        usize::from(self.0)
    }
}

/// A value, by its place: the same value has the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueId(pub(crate) u32);

/// A row, by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowId(pub(crate) u32);

/// One row of a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub(crate) first: u32,
    pub(crate) file: u32,
    /// The line of its file it starts at.
    pub line: u32,
    pub(crate) prov: u32,
    pub(crate) count: u16,
    /// Its pack, by its place in [`Annals::packs`].
    pub pack: u16,
    /// Its layer: 0 for the base.
    pub layer: u16,
    pub does: Does,
}

/// A pack of a layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    pub name: String,
    pub dir: PathBuf,
    pub layer: usize,
    /// What its `pack.toml` says; empty for a known world, which has none.
    pub header: toml::Table,
}

impl Pack {
    /// Where a row of it that says nothing came from, as its header says it; `None`: it doesn't,
    /// so a person wrote it.
    #[must_use]
    pub fn source(&self) -> Option<&toml::Table> {
        self.header.get("prov")?.as_table()
    }

    /// Where a row of the pack that says nothing came from.
    #[must_use]
    pub fn prov(&self) -> Provenance {
        self.source()
            .cloned()
            .and_then(|t| toml::Value::Table(t).try_into().ok())
            .unwrap_or(Provenance::AUTHORED)
    }

    /// Who writes the world's own rows in it: the last its header names, whose world it is, after
    /// those whose rows it took.
    #[must_use]
    pub fn author(&self) -> Option<&str> {
        self.header.get("authors")?.as_array()?.last()?.as_str()
    }
}

/// One layer of the world: the base, or a dated patch.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub id: String,
    /// The patch's title; the base has none.
    pub title: String,
    /// The patch's day, `YYYY-MM-DD`; empty for the base.
    pub date: String,
    /// What a person calls it ([`crate::words::month`]).
    pub called: String,
    pub dir: PathBuf,
    /// The folder that says what data files the month is played on.
    pub files: PathBuf,
    /// Whether it is written in the world this one begins in, which is only read.
    pub others: bool,
    /// Whether the patch says it is written: a finished month.
    pub written: bool,
    /// Whether a whole known world stands at this layer.
    pub checkpoint: bool,
    /// Whose copy of the game that is, and which release of it; the base's rows say so themselves.
    pub known: Option<String>,
    /// Its packs, by their places in [`Annals::packs`], in load order.
    pub packs: std::ops::Range<usize>,
    pub(crate) overrides: Overrides,
    pub(crate) acks: Acks,
}

/// Which pack of a layer wins an item over which other, found by the item.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Overrides {
    pub all: Vec<Override>,
    /// By item, the overrides whose lists name it.
    items: HashMap<String, Vec<usize>>,
    /// The overrides that name no item, or a landblock.
    wide: Vec<usize>,
    /// Of each override in `all`, the landblocks its list names. A list may name tens of thousands
    /// of items, so none is gone through for each of them.
    lands: Vec<Vec<Scope>>,
}

impl Overrides {
    fn new(all: &[Override], schema: &Schema) -> Self {
        let mut out = Self {
            all: all.to_vec(),
            ..Self::default()
        };
        for s in out.all.iter_mut().flat_map(|o| &mut o.items).flatten() {
            if let Scope::Item(name) = s {
                *name = in_form(schema, name);
            }
        }
        let all = out.all.clone();
        for (n, o) in all.iter().enumerate() {
            let mut lands = Vec::new();
            for s in o.items.iter().flatten() {
                match s {
                    Scope::Item(name) => {
                        let at = out.items.entry(name.clone()).or_default();
                        if at.last() != Some(&n) {
                            at.push(n);
                        }
                    }
                    Scope::Landblock(_) => lands.push(s.clone()),
                }
            }
            if o.items.is_none() || !lands.is_empty() {
                out.wide.push(n);
            }
            out.lands.push(lands);
        }
        out
    }

    /// The overrides that may say something of `item`, in the order they are written.
    pub(crate) fn of(&self, item: &str) -> Vec<Override> {
        let own = self.items.get(item).map_or(&[][..], Vec::as_slice);
        let mut at: Vec<usize> = own.iter().chain(&self.wide).copied().collect();
        at.sort_unstable();
        at.dedup();
        at.into_iter()
            .map(|n| {
                // Of a list, only what can cover the item.
                let o = &self.all[n];
                let named = own.contains(&n).then(|| Scope::Item(item.to_owned()));
                Override {
                    pack: o.pack.clone(),
                    over: o.over.clone(),
                    items: (o.items.is_some())
                        .then(|| self.lands[n].iter().cloned().chain(named).collect()),
                    at: o.at.clone(),
                }
            })
            .collect()
    }
}

/// A checkpoint's acknowledged drift, found by what it names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Acks {
    pub(crate) all: Vec<Ack>,
    fields: HashMap<(String, String), usize>,
    items: HashMap<String, usize>,
    packs: HashMap<String, usize>,
    layers: Vec<(usize, usize)>,
}

impl Acks {
    fn new(all: &[Ack], ids: &HashMap<&str, usize>, schema: &Schema) -> Self {
        let mut out = Self {
            all: all.to_vec(),
            ..Self::default()
        };
        for a in out.all.iter_mut().filter(|a| names_item(a)) {
            a.item = in_form(schema, &a.item);
        }
        // Of two that name one thing, the first stands.
        for (n, a) in out.all.iter().enumerate() {
            match (&a.layer, &a.pack, &a.field) {
                (Some(l), ..) => {
                    if let Some(at) = ids.get(l.as_str()) {
                        out.layers.push((*at, n));
                    }
                }
                (None, Some(p), _) => {
                    out.packs.entry(p.clone()).or_insert(n);
                }
                (None, None, Some(f)) => {
                    out.fields.entry((a.item.clone(), f.clone())).or_insert(n);
                }
                (None, None, None) => {
                    out.items.entry(a.item.clone()).or_insert(n);
                }
            }
        }
        out
    }

    /// The acknowledgement of a drift of `item` (one `field` of it, or the item itself) that rows
    /// of the layers and packs `causes` made: the one that names it most closely.
    pub(crate) fn of(
        &self,
        item: &str,
        field: Option<&str>,
        causes: &[(u16, &str)],
    ) -> Option<usize> {
        if self.all.is_empty() {
            return None;
        }
        field
            .and_then(|f| self.fields.get(&(item.to_owned(), f.to_owned())))
            .or_else(|| self.items.get(item))
            .copied()
            // Of several, the first in the list, as the fold takes it.
            .or_else(|| {
                let packs = causes.iter().filter_map(|(_, p)| self.packs.get(*p));
                packs.min().copied()
            })
            .or_else(|| {
                self.layers
                    .iter()
                    .find(|(l, _)| causes.iter().any(|(c, _)| usize::from(*c) == *l))
                    .map(|(_, n)| *n)
            })
    }
}

/// Whether an acknowledgement names an item, and not a layer's every drift or a pack's.
pub(crate) fn names_item(a: &Ack) -> bool {
    a.layer.is_none() && a.pack.is_none()
}

/// The item `text` names, in the one form the rows name it; the text itself when it names none.
fn in_form(schema: &Schema, text: &str) -> String {
    schema.removal(text).unwrap_or_else(|_| text.to_owned())
}

/// Where a layer's rows of a known world are, for a checkpoint: a folder of rows files, or why
/// there is none.
pub type SnapshotOf<'a> = &'a dyn Fn(&LayerDef) -> Result<PathBuf, Lacks>;

/// Why the rows of a known world aren't there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lacks {
    /// What they are made from isn't on this computer, so that getting it helps; else it is here,
    /// and can't be read.
    pub missing: bool,
    pub why: String,
}

impl Lacks {
    /// What isn't on this computer.
    #[must_use]
    pub fn missing(why: impl Into<String>) -> Self {
        Self {
            missing: true,
            why: why.into(),
        }
    }
}

impl From<String> for Lacks {
    /// What is here and can't be read.
    fn from(why: String) -> Self {
        Self {
            missing: false,
            why,
        }
    }
}

impl From<&str> for Lacks {
    fn from(why: &str) -> Self {
        why.to_owned().into()
    }
}

/// Where a world's months stop, because the next can't be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// The month that can't be shown, by its id.
    pub id: String,
    /// What a person calls it: `February 2005`.
    pub month: String,
    /// How many months there are from it on.
    pub months: usize,
    /// How many of them are the world's own, of one that starts from a month of another world.
    pub own: usize,
    /// What it lacks.
    pub lacks: Lacks,
}

/// How long opening took, and what it read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opening {
    /// Layers read from their files rather than from the cache.
    pub compiled: usize,
    /// Milliseconds spent reading layers, and putting them together.
    pub read_ms: u128,
    pub link_ms: u128,
}

/// A world's rows, all of them, as its files say them.
#[derive(Clone, Debug, Default)]
pub struct Annals {
    pub schema: Schema,
    /// The world's file (`world.toml`).
    pub world: PathBuf,
    /// The world it begins in at one of that one's months, when it does.
    pub begun: Option<Begun>,
    /// Whether it is on a land of its own rather than on retail's: its months are its own too, and
    /// none of them is a month of the game.
    pub own_land: bool,
    /// The layers that can be shown: up to a checkpoint whose known world isn't at hand.
    pub layers: Vec<Layer>,
    pub packs: Vec<Pack>,
    /// The checkpoint the layers stop before, when they do.
    pub stopped: Option<Stopped>,
    /// What didn't read, as lines.
    pub problems: Vec<String>,
    pub opening: Opening,
    /// How its files stood when they were read.
    pub(crate) stood: Stood,
    /// The files its packs bring besides their rows.
    pub(crate) brought: BTreeSet<Place>,
    /// The numbers its lockfile gives the records in them.
    pub(crate) numbers: Numbers,
    /// Whether programs write packs of the world, so that what people change is kept in packs of
    /// its own ([`crate::edit`]).
    pub apart: bool,
    /// Whose world it is, whom what people write in it is credited to: the last of the `authors`
    /// its file names, else those of the newest layer with packs of its own. None for a player's copy of a release,
    /// whose packs name the release's author, and for one that names nobody.
    pub(crate) author: Option<String>,
    pub(crate) items: Interned,
    pub(crate) names: Interned,
    pub(crate) values: Interned,
    /// The values that hold a number that equals one written otherwise ([`Val::odd`]).
    pub(crate) odd: Vec<u32>,
    /// Of each layer and kind of row, the pack that holds the most, made when first asked.
    homes: OnceLock<BTreeMap<(u16, u8), u16>>,
    files: Interned,
    /// Where each item's rows start; one more than there are items.
    starts: Vec<u32>,
    pub(crate) rows: Vec<Row>,
    pub(crate) field_names: Vec<u16>,
    pub(crate) field_values: Vec<u32>,
    /// The layers a known world stands at, in order: the base, and each checkpoint.
    pub(crate) checkpoints: Vec<u16>,
    /// The game's systems its patches turn on and off.
    pub(crate) systems: Systems,
    /// The items of each kind, in the order the world first sets them.
    by_kind: Vec<Vec<ItemId>>,
    by_layer: BTreeMap<String, usize>,
    words: Apart<Words>,
    refs: Apart<Refs>,
    habits: Apart<Habits>,
}

impl Annals {
    /// What a person calls the world's items. Made when first asked for, on every core.
    #[must_use]
    pub fn words(&self) -> &Words {
        self.words.get(|| Words::of(self))
    }

    /// Who names what in the world. Made as [`Annals::words`] is.
    #[must_use]
    pub fn refs(&self) -> &Refs {
        self.refs.get(|| Refs::of(self))
    }

    /// How the lists of the world's things are made, by what it has in its last month. Made as
    /// [`Annals::words`] is.
    #[must_use]
    pub fn habits(&self) -> &Habits {
        let last = self.layers.len().saturating_sub(1);
        self.habits.get(|| Habits::of(self, last))
    }

    /// The world whose layers are `lineage`, its rows in `schema`'s words. Each layer is kept
    /// compiled in the folder `cache`, when there is one; a checkpoint's known world is read from
    /// the folder `snapshot` gives, and where it gives none the layers stop.
    ///
    /// # Errors
    /// A folder that doesn't read, or more packs or field names than the annals can hold.
    pub fn open(
        lineage: &Lineage,
        schema: Schema,
        cache: Option<&Path>,
        snapshot: SnapshotOf<'_>,
    ) -> Result<Self, String> {
        Self::open_far(lineage, schema, cache, snapshot, &Far::default())
    }

    /// [`Annals::open`], with `far` telling how far it is meanwhile. `snapshot` is asked once the
    /// layers' own files are read: what makes known worlds has that long.
    ///
    /// # Errors
    /// As [`Annals::open`].
    pub fn open_far(
        lineage: &Lineage,
        schema: Schema,
        cache: Option<&Path>,
        snapshot: SnapshotOf<'_>,
        far: &Far,
    ) -> Result<Self, String> {
        let began = std::time::Instant::now();
        let headers = Stood::headers(lineage);
        if let Some(c) = cache {
            // Opening without a cache is only slower.
            let _ = std::fs::create_dir_all(c);
        }
        // Every layer read at once, each its own file in the cache. The base's first pack is a
        // known world, the one it starts from.
        let kept = |name: String| cache.map(|c| c.join(format!("{name}.layer")));
        let known = |layer: usize, dir: PathBuf| Packs {
            layer,
            dirs: vec![dir],
            known: true,
            cache: kept(format!("{} known", lineage.layers[layer].id)),
        };
        let mut packs = Vec::with_capacity(lineage.layers.len() + 1);
        for (layer, l) in lineage.layers.iter().enumerate() {
            let mut dirs = l.packs.clone();
            if layer == 0 && !dirs.is_empty() {
                packs.push(known(0, dirs.remove(0)));
            }
            packs.push(Packs {
                layer,
                dirs,
                known: false,
                cache: kept(l.id.clone()),
            });
        }
        let own_land = dereth_pack::land::is_own(&lineage.base_file);
        let named = called(&lineage.layers, own_land);
        let (mut read, mut compiled) = Packs::rows(&schema, &packs, far)?;
        // Then the known worlds, up to the first that isn't to be had.
        let mut worlds = Vec::new();
        let mut stopped = None;
        let mut shown = &lineage.layers[..];
        for (layer, l) in lineage.layers.iter().enumerate() {
            if !l.is_checkpoint() {
                continue;
            }
            match snapshot(l) {
                Ok(dir) => worlds.push(known(layer, dir)),
                Err(lacks) => {
                    let root = (lineage.begun.as_ref()).and_then(|b| b.at.parent());
                    let after = lineage.layers[layer..].iter();
                    stopped = Some(Stopped {
                        own: after.filter(|l| root == Some(l.world.as_path())).count(),
                        id: l.id.clone(),
                        month: named[layer].clone(),
                        months: lineage.layers.len() - layer,
                        lacks,
                    });
                    shown = &lineage.layers[..layer];
                    break;
                }
            }
        }
        let (more, afresh) = Packs::rows(&schema, &worlds, far)?;
        compiled += afresh;
        packs.append(&mut worlds);
        read.extend(more);
        let mut read: Vec<(Packs, (Compiled, u64))> = packs.into_iter().zip(read).collect();
        read.retain(|(p, _)| p.layer < shown.len());
        // In the order they load: a layer's known world, then its own packs.
        read.sort_by_key(|(p, _)| (p.layer, !p.known));
        let read_ms = began.elapsed().as_millis();

        let mut out = Self {
            systems: Systems::of(lineage, &schema.meaning),
            schema,
            stopped,
            world: lineage
                .begun
                .as_ref()
                .map_or_else(|| lineage.base_file.clone(), |b| b.at.clone()),
            begun: lineage.begun.clone(),
            own_land,
            ..Self::default()
        };
        out.numbers = crate::brought::numbers(&out.world.with_file_name(crate::save::LOCK));
        out.opening.compiled = compiled;
        out.stood.headers = headers;
        let mut parts = Vec::with_capacity(read.len());
        for (packs, (c, stamp)) in read {
            let (n, dirs) = (packs.layer, &packs.dirs);
            if let Some(twice) = (1..dirs.len()).find(|i| dirs[..*i].contains(&dirs[*i])) {
                let twice = dirs[twice].display();
                return Err(format!("{}: {twice} is listed twice", shown[n].id));
            }
            // A checkpoint's known world isn't among the world's own files.
            if n == 0 || !packs.known {
                out.stood.rows.push((dirs.clone(), stamp));
            }
            let first = out.packs.len();
            if !packs.known {
                for (k, dir) in (first..).zip(dirs) {
                    let (Ok(layer), Ok(pack)) = (u16::try_from(n), u16::try_from(k)) else {
                        return Err("too many packs".to_owned());
                    };
                    let files = crate::brought::files(dir);
                    let places = files.iter().cloned();
                    out.brought
                        .extend(places.map(|path| Place { layer, pack, path }));
                    out.stood.brought.push((dir.clone(), files));
                }
            }
            for (name, dir) in compile::pack_names(dirs).into_iter().zip(dirs) {
                out.packs.push(Pack {
                    name,
                    header: pack_header(dir)?,
                    dir: dir.clone(),
                    layer: n,
                });
            }
            if !packs.known {
                // The base's known world is a pack of files like any other: a row of it is changed
                // where it is written.
                let first = if n == 0 { 0 } else { first };
                let mut layer = layer_of(&shown[n], first..out.packs.len(), &out.schema);
                layer.called.clone_from(&named[n]);
                layer.others = lineage.begun.is_some() && shown[n].world != out.root();
                out.layers.push(layer);
            }
            parts.push((n, first, c));
        }
        out.by_layer = out
            .layers
            .iter()
            .enumerate()
            .map(|(n, l)| (l.id.clone(), n))
            .collect();
        let ids: HashMap<&str, usize> = shown
            .iter()
            .enumerate()
            .map(|(n, l)| (l.id.as_str(), n))
            .collect();
        for (n, l) in shown.iter().enumerate() {
            out.layers[n].acks = Acks::new(&l.drift, &ids, &out.schema);
            if n == 0 || l.is_checkpoint() {
                out.checkpoints
                    .push(u16::try_from(n).map_err(|_| "too many layers")?);
            }
        }
        // One converted from another project's rows was written by a program.
        // A world begun from another's month has only its own packs to write in.
        let own = |p: &&Pack| !out.layers[p.layer].others;
        out.apart = out.packs.iter().filter(own).any(|p| {
            let from = p.source().and_then(|s| s.get("from"));
            from.and_then(toml::Value::as_str) == Some("source")
        });
        out.author = out.whose();
        out.link(&parts)?;
        out.opening.read_ms = read_ms;
        out.opening.link_ms = began.elapsed().as_millis() - read_ms;
        Ok(out)
    }

    /// Whose world the files say it is ([`Annals::author`]).
    fn whose(&self) -> Option<String> {
        let text = std::fs::read_to_string(&self.world).unwrap_or_default();
        let world: toml::Table = toml::from_str(&text).unwrap_or_default();
        if let Some(named) = world.get("authors").and_then(toml::Value::as_array) {
            return Some(named.last()?.as_str()?.to_owned());
        }
        if self.begun.is_some() || self.world.with_file_name(crate::own::MADE_FROM).is_file() {
            return None;
        }
        let own = |p: &&Pack| !p.name.ends_with(crate::edit::EDITS);
        let newest = self.packs.iter().rfind(own)?.layer;
        let packs = self.packs.iter().rev().filter(own);
        let mut packs = packs.take_while(|p| p.layer == newest);
        packs.find_map(Pack::author).map(str::to_owned)
    }

    /// The layers' rows put together, each item's side by side.
    fn link(&mut self, parts: &[(usize, usize, Compiled)]) -> Result<(), String> {
        /// One layer's names as the whole world's.
        struct To {
            names: Vec<u16>,
            values: Vec<u32>,
            items: Vec<u32>,
            files: Vec<u32>,
            packs: Vec<u16>,
            layer: u16,
        }
        let mut to = Vec::with_capacity(parts.len());
        for (n, first_pack, c) in parts {
            let place = |i: usize| u16::try_from(i).map_err(|_| "too many packs or field names");
            to.push(To {
                names: self
                    .names
                    .absorb(&c.names)
                    .into_iter()
                    .map(|i| place(i as usize))
                    .collect::<Result<_, _>>()?,
                values: self.values.absorb(&c.values),
                items: self.items.absorb(&c.items),
                files: self.files.absorb(&c.files),
                packs: (0..c.packs.len())
                    .map(|i| place(first_pack + i))
                    .collect::<Result<_, _>>()?,
                layer: place(*n)?,
            });
            self.problems.extend(
                c.problems
                    .iter()
                    .map(|p| format!("{}: {p}", self.layers[*n].id)),
            );
        }
        // Each item's rows counted, then each row given its place: by item, then as they come.
        let mut starts = vec![0_u32; self.items.len() + 1];
        for ((.., c), to) in parts.iter().zip(&to) {
            for r in &c.rows {
                starts[to.items[r.item as usize] as usize + 1] += 1;
            }
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let total = starts.last().copied().unwrap_or(0) as usize;
        let mut order = vec![(0_u32, 0_u32); total];
        let mut next = starts.clone();
        for (p, ((.., c), to)) in parts.iter().zip(&to).enumerate() {
            for (n, r) in c.rows.iter().enumerate() {
                let at = &mut next[to.items[r.item as usize] as usize];
                order[*at as usize] = (small(p), small(n));
                *at += 1;
            }
        }
        // The rows and their fields copied in that order, a run of rows at a time.
        type Run = (Vec<Row>, Vec<u16>, Vec<u32>);
        let runs: Vec<Run> = order
            .par_chunks(1 << 14)
            .map(|run| {
                let (mut rows, mut names, mut values): Run = <_>::default();
                let mut fields: Vec<(u16, u32)> = Vec::new();
                for (p, n) in run {
                    let (c, to) = (&parts[*p as usize].2, &to[*p as usize]);
                    let r = &c.rows[*n as usize];
                    let value = |v: u32| {
                        if v == NONE {
                            NONE
                        } else {
                            to.values[v as usize]
                        }
                    };
                    let range = r.first as usize..(r.first + r.count) as usize;
                    fields.clear();
                    fields.extend(
                        c.field_names[range.clone()]
                            .iter()
                            .zip(&c.field_values[range])
                            .map(|(n, v)| (to.names[*n as usize], value(*v))),
                    );
                    fields.sort_unstable();
                    rows.push(Row {
                        first: small(names.len()),
                        file: to.files[r.file as usize],
                        line: r.line,
                        prov: value(r.prov),
                        count: u16::try_from(r.count).unwrap_or(u16::MAX),
                        pack: to.packs[usize::from(r.pack)],
                        layer: to.layer,
                        does: r.does,
                    });
                    names.extend(fields.iter().map(|f| f.0));
                    values.extend(fields.iter().map(|f| f.1));
                }
                (rows, names, values)
            })
            .collect();
        self.rows.reserve(total);
        for (rows, names, values) in runs {
            let first = small(self.field_names.len());
            self.rows.extend(rows.into_iter().map(|r| Row {
                first: first + r.first,
                ..r
            }));
            self.field_names.extend(names);
            self.field_values.extend(values);
        }
        self.starts = starts;
        self.odd = (0..small(self.values.len()))
            .filter(|v| Val::read(self.values.get(*v)).odd())
            .collect();
        self.by_kind = vec![Vec::new(); self.schema.kinds.len()];
        for i in 0..small(self.items.len()) {
            let kind = usize::from(self.items.get(i)[0]);
            self.by_kind[kind].push(ItemId(i));
        }
        Ok(())
    }

    /// How many items the world has ever had.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The place of the layer called `id`.
    #[must_use]
    pub fn layer(&self, id: &str) -> Option<usize> {
        self.by_layer.get(id).copied()
    }

    /// The layer a person means by `text`: its id, its title or its month (`February 2012`), or a
    /// part of one that no other layer has.
    ///
    /// # Errors
    /// None is called so, or several are, each named.
    pub fn layer_called(&self, text: &str) -> Result<usize, String> {
        let said = text.trim().to_lowercase();
        let which = |is: &dyn Fn(&Layer) -> bool| -> Vec<usize> {
            let all = self.layers.iter().enumerate();
            all.filter(|(_, l)| is(l)).map(|(n, _)| n).collect()
        };
        let month = |l: &Layer| crate::words::month(l).to_lowercase();
        let mut found =
            which(&|l| l.id == said || l.title.to_lowercase() == said || month(l) == said);
        // What the first month was called before, as older change files have it.
        if found.is_empty() && ["the start", "launch"].contains(&said.as_str()) {
            found = which(&|l| l.date.is_empty());
        }
        if found.is_empty() && !said.is_empty() {
            let has = |t: &str| t.contains(&said);
            found = which(&|l| has(&l.id) || has(&l.title.to_lowercase()) || has(&month(l)));
        }
        match found[..] {
            [] => Err(format!("the world has no month {text}")),
            [n] => Ok(n),
            _ => {
                let ids: Vec<&str> = found.iter().map(|n| self.layers[*n].id.as_str()).collect();
                Err(format!(
                    "{text} matches more than one month: {}",
                    ids.join(", ")
                ))
            }
        }
    }

    /// The items of the kind at `kind`, in the order the world first sets them.
    #[must_use]
    pub fn of_kind(&self, kind: u8) -> &[ItemId] {
        self.by_kind
            .get(usize::from(kind))
            .map_or(&[], Vec::as_slice)
    }

    /// Whether people write in `pack` ([`crate::edit`]).
    #[must_use]
    pub fn by_hand(&self, pack: &Pack) -> bool {
        !self.apart || pack.name.ends_with(crate::edit::EDITS)
    }

    /// The items `pack` has rows of.
    #[must_use]
    pub fn items_in(&self, pack: u16) -> Vec<ItemId> {
        let all: Vec<ItemId> = (0..small(self.len())).map(ItemId).collect();
        all.into_par_iter()
            .filter(|i| self.rows_of(*i).iter().any(|r| r.pack == pack))
            .collect()
    }

    /// Of the packs of layer `at` that people write in, the one that holds the most rows of the
    /// kind at `kind`; `None` when none holds any.
    #[must_use]
    pub fn home(&self, kind: u8, at: usize) -> Option<u16> {
        let homes = self.homes.get_or_init(|| {
            let mut count: BTreeMap<(u16, u8, u16), usize> = BTreeMap::new();
            for (kind, items) in (0_u8..).zip(&self.by_kind) {
                for r in items.iter().flat_map(|i| self.rows_of(*i)) {
                    // The base's known world is a pack of files; a checkpoint's isn't.
                    let filed = r.does != Does::Snapshot || r.layer == 0;
                    if filed && self.by_hand(&self.packs[usize::from(r.pack)]) {
                        *count.entry((r.layer, kind, r.pack)).or_default() += 1;
                    }
                }
            }
            let mut most: BTreeMap<(u16, u8), (usize, u16)> = BTreeMap::new();
            for ((layer, kind, pack), n) in count {
                let m = most.entry((layer, kind)).or_default();
                *m = (*m).max((n, pack));
            }
            most.into_iter().map(|(k, (_, pack))| (k, pack)).collect()
        });
        homes.get(&(layer_place(at), kind)).copied()
    }

    /// The item called `name`, in its one form.
    #[must_use]
    pub fn item(&self, name: &str) -> Option<ItemId> {
        self.item_of(kind_of(&self.schema, name)?, name)
    }

    /// The item of the kind at `kind` called `name`, in its one form.
    pub(crate) fn item_of(&self, kind: u8, name: &str) -> Option<ItemId> {
        with_key(kind, name, |b| self.items.find(b)).map(ItemId)
    }

    /// The rows of `item`, in the order of their layers.
    #[must_use]
    pub fn rows_of(&self, item: ItemId) -> &[Row] {
        let i = item.0 as usize;
        let (Some(from), Some(to)) = (self.starts.get(i), self.starts.get(i + 1)) else {
            return &[];
        };
        &self.rows[*from as usize..*to as usize]
    }

    /// The place of `item`'s first row.
    pub(crate) fn first_row(&self, item: ItemId) -> u32 {
        self.starts.get(item.0 as usize).copied().unwrap_or(0)
    }

    /// The file `row` is written in.
    #[must_use]
    pub fn file_of(&self, row: &Row) -> PathBuf {
        // Its parts one by one, so the path is written as the system writes paths.
        let mut path = self.packs[usize::from(row.pack)].dir.clone();
        path.extend(self.files.text(row.file).split('/'));
        path
    }

    /// The files that hold rows.
    pub(crate) fn files_of_rows(&self) -> Vec<PathBuf> {
        let filed = self.rows.iter().filter(|r| r.file != crate::compile::NONE);
        let mut one: Vec<&Row> = filed.collect();
        one.par_sort_unstable_by_key(|r| (r.pack, r.file));
        one.dedup_by_key(|r| (r.pack, r.file));
        one.into_iter().map(|r| self.file_of(r)).collect()
    }

    /// How much the annals hold: rows, fields, values, and bytes, all told.
    #[must_use]
    pub fn sizes(&self) -> [usize; 4] {
        let table = |t: &Interned| t.size() + t.len() * 12;
        [
            self.rows.len(),
            self.field_names.len(),
            self.values.len(),
            self.rows.len() * size_of::<Row>()
                + self.field_names.len() * 6
                + self.starts.len() * 4
                + table(&self.items)
                + table(&self.names)
                + table(&self.values)
                + table(&self.files),
        ]
    }
}

/// What a person calls each of `layers`: by its month, and the base `Launch`. In a world on a land
/// of its own, which had no such day, that is `Base`, and patches of one month go by their titles.
#[must_use]
pub fn called(layers: &[LayerDef], own_land: bool) -> Vec<String> {
    let month = |l: &LayerDef| {
        let date = l.patch.as_ref().map(|p| p.date.as_str());
        crate::words::dated(date.unwrap_or_default())
    };
    let months: Vec<Option<String>> = layers.iter().map(month).collect();
    let name = |(l, month): (&LayerDef, &Option<String>)| {
        let Some(month) = month else {
            return if own_land { "Base" } else { "Launch" }.to_owned();
        };
        let same = months.iter().flatten().filter(|m| *m == month).count();
        let title = l.patch.as_ref().map(|p| p.title.trim());
        match title.filter(|t| own_land && same > 1 && !t.is_empty()) {
            Some(title) => title.to_owned(),
            None => month.clone(),
        }
    };
    layers.iter().zip(&months).map(name).collect()
}

fn layer_of(l: &LayerDef, packs: std::ops::Range<usize>, schema: &Schema) -> Layer {
    Layer {
        id: l.id.clone(),
        title: l
            .patch
            .as_ref()
            .map_or_else(String::new, |p| p.title.clone()),
        date: l
            .patch
            .as_ref()
            .map_or_else(String::new, |p| p.date.clone()),
        called: String::new(),
        dir: l.dir.clone(),
        files: l.files.clone(),
        others: false,
        written: l.patch.as_ref().is_none_or(|p| p.written),
        checkpoint: l.is_checkpoint(),
        known: (l.checkpoint.as_ref()).map(|p| format!("{} {}", p.source, p.revision)),
        packs,
        overrides: Overrides::new(&l.overrides, schema),
        acks: Acks::default(),
    }
}

/// What the header of the pack in `dir` says.
fn pack_header(dir: &Path) -> Result<toml::Table, String> {
    let path = dir.join("pack.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(toml::Table::new());
    };
    let header: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| format!("{}: {}", path.display(), e.message()))?;
    if let Some(p) = header.get("prov") {
        // One that doesn't read is said now, not when a row is asked where it came from.
        p.clone()
            .try_into::<Provenance>()
            .map_err(|e| format!("{}: prov: {}", path.display(), e.message()))?;
    }
    Ok(header)
}

impl Read for Annals {
    fn annals(&self) -> &Annals {
        self
    }

    fn rows_into(&self, item: ItemId, out: &mut Vec<(Row, RowId)>) {
        let first = self.first_row(item);
        out.extend(
            self.rows_of(item)
                .iter()
                .zip(first..)
                .map(|(r, i)| (*r, RowId(i))),
        );
    }

    fn fields(&self, row: &Row, _: RowId) -> (&[u16], &[u32]) {
        let r = row.first as usize..row.first as usize + usize::from(row.count);
        (&self.field_names[r.clone()], &self.field_values[r])
    }

    fn value(&self, v: ValueId) -> Val<'_> {
        Val::read(self.values.get(v.0))
    }

    fn names(&self) -> usize {
        self.names.len()
    }

    fn name(&self, n: NameId) -> &str {
        self.names.text(u32::from(n.0))
    }

    fn knows(&self, item: ItemId) -> bool {
        (item.0 as usize) < self.items.len()
    }

    fn item_name(&self, item: ItemId) -> &str {
        std::str::from_utf8(&self.items.get(item.0)[1..]).unwrap_or_default()
    }

    fn kind_of(&self, item: ItemId) -> u8 {
        self.items.get(item.0)[0]
    }

    fn row(&self, id: RowId) -> (Row, &str) {
        let r = self.rows[id.0 as usize];
        (r, &self.packs[usize::from(r.pack)].name)
    }

    fn place_of(&self, id: RowId) -> Loc {
        self.rows
            .get(id.0 as usize)
            .map_or_else(nowhere, |r| Loc::new(&self.file_of(r), r.line as usize))
    }
}

/// Where a row that is in no file is.
pub(crate) fn nowhere() -> Loc {
    Loc::new(Path::new(""), 0)
}

impl Annals {
    /// The pack that is the base's known world: the first.
    #[must_use]
    pub fn base_pack(&self) -> u16 {
        0
    }

    /// Every field any row has ever said, by its whole name.
    pub fn field_names(&self) -> impl Iterator<Item = (NameId, &str)> {
        let all = 0..u16::try_from(self.names.len()).unwrap_or(u16::MAX);
        all.map(|n| (NameId(n), self.name(NameId(n))))
    }

    /// The field name `name`, when any row has ever said it.
    #[must_use]
    pub fn name_id(&self, name: &str) -> Option<NameId> {
        self.names
            .find(name.as_bytes())
            .and_then(|n| u16::try_from(n).ok())
            .map(NameId)
    }
}

/// What `find` makes of the item of the kind at `kind` called `name`, as items are kept.
pub(crate) fn with_key<T>(kind: u8, name: &str, find: impl FnOnce(&[u8]) -> T) -> T {
    // Nearly every name is short: it is put together where it is needed.
    let mut short = [0; 64];
    if let Some(b) = short.get_mut(..=name.len()) {
        b[0] = kind;
        b[1..].copy_from_slice(name.as_bytes());
        return find(b);
    }
    let mut b = vec![kind];
    b.extend(name.as_bytes());
    find(&b)
}

/// The place of layer `at` as rows keep it.
pub(crate) fn layer_place(at: usize) -> u16 {
    u16::try_from(at).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use dereth_pack::conflict::{covers, Item};

    use super::*;

    /// Behaviour: none (which pack wins an item is found by the item and reads as the whole list does).
    #[test]
    fn what_may_win_an_item_is_found_without_the_rest_of_the_list() {
        let over = |pack: &str, items: Option<Vec<Scope>>| Override {
            pack: pack.to_owned(),
            over: "dated".to_owned(),
            items,
            at: nowhere(),
        };
        let item = |n: usize| Scope::Item(format!("thing {n}"));
        let all = [
            over("long", Some((0..300).map(item).collect())),
            over(
                "both",
                Some(vec![item(7), Scope::Landblock(0xA9B4), item(400), item(7)]),
            ),
            over("land", Some(vec![Scope::Landblock(0x0102)])),
            over("nothing", Some(Vec::new())),
            over("any", None),
        ];
        let found = Overrides::new(&all, &Schema::default());
        for n in [0, 7, 299, 300, 400] {
            for land in [None, Some(0xA9B4), Some(0x0102)] {
                let mut thing = Item::new(format!("thing {n}"));
                thing.landblocks.extend(land);
                let few = found.of(&thing.name);
                for o in &all {
                    let wins = |all: &[Override]| covers(all, &o.pack, "dated", &thing);
                    assert_eq!(wins(&few), wins(&all), "{} of {thing:?}", o.pack);
                }
                // No other thing's name comes with it, however long the list.
                let names = few.iter().flat_map(|o| o.items.iter().flatten());
                assert!(names.count() <= 4, "{few:?}");
            }
        }
    }
}
