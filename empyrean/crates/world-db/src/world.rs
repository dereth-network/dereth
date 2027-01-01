//! A world of layers on disk: its `world.toml`, its base pack of rows and its patches, as the
//! shared pack format's lineage reads them (`dereth_pack::lineage`), folded into one world.
//!
//! ```text
//! world.toml                                packs = ["base"], lineage = [...], [ids] classes,
//!                                           [land] <file>_iteration (the base's data files)
//! base/                                     the base: a whole known world, its rows
//! base/pack.toml, base/world-db.toml        its header and source; its rows' era and stamp
//! patches/<yyyy-mm>-<name>/patch.toml       a patch, a delta on the layer before; <file>_iteration
//! patches/<yyyy-mm>-<name>/packs/<pack>/    its packs of rows
//! patches/<yyyy-mm>-<name>/checkpoint.toml  a checkpoint's pin ([`crate::checkpoint`])
//! patches/<yyyy-mm>-<name>/keys.toml        its placements' keys, generated
//! patches/<yyyy-mm>-<name>/drift.toml       its acknowledged drift
//! ```
//!
//! The base's first pack is the snapshot every later layer folds over; its other packs, and every
//! patch's, are rows that set, unset and remove field by field ([`crate::layers`]). A weenie the
//! base doesn't have takes a class of the world's own, `[ids] classes = [first, last]`, unless
//! another world's row brings it (`from = "source"`): that keeps its source's class.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use dereth_pack::conflict::Override;
use dereth_pack::lineage::{LayerDef, Lineage};
use dereth_pack::store::DiskStore;
use dereth_pack::symbol::{Numbering, SymbolKind};
use dereth_pack::Dialect;
use empyrean_common::era::EraId;
use empyrean_content::WorldContent;

use crate::checkpoint::{self, apply_keys, keys_of, match_keys, Keys, Known, Pin};
use crate::files::{self, meta, read_dir, Meta};
use crate::layers::{
    fold_layers, item_form, snapshot_of_content, CheckpointLayer, Folding, Layers, PatchLayer,
};
use crate::month::side_by_side;
use crate::value::R;
use dereth_pack::fold::Snapshot;
use dereth_pack::records::Kinds;

/// The first game's words for the pack format, as Empyrean's worlds of rows speak them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ac1World;

/// What a world's symbols name: its own weenie classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Class,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind_name())
    }
}

impl SymbolKind for Kind {
    const KINDS: &'static [Self] = &[Self::Class];

    fn kind_name(self) -> &'static str {
        "class"
    }

    fn numbering(self) -> Numbering {
        Numbering::Counted {
            start: 1_000_000,
            world_sets: true,
        }
    }

    fn written_in_hex(self) -> bool {
        false
    }
}

impl Dialect for Ac1World {
    const GAME: &'static str = dereth_pack::DEFAULT_GAME;
    const PRODUCT: &'static str = "Empyrean";
    const BUILD_COMMAND: &'static str = "empyrean-world-db pack";
    const ITEM_FORMS: &'static str = "weenie <class>, spawn <guid>, encounter <XXYY> <x>,<y>, \
         cook-book <recipe> <source> <target>, recipe <id>, recipe-vital <id>, spell <id>, quest <name>, \
         event <name>, poi <name>, house-portal <house> <cell>, death-treasure <type>, \
         grouped-treasure <type>, wielded-treasure <type>, gem-count <gem> <tier> <count>, \
         material-base <code> <tier> <material>, material-color <material> <color> <palette>, \
         material-group <group> <tier>, loot-policy, loot-pool <tier> <kind>, \
         loot-mix <number> <group>, loot-spells <code>, loot-cantrips <kind>, loot-mutation <name>, \
         loot-heritage <kind>, skills <training>, rooms <range>, version, or \
         landblock <XXYY>";
    const NAMES_LINEAGE: bool = true;
    type Kind = Kind;
    type Era = EraId;

    fn era(name: Option<&str>) -> Result<EraId, String> {
        name.map_or(Ok(EraId::Eor), |n| {
            EraId::parse(n).ok_or_else(|| format!("{n:?} is not an era"))
        })
    }

    fn item(text: &str, _words: &[&str]) -> Option<String> {
        item_form(text).or_else(|| {
            empyrean_content::world_migrations::Held::parse(text).map(|held| held.to_string())
        })
    }
}

/// A pack's folder as its name and its rows.
fn pack_of(dir: &Path) -> R<(String, BTreeMap<String, String>)> {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{}: not a pack folder", dir.display()))?;
    Ok((name, read_dir(dir)?))
}

fn packs_of(layer: &LayerDef) -> R<Vec<(String, BTreeMap<String, String>)>> {
    layer.packs.iter().map(|p| pack_of(p)).collect()
}

/// Where a checkpoint's placement keys come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeysFrom {
    /// Its `keys.toml`, or matched afresh where it has none.
    Files,
    /// Matched afresh, whatever its `keys.toml` says.
    Fresh,
}

/// One checkpoint as read: its id, its pin, and its placements' keys.
#[derive(Debug, Clone)]
pub struct Checkpoint {
    pub id: String,
    pub pin: Pin,
    pub keys: Keys,
}

/// The world `world.toml` names, read as layers (a checkpoint's pinned dump, from `dumps` or where
/// [`Pin::dump`] looks, converted to rows, its placements keyed as `keys` says), with what its base
/// says of itself and each checkpoint read.
///
/// # Errors
/// A world file or lineage that doesn't read, a base without a pack of rows, a checkpoint whose
/// pin or dump doesn't read, and a `keys.toml` that doesn't.
pub fn layers_of(
    world_toml: &Path,
    keys: KeysFrom,
    dumps: Option<&Path>,
) -> R<(Layers, Meta, Vec<Checkpoint>)> {
    read_layers(world_toml, keys, dumps, Reads::All, None)
}

/// A checkpoint whose world is read only when a fold comes to it ([`Folding`]): its pin, the dump
/// to read, the keys its `keys.toml` gives (`None`: matched when read), and the guids the patches
/// up to it place, which a new placement's key may not take.
#[derive(Debug, Clone)]
pub struct PendingCheckpoint {
    pub id: String,
    pub pin: Pin,
    pub dump: std::path::PathBuf,
    pub keys: Option<Keys>,
    pub spawns: Vec<u32>,
    pub era: EraId,
    pub stamp: empyrean_common::dotnet::DotNetDateTime,
}

/// The placements of the world before a checkpoint, by their source's guids and their keys, and
/// every key the lineage has given: what keying a checkpoint's placements reads.
#[derive(Debug, Clone, Default)]
pub struct Keying {
    pub known: Vec<Known>,
    pub used: BTreeSet<u32>,
}

/// A checkpoint's world read as a snapshot: its dump converted and its placements keyed (by
/// `keys` when given, else matched against `keying`, which then holds the checkpoint's own).
///
/// # Errors
/// A dump that doesn't read or isn't the pin's, and a row that names no item.
pub fn read_checkpoint(
    p: &PendingCheckpoint,
    keying: &mut Keying,
) -> R<(Snapshot<toml::Value>, Kinds, Keys)> {
    let mut c = checkpoint::ingest(&p.pin, &p.dump, p.era)?;
    keying.used.extend(p.spawns.iter().copied());
    let keys = match &p.keys {
        Some(k) => k.clone(),
        None => match_keys(&keying.known, &keying.used, &c.landblock_instances),
    };
    let key = |g: u32| keys.map.get(&g).copied().unwrap_or(g);
    keying.known = c
        .landblock_instances
        .iter()
        .map(|i| Known::keyed(i, key(i.guid)))
        .collect();
    keying.used.extend(keying.known.iter().map(|k| k.key));
    apply_keys(&mut c, &keys.map);
    let (snapshot, kinds) = snapshot_of_content(c, p.stamp, &p.pin.source, &p.pin.tag)?;
    Ok((snapshot, kinds, keys))
}

/// What of a world's rows is read with its layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reads {
    /// All of them.
    All,
    /// All but a checkpoint's, which are left for the fold to read.
    Lazy,
    /// None: the layers alone, with the systems, eras and data files they name.
    Nothing,
}

/// [`layers_of`], as much of the rows read as `reads` says.
fn read_layers(
    world_toml: &Path,
    keys: KeysFrom,
    dumps: Option<&Path>,
    reads: Reads,
    through: Option<&str>,
) -> R<(Layers, Meta, Vec<Checkpoint>)> {
    let mut lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world_toml).map_err(|e| e.to_string())?;
    let mut later_features = std::mem::take(&mut lineage.later);
    let mut after = Vec::new();
    let mut cut = false;
    if let Some(id) = through {
        let end = lineage
            .layers
            .iter()
            .position(|l| l.id == id)
            .ok_or_else(|| format!("{}: no layer {id}", world_toml.display()))?;
        for layer in lineage.layers.drain(end + 1..) {
            cut = true;
            if let Some(features) = layer.features {
                after.push((layer.id, features));
            }
        }
    }
    later_features.splice(0..0, after);
    check_layer_changes(&lineage.layers)?;
    let file = base_table(&lineage)?;
    let mut authored_classes = Vec::new();
    // Each layer's classes are in the range of the world it is written in.
    let mut worlds: Vec<&Path> = lineage.layers.iter().map(|l| l.world.as_path()).collect();
    worlds.dedup();
    for world in worlds {
        let own = world_toml.parent() == Some(world);
        let path = if own {
            world_toml.to_path_buf()
        } else {
            world.join("world.toml")
        };
        authored_classes.extend(classes_of(&table_of(&path)?)?);
    }
    let mut base_iterations = iterations_of(file.get("land"))?;
    let [base, patches @ ..] = lineage.layers.as_slice() else {
        return Err("world.toml: no base layer".into());
    };
    // A file the base's month restores is the base pair's of the restore's iteration.
    for (name, f) in base.restore.iter().flat_map(|r| &r.files) {
        base_iterations.insert(name.clone(), f.base);
    }
    let first = base
        .packs
        .first()
        .ok_or("world.toml: the base has no pack of rows (packs = [\"base\"])")?;
    let rows = reads != Reads::Nothing;
    let base_files = if rows {
        read_dir(first)?
    } else {
        let path = first.join(files::META);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        BTreeMap::from([(files::META.to_owned(), text)])
    };
    let m = meta(&base_files).map_err(|e| format!("{}: {e}", first.display()))?;
    // The placements of the world before each checkpoint, by their source's guids and their keys,
    // and every key the lineage has given.
    let known = Known::of(&files::read(&base_files)?);
    let used: BTreeSet<u32> = known.iter().map(|k| k.key).collect();
    let mut keying = Keying { known, used };
    let mut layers = Layers {
        base: base_files,
        base_packs: (base.packs[1..].iter().filter(|_| rows))
            .map(|p| pack_of(p))
            .collect::<R<_>>()?,
        base_overrides: overrides_of(base, rows),
        patches: Vec::new(),
        later_features,
        cut,
        authored_classes,
        keying: Keying::default(),
        base_iterations,
        base_restore: base.restore.clone(),
    };
    let mut read = Vec::new();
    let mut spawns: Vec<u32> = Vec::new();
    // The era each layer folds in: the base's, until a checkpoint names another.
    let mut era = m.era;
    // No patch's files wait for another's.
    let packs = side_by_side(patches, |p| if rows { packs_of(p) } else { Ok(Vec::new()) });
    for (p, packs) in patches.iter().zip(packs) {
        let below = era;
        // A patch may start an era (its `features.toml`), and a checkpoint name its own.
        if let Some(name) = p.features.as_ref().and_then(|f| f.era.as_deref()) {
            era = EraId::parse(name)
                .ok_or_else(|| format!("{}: features.toml: era {name:?} is not an era", p.id))?;
        }
        let packs = packs?;
        spawns.extend(spawns_in(&packs));
        let mut checkpoint = None;
        let mut pending = None;
        if let Some(pin) = &p.checkpoint {
            let pin = checkpoint::pin_of(pin).map_err(|e| format!("{}: {e}", p.id))?;
            era = pin.era.unwrap_or(era);
            if !rows {
                layers.patches.push(patch_of(p, below, era));
                continue;
            }
            let dump = pin.dump(dumps).map_err(|e| format!("{}: {e}", p.id))?;
            let keys_path = p.dir.join("keys.toml");
            let file_keys = match (keys, keys_path.is_file()) {
                (KeysFrom::Files, true) => {
                    let text = std::fs::read_to_string(&keys_path)
                        .map_err(|e| format!("{}: {e}", keys_path.display()))?;
                    Some(keys_of(&text).map_err(|e| format!("{}: {e}", p.id))?)
                }
                _ => None,
            };
            let todo = PendingCheckpoint {
                id: p.id.clone(),
                pin,
                dump,
                keys: file_keys,
                spawns: std::mem::take(&mut spawns),
                era,
                stamp: m.stamp,
            };
            if reads == Reads::Lazy {
                pending = Some(Box::new(todo));
            } else {
                let (snapshot, kinds, keys) =
                    read_checkpoint(&todo, &mut keying).map_err(|e| format!("{}: {e}", p.id))?;
                read.push(Checkpoint {
                    id: p.id.clone(),
                    pin: todo.pin,
                    keys,
                });
                checkpoint = Some(Box::new(CheckpointLayer {
                    snapshot,
                    kinds,
                    drift: p.drift.clone(),
                }));
            }
        }
        layers.patches.push(PatchLayer {
            packs,
            overrides: overrides_of(p, rows),
            checkpoint,
            pending,
            drift: p.drift.clone(),
            ..patch_of(p, below, era)
        });
    }
    layers.keying = keying;
    Ok((layers, m, read))
}

/// The world file at `path`.
fn table_of(path: &Path) -> R<toml::Table> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The world file that says of the base of `lineage`: its era, its date and its data files. The
/// world's own, or that of the world it begins in ([`dereth_pack::begun`]).
///
/// # Errors
/// A file that doesn't read.
pub fn base_table(lineage: &Lineage) -> R<toml::Table> {
    table_of(&lineage.base_file)
}

/// The classes the world file `file` gives weenies of its own, when it says.
fn classes_of(file: &toml::Table) -> R<Option<(u32, u32)>> {
    let Some(v) = file.get("ids").and_then(|i| i.get("classes")) else {
        return Ok(None);
    };
    let span = v
        .as_array()
        .filter(|a| a.len() == 2)
        .and_then(|a| Some((a[0].as_integer()?, a[1].as_integer()?)))
        .and_then(|(a, b)| Some((u32::try_from(a).ok()?, u32::try_from(b).ok()?)))
        .ok_or("world.toml: [ids] classes is [first, last]")?;
    Ok(Some(span))
}

/// The data files' iterations a world file's `[land]` names for its base: each
/// `<file>_iteration`, as a patch names its own.
fn iterations_of(land: Option<&toml::Value>) -> R<BTreeMap<String, u32>> {
    let mut out = BTreeMap::new();
    for (key, v) in land.and_then(toml::Value::as_table).into_iter().flatten() {
        let Some(file) = key.strip_suffix("_iteration").filter(|f| !f.is_empty()) else {
            continue;
        };
        let n = v
            .as_integer()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| {
                format!("world.toml: [land] {key}: an iteration, a whole number from 0")
            })?;
        out.insert(file.to_owned(), n);
    }
    Ok(out)
}

/// The guids of the placements `packs` set.
fn spawns_in(packs: &[(String, BTreeMap<String, String>)]) -> Vec<u32> {
    let mut out = Vec::new();
    for (_, files) in packs {
        for text in files.values() {
            let Ok(t) = toml::from_str::<toml::Table>(text) else {
                continue;
            };
            for row in t
                .get("placement")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(g) = row.get("guid").and_then(|g| crate::value::id_of(g).ok()) {
                    out.push(g);
                }
            }
        }
    }
    out
}

/// The world `world.toml` names at its last layer, folded; its ids not yet numbered.
///
/// # Errors
/// What [`layers_of`] finds, and whatever folding the layers finds.
pub fn fold_world(world_toml: &Path, dumps: Option<&Path>) -> R<WorldContent> {
    let (layers, m, _) = layers_of(world_toml, KeysFrom::Files, dumps)?;
    fold_layers(layers, m.era, m.stamp)
}

/// Layer `layer`'s checkpoint, when it is one: its pin, the dump the pin names (from `dumps` as
/// [`layers_of`] says), and the keys its `keys.toml` gives, if it has one.
///
/// # Errors
/// A world file that doesn't read, a layer it doesn't have, a pin that doesn't read, a dump that
/// isn't there, and a `keys.toml` that doesn't read.
pub fn checkpoint_of(
    world_toml: &Path,
    layer: &str,
    dumps: Option<&Path>,
) -> R<Option<(Pin, std::path::PathBuf, Option<Keys>)>> {
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world_toml).map_err(|e| e.to_string())?;
    let l = lineage
        .layers
        .iter()
        .find(|l| l.id == layer)
        .ok_or_else(|| format!("{}: no layer {layer}", world_toml.display()))?;
    let Some(pin) = &l.checkpoint else {
        return Ok(None);
    };
    let pin = checkpoint::pin_of(pin).map_err(|e| format!("{layer}: {e}"))?;
    let dump = pin.dump(dumps).map_err(|e| format!("{layer}: {e}"))?;
    Ok(Some((pin, dump, keys_in(&l.dir)?)))
}

/// Checkpoint `layer`'s known world as the files its rows would be ([`crate::files::write`]): its
/// dump converted for the era the layer is in, its placements given their keys. `None` for a
/// layer that is no checkpoint.
///
/// # Errors
/// What [`checkpoint_of`] finds, a dump that isn't the pin's, and a checkpoint without a
/// `keys.toml`, whose placements only a fold of the layers below it can key.
pub fn known_files(
    world_toml: &Path,
    layer: &str,
    dumps: Option<&Path>,
) -> R<Option<BTreeMap<String, String>>> {
    let Some((pin, dump, keys)) = checkpoint_of(world_toml, layer, dumps)? else {
        return Ok(None);
    };
    let keys = keys.ok_or_else(|| {
        format!("{layer}: it has no keys.toml, so only a fold can key its placements")
    })?;
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world_toml).map_err(|e| e.to_string())?;
    let first = lineage.layers[0]
        .packs
        .first()
        .ok_or("world.toml: the base has no pack of rows (packs = [\"base\"])")?;
    let path = first.join(files::META);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let m = meta(&BTreeMap::from([(files::META.to_owned(), text)]))?;
    // The era the layer folds in, as reading the whole lineage finds it.
    let mut era = m.era;
    for l in &lineage.layers {
        if let Some(name) = l.features.as_ref().and_then(|f| f.era.as_deref()) {
            era = EraId::parse(name)
                .ok_or_else(|| format!("{}: features.toml: era {name:?} is not an era", l.id))?;
        }
        if let Some(p) = &l.checkpoint {
            era = checkpoint::pin_of(p)
                .map_err(|e| format!("{}: {e}", l.id))?
                .era
                .unwrap_or(era);
        }
        if l.id == layer {
            break;
        }
    }
    let mut c = checkpoint::ingest(&pin, &dump, era)?;
    apply_keys(&mut c, &keys.map);
    let mut out = files::write(&c, m.stamp)?;
    files::set_source(&mut out, &pin.source, &pin.tag)?;
    Ok(Some(out))
}

/// The keys a checkpoint's folder gives (its `keys.toml`), if it has one.
fn keys_in(dir: &Path) -> R<Option<Keys>> {
    let path = dir.join("keys.toml");
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(
        keys_of(&text).map_err(|e| format!("{}: {e}", path.display()))?,
    ))
}

/// The newest checkpoint at or below layer `layer`, by id, and the keys its `keys.toml` gives
/// (none when it has no `keys.toml`): what the world at `layer` changes of the guids of the
/// release that checkpoint pins. The layers above a checkpoint keep its keys. `None` when no
/// layer up to `layer` is a checkpoint. No dump is read.
///
/// # Errors
/// A world file that doesn't read, a layer it doesn't have, and a `keys.toml` that doesn't read.
pub fn checkpoint_keys_at(world_toml: &Path, layer: &str) -> R<Option<(String, Option<Keys>)>> {
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world_toml).map_err(|e| e.to_string())?;
    let n = lineage
        .layers
        .iter()
        .position(|l| l.id == layer)
        .ok_or_else(|| format!("{}: no layer {layer}", world_toml.display()))?;
    match lineage.layers[..=n]
        .iter()
        .rev()
        .find(|l| l.is_checkpoint())
    {
        None => Ok(None),
        Some(l) => Ok(Some((l.id.clone(), keys_in(&l.dir)?))),
    }
}

/// A room moves once in a patch. A change to training goes with its switch.
fn check_layer_changes(layers: &[LayerDef]) -> R<()> {
    use empyrean_content::world_migrations::{check_room_sources, Held};
    let mut seen = std::collections::BTreeSet::new();
    for layer in layers {
        check_room_sources(layer.migrations.iter().filter_map(|m| Held::parse(&m.item)))
            .map_err(|e| format!("{}: {e}", layer.id))?;
        for m in &layer.migrations {
            let Some((_, feature, enable)) = Held::parse(&m.item).and_then(Held::training_change)
            else {
                continue;
            };
            if !seen.insert(feature) {
                return Err(format!("{}: {} migrated twice", layer.id, m.item));
            }
            let switches = layer.features.as_ref().is_some_and(|f| {
                let names = if enable { &f.on } else { &f.off };
                names.iter().any(|x| x == feature)
            });
            if !switches {
                let field = if enable {
                    "features_on"
                } else {
                    "features_off"
                };
                return Err(format!(
                    "{}: {} needs {feature} in {field}",
                    layer.id, m.item
                ));
            }
        }
    }
    Ok(())
}

/// What layer `l` of the world whose base's file ([`base_table`]) is `world` is called, and the day it began
/// (`YYYY-MM-DD`): a patch's own title and date, and for the base, which has no title of its own and
/// is its era's first month, the era's name and `[base] date`, empty when the file gives none.
///
/// # Errors
/// An era that isn't one.
pub fn title_and_date(l: &LayerDef, world: &toml::Table) -> R<(String, String)> {
    if let Some(p) = &l.patch {
        return Ok((p.title.clone(), p.date.clone()));
    }
    let era = Ac1World::era(world.get("era").and_then(toml::Value::as_str))?;
    let mut title = era.name().to_owned();
    title[..1].make_ascii_uppercase();
    let date = world.get("base").and_then(|b| b.get("date"));
    let date = date.and_then(toml::Value::as_str).unwrap_or_default();
    Ok((title, date.to_owned()))
}

/// The month layer `l` is ([`title_and_date`]); `None` for a base whose world file gives no date: a
/// world of its own, which plays no month of the game's.
///
/// # Errors
/// As [`title_and_date`].
pub fn month_of(
    l: &LayerDef,
    world: &toml::Table,
) -> R<Option<empyrean_content::world_migrations::Month>> {
    let (title, date) = title_and_date(l, world)?;
    let dated = !date.is_empty();
    Ok(dated.then_some(empyrean_content::world_migrations::Month { title, date }))
}

/// What becomes of characters' things, as a pack built at layer `layer` carries it: each layer up
/// to it that changes anything, in lineage order, with its month and its `migrations.toml`'s lines or
/// none. The layers with none say how far a character has come. No dump is read, and nothing is checked
/// against the world ([`crate::layers::Folding::check`] does that).
///
/// # Errors
/// A world file that doesn't read, an unknown layer or an invalid migration.
pub fn migrations_at(
    world_toml: &Path,
    layer: &str,
) -> R<Vec<empyrean_content::world_migrations::LayerMigrations>> {
    use dereth_pack::lineage::MigrateTo;
    use empyrean_content::world_migrations::{Forgotten, Held, LayerMigrations, Migration};
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world_toml).map_err(|e| e.to_string())?;
    let n = lineage
        .layers
        .iter()
        .position(|l| l.id == layer)
        .ok_or_else(|| format!("{}: no layer {layer}", world_toml.display()))?;
    let at = |e: String| format!("{}: {e}", world_toml.display());
    let file = base_table(&lineage)?;
    let mut out = Vec::new();
    check_layer_changes(&lineage.layers[..=n])?;
    for l in &lineage.layers[..=n] {
        let empty = l.packs.is_empty()
            && l.overrides.is_empty()
            && l.migrations.is_empty()
            && l.checkpoint.is_none()
            && l.features.is_none()
            && l.restore.is_none();
        // A draft with nothing in it is the world below, and shares its pack.
        if l.patch.is_some() && empty {
            continue;
        }
        let mut migrations = Vec::with_capacity(l.migrations.len());
        let mut forget = Vec::new();
        for m in &l.migrations {
            let at = || format!("{}: migrations.toml line {}: {}", l.id, m.at.line, m.item);
            let held = |text: &str| {
                Held::parse(text).ok_or_else(|| {
                    format!(
                        "{}: expected a weenie, a spell, a skill change or rooms",
                        at()
                    )
                })
            };
            let (to, refund_pyreals) = match &m.to {
                MigrateTo::Forgotten => {
                    forget.push(Forgotten::parse(&m.item).ok_or_else(|| {
                        format!("{}: only a quest or an event is forgotten", at())
                    })?);
                    continue;
                }
                MigrateTo::Item(to) => (Some(held(to)?), 0),
                MigrateTo::Removed { refund } => {
                    if let Some(other) = refund.keys().find(|k| *k != "pyreals") {
                        return Err(format!("{}: a refund is in pyreals, not {other}", at()));
                    }
                    (None, refund.get("pyreals").copied().unwrap_or(0))
                }
            };
            let item = held(&m.item)?;
            item.check_target(to)
                .map_err(|e| format!("{}: {e}", at()))?;
            migrations.push(Migration {
                item,
                to,
                refund_pyreals,
                reason: m.reason.clone(),
            });
        }
        out.push(LayerMigrations {
            layer: l.id.clone(),
            month: month_of(l, &file).map_err(at)?,
            migrations,
            forget,
        });
    }
    Ok(out)
}

/// The layers `world.toml` names, read and merged, to fold at any of them; a checkpoint's dump
/// from `dumps` as [`layers_of`] says.
///
/// # Errors
/// What [`layers_of`] finds.
pub fn open(world_toml: &Path, dumps: Option<&Path>) -> R<Folding> {
    open_through(world_toml, dumps, None)
}

/// Read the lineage, but only load packs and prepare checkpoints through the requested
/// layer. Later feature dates still decide what's available at that layer.
/// With no layer, read the whole world.
///
/// # Errors
/// As [`open`], or a layer outside the lineage.
pub fn open_through(world_toml: &Path, dumps: Option<&Path>, layer: Option<&str>) -> R<Folding> {
    let (layers, m, _) = read_layers(world_toml, KeysFrom::Files, dumps, Reads::Lazy, layer)?;
    Folding::new(layers, m.era, m.stamp)
}

/// The world's layers up to `layer` without any of their rows: the systems, the era and the data
/// files of a month whose rows are given ([`Folding::given`]).
///
/// # Errors
/// A world that doesn't read, and a layer it doesn't have.
pub fn open_bare(world_toml: &Path, layer: &str) -> R<Folding> {
    let (layers, m, _) = read_layers(
        world_toml,
        KeysFrom::Files,
        None,
        Reads::Nothing,
        Some(layer),
    )?;
    Folding::new(layers, m.era, m.stamp)
}

/// The layer `p` without its rows, in `era`, over a world in `below`.
fn patch_of(p: &LayerDef, below: EraId, era: EraId) -> PatchLayer {
    let mut iterations = (p.patch.as_ref()).map_or_else(BTreeMap::new, |x| x.iterations.clone());
    // A file the patch's month restores is the base pair's of the restore's iteration.
    for (name, f) in p.restore.iter().flat_map(|r| &r.files) {
        iterations.insert(name.clone(), f.base);
    }
    PatchLayer {
        id: p.id.clone(),
        era: (era != below).then_some(era),
        iterations,
        written: p.patch.as_ref().is_some_and(|x| x.written),
        features: p.features.clone(),
        migrations: p.migrations.clone(),
        restore: p.restore.clone(),
        ..PatchLayer::default()
    }
}

/// Which of the packs of `layer` wins, when their `rows` are read.
fn overrides_of(layer: &LayerDef, rows: bool) -> Vec<Override> {
    if rows {
        layer.overrides.clone()
    } else {
        Vec::new()
    }
}
