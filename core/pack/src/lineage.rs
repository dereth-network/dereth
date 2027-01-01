//! A world's patch layers: the lineage its world file lists, each patch's folder and what it says
//! of itself, and a checkpoint's pin and its acknowledged drift.
//!
//! A world whose game has them ([`Dialect::NAMES_LINEAGE`]) is ordered layers. The first, the
//! **base**, is the world's own packs (`packs` and `[[override]]` in `world.toml`); each later
//! layer is a **patch**, the game as it stood just before the next monthly patch, listed oldest
//! first in `lineage`. The world at a layer is every layer up to it, folded ([`crate::fold`]).
//!
//! ```text
//! world.toml                              packs (the base's), [[override]], lineage = ["1999-12-dark-thaw", ...]
//! patches/<yyyy-mm>-<name>/patch.toml     id, title, date, after, packs, status, [[override]], <dat>_iteration
//! patches/<yyyy-mm>-<name>/packs/<pack>/  the patch's packs, in the order patch.toml lists them
//! patches/<yyyy-mm>-<name>/checkpoint.toml  for a checkpoint: the snapshot it pins
//! patches/<yyyy-mm>-<name>/drift.toml       for a checkpoint: every disagreement, kept or given to the snapshot
//! patches/<yyyy-mm>-<name>/features.toml    the game's systems it turns on or off, and the era it starts
//! patches/<yyyy-mm>-<name>/migrations.toml  what becomes of characters' things it removes or renames
//! patches/<yyyy-mm>-<name>/restore.toml     how its month's data files are built from a base pair and captures
//! restore.toml                            the same, for the base's month
//! ```
//!
//! ```toml
//! # patches/1999-12-dark-thaw/patch.toml
//! id = "1999-12-dark-thaw"       # its folder's name: the month it is the game of, and a name
//! title = "Dark Thaw"
//! date = "1999-12-20"            # the day it took effect, in that month
//! after = "1999-11-launch"       # the layer before it: the previous patch, or "" for the first
//! packs = ["lifestones"]         # its packs, in load order, under packs/
//! status = "written"             # its rows are written; left out, "unwritten"
//! portal_iteration = 112         # each of the data files' iterations it serves, when known
//!
//! [[override]]                   # within the layer, which of two packs wins ([`crate::conflict`])
//! pack = "lifestones"
//! over = "town-fixes"
//! ```
//!
//! A patch is **unwritten** until its `status` says it is `"written"`: its rows are not yet all of
//! what the month changed. A game's checker may hold an unwritten patch to less than a written
//! one, since what it lacks is what is still to be written; the base and a checkpoint are whole
//! known worlds, and so always written.
//!
//! A **checkpoint** is a patch with a `checkpoint.toml`: a known world pinned to its source, whose
//! rows the game's builder converts when a build needs them, never stored. What it changes is
//! computed: what its snapshot changed since the previous checkpoint's ([`crate::fold`]).
//!
//! ```toml
//! # patches/2005-02-infiltration/checkpoint.toml
//! source = "ACE-World-16PY"      # the project, as provenance names it (`from = "source"`)
//! revision = "v0.8.8"            # its release or commit
//! url = "https://..."            # where it is fetched from
//! sha256 = "..."                 # what it must hash to
//! converter = "..."              # the converter's commit
//! # any other keys are the game's own, kept for its builder
//! ```
//!
//! Every field where the world folded up to a checkpoint and the checkpoint's snapshot disagree is
//! acknowledged in its `drift.toml`, or the check fails:
//!
//! ```toml
//! [[drift]]
//! item = "class 509"             # the item, as an override names it
//! field = "use"                  # one of its fields; left out, the whole item
//! take = "keep"                  # keep: the folded world stands; snapshot: the snapshot's wins
//! note = "the snapshot never had this fix"
//!
//! [[drift]]
//! layer = "1999-11-launch"       # in place of an item: every drift an earlier layer made
//! take = "snapshot"
//!
//! [[drift]]
//! pack = "launch-edits"          # or one of its packs: every drift that pack made
//! take = "snapshot"
//! ```
//!
//! A layer's acknowledgement covers each drift that layer is the cause of: a field it set, a field it
//! unset or an item it took away, and an item it set a field of that the snapshot doesn't have. A
//! pack's covers those that pack's rows are the cause of, and comes before its layer's; an item's own
//! comes before both.
//!
//! A patch's **systems** are the game's later systems, actions and rules it turns on or off, by the
//! names the game gives them; a game reads them as its builder says ([`Features`]). The systems of
//! the world at a layer are those of the base's era, each switched by every patch up to it that
//! names it, in order ([`Features::apply`]). A patch may also start an era, the one the world is in
//! from it on, as the game names its eras:
//!
//! ```toml
//! # patches/2005-07-throne-of-destiny/features.toml
//! features_on = ["heritage_viamontian", "augmentations"]
//! features_off = ["swear_xp_cost"]
//! era = "eor"                    # optional: the era from this patch on
//! ```
//!
//! A patch that removes or renames something a character may hold says what becomes of it
//! ([`Migrate`]): another item of the same kind, keeping what the game keeps of it, or taken away,
//! with what is given for it. A game applies a layer's migrations to a character once, when the
//! character first enters the world at that layer or a later one:
//!
//! ```toml
//! # patches/1999-12-dark-thaw/migrations.toml
//! [[migrate]]
//! item = "weenie 4403"           # what characters may hold, as the game writes an item
//! to = "weenie 1000042"          # what it becomes: an item of the same kind
//! reason = "Dark Thaw: the tutorial portals go; their keys become the new ones"
//!
//! [[migrate]]
//! item = "weenie 2367"
//! remove = true                  # taken away ...
//! refund = { pyreals = 250 }     # ... with what is given for it, by the game's names
//! reason = "Dark Thaw: the old robe is no more"
//!
//! [[migrate]]
//! item = "event oldgate"
//! forget = true                  # what the server remembers of it is forgotten from this month on
//! reason = "Dark Thaw: the gate is shut again"
//! ```
//!
//! A layer's **restore** (a patch's `restore.toml` in its folder, the base's beside the world file)
//! says how its month's data files are made when the game's files of that month aren't a base
//! pair's: from the base pair's file of an iteration, with records of captures of
//! that month and those around it laid over it, step by step, as a host builds it.
//! In a cell file, `{ landblocks = [0x7200], from = "cell-2003-08-15" }`
//! takes the block's terrain, info and complete set of rooms together.
//! There `{ swaps = [[0x01002866, 0x01001777]], blocks = [0x905C] }` has the blocks show the second
//! model, room surface or room shape of each pair where the month so far has the first, for a state
//! no capture of those blocks holds.
//! In a portal file from before Throne of Destiny, `{ swaps = [[0x120000A5, 0x12000223]] }` has the
//! regions scatter the second scenery of each pair, or draw the ground with the second texture or
//! palette, where they name the first, for a season no capture holds.
//! In the language file, `[local]`,
//! `{ layout = 0x21000001, picture = 0x06006EBC, becomes = 0x0600610E }` has a layout show another
//! picture, one the month's portal holds.
//! In a portal file, `{ image = 0x06006EBC, url = "https://...", sha256 = "...", or = 0x0600610F }`
//! makes a picture no capture holds from an image file a host fetches, `cut = [80, 60, 640, 480]`
//! taking a part of it. Without the file the month's picture `or` is shown there.
//! In a modern portal file, `{ add_spells = [21], from = "portal-2006-01-01" }`
//! fills a gap in the month's spell table without replacing its existing spells, and
//! `{ take_sets = [84], from = "portal-2012-03-01" }` takes the named spell sets, whose spells the
//! month must have. In any portal file, `{ take_spells = [47, 2644], from = "portal-2002-06-28" }`
//! takes the named spells as the capture has them, new or changed. In a portal file from before
//! Throne of Destiny, `{ take_templates = true, from = "portal-2002-01-03" }` takes the templates
//! character creation offers, and leaves the rest of its table the month's. Each data file
//! it restores is a table; a file it names none of is the one `patch.toml` names, as without a
//! restore. Captures are named by their ids in the archive's list of captures.
//!
//! ```toml
//! # patches/1999-11-launch/restore.toml
//! [portal]
//! base = 2112                                    # the base pair's file of this iteration
//! steps = [
//!   { whole = "portal-1999-10-09" },             # a whole capture: the month's records are its
//!   { records = [0x040010A8, 0x040010A9], from = "portal-2002-01-03" },
//!   { terrain_palettes = [0, 1, 3, 9, 21], from = "portal-2002-01-03" }, # keep the early roads and sky
//!   { terrain_textures = [0, 1, 3, 9, 21], from = "portal-2002-01-03" }, # the same with 3D hardware
//! ]
//!
//! [cell]
//! base = 1593
//! steps = [
//!   { whole = "cell-1999-10-09", removes = true }, # and what it lacks is gone that month
//!   { partial = "cell-1999-10-31" },              # what one player was sent, laid over
//!   { adds = "cell-2000-02-29" },                 # a later capture's added records
//!   { up_to = 52, held = ["cell-2005-08-17"] },   # each record's newest version by that iteration
//!   { base_records = [0xB54AFFFE] },              # the base's own, when no capture has an earlier one
//! ]
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_dat::PairIterations;
use serde::Deserialize;
use toml::Spanned;

use crate::begun::{self, Begun, FromRow};
use crate::conflict::{Override, Scope};
use crate::dialect::{check_game, Dialect};
use crate::error::{Error, Loc};
use crate::store::{DiskStore, SourceStore};
use crate::symbol;
use crate::world::{here, overrides as read_overrides, OverrideRow, World};

/// The id the base layer goes by in reports.
pub const BASE: &str = "base";

/// The folder a world's patches are in, beside its world file.
pub const PATCHES: &str = "patches";

/// How many worlds may each begin in the next.
const WITHIN: usize = 8;

/// The folder a patch's packs are in, inside the patch's own.
pub const PACKS: &str = "packs";

/// A world's layers, read: the base, then each patch, oldest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Lineage {
    pub layers: Vec<LayerDef>,
    /// The world file that says of the base: its era, its date and its data files. The world's own,
    /// or that of the world it begins in.
    pub base_file: PathBuf,
    /// The world it begins in, when it does ([`crate::begun`]).
    pub begun: Option<Begun>,
    /// The systems that patches of that world turn on or off after the month this one begins at, by
    /// the patch's id: a system one of them turns on isn't on yet.
    pub later: Vec<(String, Features)>,
}

/// One layer, as its files describe it.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerDef {
    /// The patch's id, its folder's name; [`BASE`] for the base.
    pub id: String,
    /// Its folder: the world's for the base, `patches/<id>` for a patch.
    pub dir: PathBuf,
    /// The folder of the world it is written in: this one's, or that of the world this one begins
    /// in ([`crate::begun`]).
    pub world: PathBuf,
    /// The folder that says what data files it is played on: its own, or that of the layer below for
    /// a patch that says nothing of them in a world that begins in another.
    pub files: PathBuf,
    /// What a patch says of itself; `None` for the base.
    pub patch: Option<Patch>,
    /// Its packs' folders, in load order.
    pub packs: Vec<PathBuf>,
    /// Which of its packs wins where two set one field differently.
    pub overrides: Vec<Override>,
    /// The snapshot a checkpoint pins; `None` for a delta.
    pub checkpoint: Option<Pin>,
    /// A checkpoint's acknowledged drift.
    pub drift: Vec<Ack>,
    /// The systems a patch turns on or off, and the era it starts; `None` for the base and a patch
    /// with no `features.toml`.
    pub features: Option<Features>,
    /// What becomes of characters' things the patch removes or renames (its `migrations.toml`),
    /// in the order it lists them; empty for the base and a patch with none.
    pub migrations: Vec<Migrate>,
    /// How the layer's month's data files are built (its `restore.toml`: a patch's in its folder,
    /// the base's beside the world file); `None` for a layer with none, and for a dialect that
    /// doesn't read them ([`Dialect::READS_RESTORES`]).
    pub restore: Option<Restore>,
}

/// A patch's `restore.toml`, read: each data file it restores, by name (`portal`, `cell`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restore {
    pub files: BTreeMap<String, RestoreFile>,
}

/// How one data file of a month is built: from the base pair's file of iteration `base`, by its
/// steps in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreFile {
    pub base: u32,
    pub steps: Vec<RestoreStep>,
}

/// One step of a restore, each naming captures by their ids in the archive's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreStep {
    /// A whole capture: the month's records are its; with `removes`, what it lacks is gone.
    Whole { capture: String, removes: bool },
    /// A capture of what one player was sent, its records laid over the month's.
    Partial(String),
    /// A later capture's added records.
    Adds(String),
    /// Each record at its newest version among the base's and the `held` captures', no later
    /// than `iteration`.
    UpTo { iteration: u32, held: Vec<String> },
    /// The named records as the capture `from` holds them, whatever their version: a state the
    /// month's own captures don't hold, such as a season, from the nearest capture that does.
    Records { ids: Vec<u32>, from: String },
    /// The named records as the base has them, however late: a later patch sent them again, and no
    /// capture holds them as they were before.
    BaseRecords(Vec<u32>),
    /// Whole landblocks including their terrain, info and rooms.
    Landblocks { blocks: Vec<u16>, from: String },
    /// The landblocks `blocks` show the second model, room surface or room shape of each pair of
    /// `swaps` where the month so far has the first: a state no capture of those blocks holds.
    Swaps {
        swaps: Vec<[u32; 2]>,
        blocks: Vec<u16>,
    },
    /// A classic portal file's regions name the second scenery, ground texture or palette of each
    /// pair where they name the first: a season no capture holds.
    RegionSwaps(Vec<[u32; 2]>),
    /// Only these classic terrain types' palettes, keeping the month's own scenes and sky.
    TerrainPalettes { types: Vec<u32>, from: String },
    /// Those terrain types' textures, in the region a classic file draws with 3D hardware.
    TerrainTextures { types: Vec<u32>, from: String },
    /// The portal's picture `id` is the image file at `url` with this SHA-256, or its part `cut`
    /// (left, top, width, height). A build without the file shows the month's picture `or` there.
    Image {
        id: u32,
        url: String,
        sha256: String,
        cut: Option<[u32; 4]>,
        or: u32,
    },
    /// The language file's layout shows the picture `becomes` where it showed `picture`.
    LayoutPicture {
        layout: u32,
        picture: u32,
        becomes: u32,
    },
    /// Missing spells supplied individually by a modern portal capture.
    AddSpells { ids: Vec<u32>, from: String },
    /// Named spells, new or changed.
    TakeSpells { ids: Vec<u32>, from: String },
    /// Named spell sets of a modern table, new or changed.
    TakeSets { ids: Vec<u32>, from: String },
    /// The templates character creation offers, of a file from before Throne of Destiny.
    TakeTemplates { from: String },
}

impl Restore {
    /// The data files it restores, by name.
    pub const FILES: &'static [&'static str] = &["portal", "cell", "local"];

    /// The `restore.toml` at `path`, read and checked as a layer's is; `None` when there is no
    /// such file.
    ///
    /// # Errors
    /// One that can't be read, or isn't a restore.
    pub fn read<D: Dialect>(store: &dyn SourceStore, path: &Path) -> Result<Option<Self>, Error> {
        read_restore::<D>(store, path)
    }

    /// Every capture it names, once each, in order of their ids.
    #[must_use]
    pub fn captures(&self) -> std::collections::BTreeSet<&str> {
        let mut out = std::collections::BTreeSet::new();
        for f in self.files.values() {
            for s in &f.steps {
                match s {
                    RestoreStep::Whole { capture, .. }
                    | RestoreStep::Partial(capture)
                    | RestoreStep::Adds(capture) => {
                        out.insert(capture.as_str());
                    }
                    RestoreStep::UpTo { held, .. } => out.extend(held.iter().map(String::as_str)),
                    RestoreStep::LayoutPicture { .. }
                    | RestoreStep::Image { .. }
                    | RestoreStep::Swaps { .. }
                    | RestoreStep::RegionSwaps(_)
                    | RestoreStep::BaseRecords(_) => {}
                    RestoreStep::Records { from, .. }
                    | RestoreStep::Landblocks { from, .. }
                    | RestoreStep::AddSpells { from, .. }
                    | RestoreStep::TakeSpells { from, .. }
                    | RestoreStep::TakeSets { from, .. }
                    | RestoreStep::TakeTemplates { from }
                    | RestoreStep::TerrainPalettes { from, .. }
                    | RestoreStep::TerrainTextures { from, .. } => {
                        out.insert(from.as_str());
                    }
                }
            }
        }
        out
    }
}

impl LayerDef {
    /// Whether the layer is a checkpoint.
    #[must_use]
    pub fn is_checkpoint(&self) -> bool {
        self.checkpoint.is_some()
    }
}

/// A patch's `patch.toml`, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub id: String,
    pub title: String,
    /// The day it took effect, `YYYY-MM-DD`.
    pub date: String,
    /// The layer before it; empty for the first patch.
    pub after: String,
    /// The data files' iterations it serves, by file (`portal` for `portal_iteration`).
    pub iterations: BTreeMap<String, u32>,
    /// Whether its rows are written (`status = "written"`); a checkpoint is written whatever it
    /// says.
    pub written: bool,
}

/// A patch's `features.toml`, read: the game's systems it turns on and off, by the game's names
/// for them, and the era the world is in from it on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Features {
    /// The systems it turns on, in the order it lists them.
    pub on: Vec<String>,
    /// The systems it turns off.
    pub off: Vec<String>,
    /// The era the world is in from this patch on, as the game names it; `None` keeps the era of
    /// the layer below.
    pub era: Option<String>,
}

impl Features {
    /// Whether the patch names `system`, on or off.
    #[must_use]
    pub fn names(&self, system: &str) -> bool {
        self.on.iter().chain(&self.off).any(|n| n == system)
    }

    /// `set` with the patch's systems switched: each it names on or off. A system `set` has no word
    /// for yet is as `before` says it was.
    ///
    /// # Errors
    /// A system turned on that is on already, or off that is off, as a sentence naming them.
    pub fn apply(
        &self,
        set: &mut BTreeMap<String, bool>,
        before: &dyn Fn(&str) -> bool,
    ) -> Result<(), String> {
        let mut same = Vec::new();
        for (names, on) in [(&self.on, true), (&self.off, false)] {
            for name in names {
                let was = set.get(name).copied().unwrap_or_else(|| before(name));
                if was == on {
                    same.push(format!(
                        "{name} is {} already",
                        if on { "on" } else { "off" }
                    ));
                }
                set.insert(name.clone(), on);
            }
        }
        if same.is_empty() {
            Ok(())
        } else {
            Err(same.join(", "))
        }
    }
}

/// One `[[migrate]]` of a patch's `migrations.toml`: what becomes of an item characters may hold
/// that the patch removes or renames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Migrate {
    /// The item, in the one form the game's builder names it ([`Dialect::item`]).
    pub item: String,
    /// What it becomes.
    pub to: MigrateTo,
    /// Why, as a player would be told.
    pub reason: String,
    /// Where the entry is.
    pub at: Loc,
}

/// What a migrated item becomes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MigrateTo {
    /// Another item of the same kind, in the game's form.
    Item(String),
    /// Taken away, with what is given for it: an amount of each thing the game names (`pyreals`).
    Removed { refund: BTreeMap<String, u64> },
    /// No character's thing: what the server itself remembers of it is forgotten.
    Forgotten,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MigrationsFile {
    #[serde(default, rename = "format_version")]
    _format_version: u32,
    #[serde(default)]
    migrate: Vec<Spanned<MigrateRow>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MigrateRow {
    item: String,
    to: Option<String>,
    #[serde(default)]
    remove: bool,
    #[serde(default)]
    forget: bool,
    refund: Option<BTreeMap<String, u64>>,
    reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreFileRow {
    base: u32,
    steps: Vec<RestoreStepRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreStepRow {
    whole: Option<String>,
    removes: Option<bool>,
    partial: Option<String>,
    adds: Option<String>,
    up_to: Option<u32>,
    held: Option<Vec<String>>,
    records: Option<Vec<u32>>,
    base_records: Option<Vec<u32>>,
    landblocks: Option<Vec<u16>>,
    swaps: Option<Vec<[u32; 2]>>,
    blocks: Option<Vec<u16>>,
    terrain_palettes: Option<Vec<u32>>,
    terrain_textures: Option<Vec<u32>>,
    layout: Option<u32>,
    picture: Option<u32>,
    becomes: Option<u32>,
    image: Option<u32>,
    url: Option<String>,
    sha256: Option<String>,
    cut: Option<[u32; 4]>,
    or: Option<u32>,
    add_spells: Option<Vec<u32>>,
    take_spells: Option<Vec<u32>>,
    take_sets: Option<Vec<u32>>,
    take_templates: Option<bool>,
    from: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FeaturesFile {
    #[serde(default, rename = "format_version")]
    _format_version: u32,
    #[serde(default)]
    features_on: Vec<String>,
    #[serde(default)]
    features_off: Vec<String>,
    era: Option<String>,
}

/// What a checkpoint pins: the snapshot its rows are converted from.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    /// The project, as a row's provenance names it.
    pub source: String,
    /// Its release or commit.
    pub revision: String,
    pub url: Option<String>,
    pub sha256: Option<String>,
    /// The converter's commit.
    pub converter: Option<String>,
    /// The game's own keys, for its builder.
    pub rest: toml::Table,
}

/// Which side of a drift stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Take {
    /// The folded world stands.
    Keep,
    /// The snapshot's value wins.
    Snapshot,
}

/// One acknowledged drift of a checkpoint: an item, or one field of it, or every drift an earlier
/// layer or one of its packs made, and which side stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ack {
    /// The item, in the one form reports name it; for a layer's acknowledgement, `layer <id>`, and
    /// for a pack's, `pack <name>`.
    pub item: String,
    /// One field; `None` for the whole item, every field of it.
    pub field: Option<String>,
    /// The layer whose every drift this acknowledges, in place of an item.
    pub layer: Option<String>,
    /// The pack whose every drift this acknowledges, in place of an item.
    pub pack: Option<String>,
    pub take: Take,
    pub note: Option<String>,
    /// Where `drift.toml` says it.
    pub at: Loc,
}

#[derive(Deserialize)]
struct LineageOf {
    game: Option<String>,
    #[serde(default)]
    packs: Vec<String>,
    #[serde(default, rename = "override")]
    overrides: Vec<Spanned<OverrideRow>>,
    #[serde(default)]
    lineage: Vec<String>,
    from: Option<Spanned<FromRow>>,
}

// Not `deny_unknown_fields`, which a flattened table defeats: every other key is checked to be
// an iteration.
#[derive(Deserialize)]
struct PatchFile {
    #[serde(default, rename = "format_version")]
    _format_version: u32,
    id: String,
    title: String,
    date: String,
    #[serde(default)]
    after: String,
    #[serde(default)]
    packs: Vec<String>,
    status: Option<String>,
    #[serde(default, rename = "override")]
    overrides: Vec<Spanned<OverrideRow>>,
    #[serde(flatten)]
    rest: BTreeMap<String, toml::Value>,
}

/// What a patch's `status` may say, and whether it says the patch is written.
const STATUSES: [(&str, bool); 2] = [("written", true), ("unwritten", false)];

#[derive(Deserialize)]
struct PinFile {
    source: String,
    revision: String,
    url: Option<String>,
    sha256: Option<String>,
    converter: Option<String>,
    #[serde(flatten)]
    rest: toml::Table,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DriftFile {
    #[serde(default)]
    drift: Vec<Spanned<DriftRow>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DriftRow {
    item: Option<String>,
    layer: Option<String>,
    pack: Option<String>,
    field: Option<String>,
    take: Take,
    note: Option<String>,
}

/// Whether `id` names a patch: `<yyyy-mm>-<name>`, the month a year and a month of it, the name
/// lowercase letters, digits and hyphens.
#[must_use]
pub fn is_patch_id(id: &str) -> bool {
    month_of(id).is_some()
}

/// The `yyyy-mm` a patch id starts with, when it is one.
fn month_of(id: &str) -> Option<&str> {
    let b = id.as_bytes();
    let digits =
        |r: std::ops::Range<usize>| b.get(r).is_some_and(|d| d.iter().all(u8::is_ascii_digit));
    if b.len() < 9 || !digits(0..4) || b[4] != b'-' || !digits(5..7) || b[7] != b'-' {
        return None;
    }
    let month: u32 = id[5..7].parse().ok()?;
    ((1..=12).contains(&month) && symbol::is_name(&id[8..])).then(|| &id[..7])
}

/// Whether `date` is a day, `YYYY-MM-DD`.
fn is_date(date: &str) -> bool {
    let b = date.as_bytes();
    let digits =
        |r: std::ops::Range<usize>| b.get(r).is_some_and(|d| d.iter().all(u8::is_ascii_digit));
    if b.len() != 10
        || !digits(0..4)
        || b[4] != b'-'
        || !digits(5..7)
        || b[7] != b'-'
        || !digits(8..10)
    {
        return false;
    }
    let (m, d): (u32, u32) = (
        date[5..7].parse().unwrap_or(0),
        date[8..10].parse().unwrap_or(0),
    );
    (1..=12).contains(&m) && (1..=31).contains(&d)
}

impl Lineage {
    /// The layers of `world`, read from disk: its own packs as the base, then each patch it lists.
    ///
    /// # Errors
    /// As [`Lineage::read`].
    pub fn of_world<D: Dialect>(world: &World<D>) -> Result<Self, Error> {
        Self::of_world_in(&DiskStore, world)
    }

    /// The layers of `world`, read from `store`.
    ///
    /// # Errors
    /// As [`Lineage::read`].
    pub fn of_world_in<D: Dialect>(
        store: &dyn SourceStore,
        world: &World<D>,
    ) -> Result<Self, Error> {
        let dir = world.path.parent().unwrap_or(Path::new("."));
        Self::read::<D>(
            store,
            dir,
            world.packs.clone(),
            world.overrides.clone(),
            &world.lineage,
        )
    }

    /// The layers a world file names, read from `store`, for a game whose world file says more
    /// than [`World`] reads: only its `packs`, `[[override]]`, `lineage` and `[from]` are read here
    /// (and `game`, which must be `D`'s), the rest left to the game's builder.
    ///
    /// # Errors
    /// As [`Lineage::read`], and a world file that does not read; for a world that begins in
    /// another ([`crate::begun`]), one that isn't there, is another world or hasn't the month, and
    /// packs of its own under it.
    pub fn read_world_file<D: Dialect>(
        store: &dyn SourceStore,
        path: &Path,
    ) -> Result<Self, Error> {
        Self::read_within::<D>(store, path, WITHIN)
    }

    /// [`Lineage::read_world_file`], of a world that begins in others at most `within` deep.
    fn read_within<D: Dialect>(
        store: &dyn SourceStore,
        path: &Path,
        within: usize,
    ) -> Result<Self, Error> {
        let text = store.read_to_string(path).map_err(|e| Error::io(path, e))?;
        crate::format::check::<D>(path, &text)?;
        let file: LineageOf = toml::from_str(&text).map_err(|e| Error::toml(path, &text, &e))?;
        check_game::<D>(file.game.as_deref(), "world")
            .map_err(|why| Error::source(&Loc::new(path, 0), why))?;
        let overrides = read_overrides::<D>(path, &text, &file.overrides)?;
        here(path, &file.packs)?;
        let dir = path.parent().unwrap_or(Path::new("."));
        let Some(from) = file.from else {
            let local = |p: &String| begun::local(dir, p);
            let packs = file.packs.iter().map(local).collect::<Result<_, _>>();
            let packs = packs.map_err(|why| Error::source(&Loc::new(path, 0), why))?;
            let mut out = Self::read::<D>(store, dir, packs, overrides, &file.lineage)?;
            out.base_file = path.to_path_buf();
            return Ok(out);
        };
        let at = Loc::at(path, &text, from.span().start);
        if !file.packs.is_empty() || !overrides.is_empty() {
            return Err(Error::source(
                &at,
                "a world that starts from another has its packs in its updates",
            ));
        }
        let Some(within) = within.checked_sub(1) else {
            return Err(Error::source(
                &at,
                "too many worlds, each started from the next",
            ));
        };
        let begun = Begun::of(store, path, &text, from.into_inner())?;
        let mut out = Self::read_within::<D>(store, &begun.world, within)?;
        let Some(last) = out.position(&begun.month) else {
            return Err(Error::source(
                &at,
                format!("{} has no month {}", begun.title, begun.month),
            ));
        };
        let later = out.layers.drain(last + 1..);
        let later = later.filter_map(|l| Some((l.id, l.features?)));
        let later: Vec<_> = later.collect();
        out.later.splice(0..0, later);
        out.begun = Some(begun);
        out.add::<D>(store, dir, &file.lineage)?;
        for n in last + 1..out.layers.len() {
            out.play_on_the_layer_below(store, n)?;
        }
        Ok(out)
    }

    /// Has the patch at `n` that names no data files play on those of the layer below it.
    fn play_on_the_layer_below(&mut self, store: &dyn SourceStore, n: usize) -> Result<(), Error> {
        let [.., below, layer] = &mut self.layers[..=n] else {
            return Ok(());
        };
        let Some(patch) = &mut layer.patch else {
            return Ok(());
        };
        if patch.iterations.is_empty() && layer.restore.is_none() {
            layer.restore.clone_from(&below.restore);
            layer.files.clone_from(&below.files);
            patch.iterations = match &below.patch {
                Some(b) => b.iterations.clone(),
                None => base_iterations(store, &self.base_file)?,
            };
        }
        Ok(())
    }

    /// The layers of a world in `dir`: the base of `packs` and `overrides`, then each patch of
    /// `lineage` from `dir/patches/<id>/`.
    ///
    /// # Errors
    /// A patch listed twice or not named `<yyyy-mm>-<name>`; a `patch.toml` that does not read,
    /// names another id, comes `after` a layer other than the one before it, is dated outside
    /// its month or before the patch before it, or has a status other than `"written"` or
    /// `"unwritten"`; an iteration that is not one; a pack folder that is not a name; a
    /// `checkpoint.toml`, `drift.toml` or `features.toml` that does not read; a drift that names
    /// no item; a `drift.toml` beside no `checkpoint.toml`.
    pub fn read<D: Dialect>(
        store: &dyn SourceStore,
        dir: &Path,
        packs: Vec<PathBuf>,
        overrides: Vec<Override>,
        lineage: &[String],
    ) -> Result<Self, Error> {
        let base = LayerDef {
            id: BASE.to_owned(),
            dir: dir.to_path_buf(),
            world: dir.to_path_buf(),
            files: dir.to_path_buf(),
            patch: None,
            packs,
            overrides,
            checkpoint: None,
            drift: Vec::new(),
            features: None,
            migrations: Vec::new(),
            restore: restore_in::<D>(store, dir)?,
        };
        let mut out = Self {
            layers: vec![base],
            base_file: dir.join("world.toml"),
            begun: None,
            later: Vec::new(),
        };
        out.add::<D>(store, dir, lineage)?;
        Ok(out)
    }

    /// Adds each patch of `lineage`, from `dir/patches/<id>/`, over the layers there are.
    ///
    /// # Errors
    /// As [`Lineage::read`].
    fn add<D: Dialect>(
        &mut self,
        store: &dyn SourceStore,
        dir: &Path,
        lineage: &[String],
    ) -> Result<(), Error> {
        let layers = &mut self.layers;
        let world = Loc::new(&dir.join("world.toml"), 0);
        let mut last_date = (layers.last())
            .and_then(|l| l.patch.as_ref())
            .map(|p| p.date.clone());
        for id in lineage {
            let Some(month) = month_of(id) else {
                return Err(Error::source(
                    &world,
                    format!("lineage: {id:?} is not a patch: <yyyy-mm>-<name>, the name lowercase letters, digits and hyphens"),
                ));
            };
            if layers.iter().any(|l| l.id == *id) {
                return Err(Error::source(
                    &world,
                    format!("lineage: {id} is listed twice"),
                ));
            }
            let pdir = dir.join(PATCHES).join(id);
            let path = pdir.join("patch.toml");
            let text = store
                .read_to_string(&path)
                .map_err(|e| Error::io(&path, e))?;
            crate::format::check::<D>(&path, &text)?;
            let file: PatchFile =
                toml::from_str(&text).map_err(|e| Error::toml(&path, &text, &e))?;
            let whole = Loc::new(&path, 0);
            if file.id != *id {
                return Err(Error::source(
                    &whole,
                    format!("id: {:?}, but the patch's folder is {id}", file.id),
                ));
            }
            let before = match layers.last() {
                Some(l) if l.patch.is_some() => l.id.as_str(),
                _ => "",
            };
            if file.after != before {
                return Err(Error::source(
                    &whole,
                    format!(
                        "after: {:?}, but the layer before it in the lineage is {}",
                        file.after,
                        if before.is_empty() {
                            "the base, written \"\"".to_owned()
                        } else {
                            before.to_owned()
                        }
                    ),
                ));
            }
            if !is_date(&file.date) {
                return Err(Error::source(
                    &whole,
                    format!("date: {:?} is not a day, YYYY-MM-DD", file.date),
                ));
            }
            if &file.date[..7] != month {
                return Err(Error::source(
                    &whole,
                    format!(
                        "date: {} is not in {month}, the month the patch's folder names",
                        file.date
                    ),
                ));
            }
            if let Some(last) = last_date.as_deref().filter(|l| *l > file.date.as_str()) {
                return Err(Error::source(
                    &whole,
                    format!(
                        "date: {} is before {last}, the date of the patch before it",
                        file.date
                    ),
                ));
            }
            last_date = Some(file.date.clone());
            let mut iterations = BTreeMap::new();
            for (key, value) in &file.rest {
                let line = text
                    .lines()
                    .position(|l| l.trim_start().starts_with(key.as_str()))
                    .map_or(0, |n| n + 1);
                let at = Loc::new(&path, line);
                let Some(dat) = key.strip_suffix("_iteration").filter(|d| !d.is_empty()) else {
                    return Err(Error::source(
                        &at,
                        format!("unknown field `{key}`, expected `id`, `title`, `date`, `after`, `packs`, `status`, `override` or a data file's `<name>_iteration`"),
                    ));
                };
                let n = value
                    .as_integer()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| {
                        Error::source(&at, format!("{key}: an iteration, a whole number from 0"))
                    })?;
                iterations.insert(dat.to_owned(), n);
            }
            let written = match file.status.as_deref() {
                None => false,
                Some(s) => STATUSES
                    .iter()
                    .find(|(name, _)| *name == s)
                    .map(|(_, w)| *w)
                    .ok_or_else(|| {
                        Error::source(
                            &whole,
                            format!("status: {s:?}, but a patch is \"written\" or \"unwritten\""),
                        )
                    })?,
            };
            let mut packs = Vec::new();
            for p in &file.packs {
                if !symbol::is_name(p) {
                    return Err(Error::source(
                        &whole,
                        format!("packs: {p:?} is not a pack folder (lowercase letters, digits and hyphens)"),
                    ));
                }
                packs.push(pdir.join(PACKS).join(p));
            }
            let overrides = read_overrides::<D>(&path, &text, &file.overrides)?;
            let checkpoint = read_pin(store, &pdir.join("checkpoint.toml"))?;
            let drift_path = pdir.join("drift.toml");
            let drift = if store.is_file(&drift_path) {
                if checkpoint.is_none() {
                    return Err(Error::source(
                        &Loc::new(&drift_path, 0),
                        "drift is acknowledged only at a checkpoint: this patch has no checkpoint.toml",
                    ));
                }
                let drift = read_drift::<D>(store, &drift_path)?;
                for a in &drift {
                    if let Some(l) = a
                        .layer
                        .as_ref()
                        .filter(|l| !layers.iter().any(|d| d.id == **l))
                    {
                        return Err(Error::source(
                            &a.at,
                            format!("layer {l:?} is no layer before this checkpoint"),
                        ));
                    }
                    let packs = || layers.iter().flat_map(|d| &d.packs);
                    let before = |p: &str| packs().any(|d| d.file_name().is_some_and(|n| n == p));
                    if let Some(p) = a.pack.as_ref().filter(|p| !before(p)) {
                        return Err(Error::source(
                            &a.at,
                            format!("pack {p:?} is no pack of a layer before this checkpoint"),
                        ));
                    }
                }
                drift
            } else {
                Vec::new()
            };
            let features = read_features::<D>(store, &pdir.join("features.toml"))?;
            let migrations = read_migrations::<D>(store, &pdir.join("migrations.toml"))?;
            let restore = restore_in::<D>(store, &pdir)?;
            layers.push(LayerDef {
                files: pdir.clone(),
                id: id.clone(),
                dir: pdir,
                world: dir.to_path_buf(),
                patch: Some(Patch {
                    id: file.id,
                    title: file.title,
                    date: file.date,
                    after: file.after,
                    iterations,
                    written: written || checkpoint.is_some(),
                }),
                packs,
                overrides,
                checkpoint,
                drift,
                features,
                migrations,
                restore,
            });
        }
        Ok(())
    }

    /// The layer `id`'s place in the lineage: 0 for the base.
    #[must_use]
    pub fn position(&self, id: &str) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }
}

/// The iterations of the base's data files, as the `[land]` of its world file `path` names them.
fn base_iterations(store: &dyn SourceStore, path: &Path) -> Result<BTreeMap<String, u32>, Error> {
    #[derive(Deserialize)]
    struct Head {
        #[serde(default)]
        land: BTreeMap<String, toml::Value>,
    }
    let text = store.read_to_string(path).map_err(|e| Error::io(path, e))?;
    let head: Head = toml::from_str(&text).map_err(|e| Error::toml(path, &text, &e))?;
    Ok(iterations(head.land))
}

/// The iterations `table` names, by file (`portal` for `portal_iteration`).
fn iterations(table: impl IntoIterator<Item = (String, toml::Value)>) -> BTreeMap<String, u32> {
    let one = |(key, n): (String, toml::Value)| {
        let file = key.strip_suffix("_iteration")?.to_owned();
        Some((file, u32::try_from(n.as_integer()?).ok()?))
    };
    table.into_iter().filter_map(one).collect()
}

/// The data files that a layer's month is played on, or that its own are built over, where the
/// layer says so in the folder `files` ([`LayerDef::files`]): each file's the one its `restore.toml`
/// builds over, else the one its `patch.toml` names, or for the base the `[land]` of its world file
/// `base` ([`Lineage::base_file`]). `None` where the portal or the cell file is named nowhere.
///
/// # Errors
/// A file that does not read.
pub fn pair_of(
    store: &dyn SourceStore,
    files: &Path,
    base: &Path,
) -> Result<Option<PairIterations>, Error> {
    let read = |path: &Path| -> Result<Option<toml::Table>, Error> {
        if !store.is_file(path) {
            return Ok(None);
        }
        let text = store.read_to_string(path).map_err(|e| Error::io(path, e))?;
        toml::from_str(&text)
            .map(Some)
            .map_err(|e| Error::toml(path, &text, &e))
    };
    let restore = read(&files.join("restore.toml"))?.unwrap_or_default();
    let named = match read(&files.join("patch.toml"))? {
        Some(patch) => iterations(patch),
        None if store.is_file(base) => base_iterations(store, base)?,
        None => BTreeMap::new(),
    };
    let built = |file: &str| {
        let n = restore.get(file)?.get("base")?.as_integer()?;
        u32::try_from(n).ok()
    };
    let one = |file: &str| built(file).or_else(|| named.get(file).copied());
    let pair = one("portal").zip(one("cell"));
    Ok(pair.map(|(portal, cell)| PairIterations {
        portal,
        cell,
        // A world names the language file by its language too.
        local: one("local").or_else(|| one("local_English")),
    }))
}

/// The patch's systems at `path` (its `features.toml`), when it has the file.
///
/// # Errors
/// A file that does not read; a system that is not a name (lowercase letters, digits and
/// underscores), or is named twice; an era the game has no such name for.
fn read_features<D: Dialect>(
    store: &dyn SourceStore,
    path: &Path,
) -> Result<Option<Features>, Error> {
    if !store.is_file(path) {
        return Ok(None);
    }
    let text = store.read_to_string(path).map_err(|e| Error::io(path, e))?;
    crate::format::check::<D>(path, &text)?;
    let file: FeaturesFile = toml::from_str(&text).map_err(|e| Error::toml(path, &text, &e))?;
    let whole = Loc::new(path, 0);
    let mut seen: Vec<&str> = Vec::new();
    for name in file.features_on.iter().chain(&file.features_off) {
        let plain = !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !plain {
            return Err(Error::source(
                &whole,
                format!(
                    "{name:?} is not a system's name (lowercase letters, digits and underscores)"
                ),
            ));
        }
        if seen.contains(&name.as_str()) {
            return Err(Error::source(
                &whole,
                format!("{name} is named twice: a patch turns a system on or off once"),
            ));
        }
        seen.push(name);
    }
    if let Some(era) = &file.era {
        D::era(Some(era)).map_err(|why| Error::source(&whole, format!("era: {why}")))?;
    }
    Ok(Some(Features {
        on: file.features_on,
        off: file.features_off,
        era: file.era,
    }))
}

/// The restore of the layer in the folder `dir`, when it has one and `D` reads them.
fn restore_in<D: Dialect>(store: &dyn SourceStore, dir: &Path) -> Result<Option<Restore>, Error> {
    if D::READS_RESTORES {
        read_restore::<D>(store, &dir.join("restore.toml"))
    } else {
        Ok(None)
    }
}

/// Whether `swaps` are pairs of two models, two surfaces or two room shapes, or for a `region` of two
/// sceneries, two ground textures or two palettes, each first id once, at least one.
fn are_swaps(swaps: &[[u32; 2]], region: bool) -> bool {
    let kind = |id: u32| match (region, id >> 24) {
        (false, 1 | 2) => Some(1),
        (false, k @ (8 | 13)) | (true, k @ (4 | 5 | 18)) => Some(k),
        _ => None,
    };
    let firsts: std::collections::BTreeSet<u32> = swaps.iter().map(|[from, _]| *from).collect();
    !swaps.is_empty()
        && firsts.len() == swaps.len()
        && (swaps.iter()).all(|[a, b]| a != b && kind(*a).is_some() && kind(*a) == kind(*b))
}

/// The patch's restore at `path` (its `restore.toml`), when it has the file.
///
/// # Errors
/// A file that does not read; a table for no data file a restore builds; a file with no steps; a
/// step that is not exactly one of `whole` (with `removes` or not), `partial`, `adds`, `up_to`
/// (with its `held`), `records` (with its `from`, each record once) and `base_records` (each record
/// once); a capture's id that is not one (lowercase letters, digits and hyphens).
fn read_restore<D: Dialect>(
    store: &dyn SourceStore,
    path: &Path,
) -> Result<Option<Restore>, Error> {
    if !store.is_file(path) {
        return Ok(None);
    }
    let text = store.read_to_string(path).map_err(|e| Error::io(path, e))?;
    crate::format::check::<D>(path, &text)?;
    let mut table: toml::Table = toml::from_str(&text).map_err(|e| Error::toml(path, &text, &e))?;
    table.remove("format_version");
    let whole = Loc::new(path, 0);
    let id = |c: &str| {
        let ok = !c.is_empty()
            && c.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if ok {
            Ok(c.to_owned())
        } else {
            Err(Error::source(
                &whole,
                format!("{c:?} is not a capture's id (lowercase letters, digits and hyphens)"),
            ))
        }
    };
    let mut files = BTreeMap::new();
    for (name, value) in table {
        if !Restore::FILES.contains(&name.as_str()) {
            return Err(Error::source(
                &whole,
                format!(
                    "[{name}] is no data file a restore builds: one of {}",
                    Restore::FILES.join(", ")
                ),
            ));
        }
        let row: RestoreFileRow = value
            .try_into()
            .map_err(|e: toml::de::Error| Error::source(&whole, format!("[{name}]: {e}")))?;
        if row.steps.is_empty() {
            return Err(Error::source(&whole, format!("[{name}] has no steps")));
        }
        let mut steps = Vec::new();
        for (k, s) in row.steps.into_iter().enumerate() {
            let one = [
                s.whole.is_some(),
                s.partial.is_some(),
                s.adds.is_some(),
                s.up_to.is_some(),
                s.records.is_some(),
                s.base_records.is_some(),
                s.landblocks.is_some(),
                s.swaps.is_some(),
                s.terrain_palettes.is_some(),
                s.terrain_textures.is_some(),
                s.layout.is_some(),
                s.image.is_some(),
                s.add_spells.is_some(),
                s.take_spells.is_some(),
                s.take_sets.is_some(),
                s.take_templates.is_some(),
            ];
            let n = k + 1;
            if one.iter().filter(|b| **b).count() != 1 {
                return Err(Error::source(
                    &whole,
                    format!("[{name}] step {n}: one of whole, partial, adds, up_to, records, base_records, landblocks, swaps, terrain_palettes, terrain_textures, layout, image, add_spells, take_spells, take_sets or take_templates"),
                ));
            }
            let region = name == "portal" && s.swaps.is_some() && s.blocks.is_none();
            if !region && s.swaps.is_some() != s.blocks.is_some() {
                return Err(Error::source(
                    &whole,
                    format!("[{name}] step {n}: swaps and blocks go together, but in portal"),
                ));
            }
            if let (true, Some(swaps)) = (region, &s.swaps) {
                if !are_swaps(swaps, true) || s.from.is_some() {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: swaps needs pairs of two sceneries, two ground textures or two palettes, each first id once, and no from"),
                    ));
                }
            } else if let (Some(swaps), Some(blocks)) = (&s.swaps, &s.blocks) {
                if name != "cell" {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: swaps with blocks goes only in cell"),
                    ));
                }
                let distinct: std::collections::BTreeSet<_> = blocks.iter().collect();
                if !are_swaps(swaps, false)
                    || blocks.is_empty()
                    || distinct.len() != blocks.len()
                    || s.from.is_some()
                {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: swaps needs pairs of two models, two surfaces or two room shapes, each first id once, and distinct blocks, and no from"),
                    ));
                }
            } else if let Some(blocks) = &s.landblocks {
                if name != "cell" {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: landblocks goes only in cell"),
                    ));
                }
                if s.from.is_none()
                    || blocks.is_empty()
                    || blocks
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != blocks.len()
                {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: landblocks needs from and distinct landblocks"),
                    ));
                }
            } else if let Some((step, types)) = [
                ("terrain_palettes", &s.terrain_palettes),
                ("terrain_textures", &s.terrain_textures),
            ]
            .into_iter()
            .find_map(|(step, types)| Some((step, types.as_ref()?)))
            {
                if name != "portal" {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: {step} goes only in portal"),
                    ));
                }
                if s.from.is_none()
                    || types.is_empty()
                    || types
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != types.len()
                {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: {step} needs from and each terrain type once, at least one"),
                    ));
                }
            } else if let Some((step, ids)) = [
                ("add_spells", &s.add_spells),
                ("take_spells", &s.take_spells),
                ("take_sets", &s.take_sets),
            ]
            .into_iter()
            .find_map(|(step, ids)| Some((step, ids.as_ref()?)))
            {
                if name != "portal" {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: {step} goes only in portal"),
                    ));
                }
                if s.from.is_none()
                    || ids.is_empty()
                    || ids.contains(&0)
                    || ids.iter().collect::<std::collections::BTreeSet<_>>().len() != ids.len()
                {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: {step} needs from and distinct nonzero ids"),
                    ));
                }
            } else if let Some(taken) = s.take_templates {
                if name != "portal" {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: take_templates goes only in portal"),
                    ));
                }
                if !taken || s.from.is_none() {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: take_templates is true and needs from"),
                    ));
                }
            } else if s.layout.is_some() {
                if name != "local" {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: layout goes only in local"),
                    ));
                }
                if s.picture.is_none() || s.becomes.is_none() || s.from.is_some() {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: layout needs picture and becomes, and no from"),
                    ));
                }
            } else if s.image.is_some() {
                if name != "portal" {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: image goes only in portal"),
                    ));
                }
                let https = s.url.as_ref().is_some_and(|u| u.starts_with("https://"));
                let sha256 = s.sha256.as_ref().is_some_and(|h| {
                    h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                });
                let picture = |id: Option<u32>| id.is_some_and(|i| i >> 24 == 0x06);
                if !picture(s.image) || !picture(s.or) || !https || !sha256 || s.from.is_some() {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: image and or are pictures, with an https url and its sha256 in lowercase hex, and no from"),
                    ));
                }
            } else if s.from.is_some() != s.records.is_some() {
                return Err(Error::source(
                    &whole,
                    format!("[{name}] step {n}: records and from go together"),
                ));
            }
            if s.layout.is_none() && (s.picture.is_some() || s.becomes.is_some()) {
                return Err(Error::source(
                    &whole,
                    format!("[{name}] step {n}: picture and becomes go with layout"),
                ));
            }
            if s.image.is_none()
                && (s.url.is_some() || s.sha256.is_some() || s.cut.is_some() || s.or.is_some())
            {
                return Err(Error::source(
                    &whole,
                    format!("[{name}] step {n}: url, sha256, cut and or go with image"),
                ));
            }
            if let Some(ids) = s.records.as_ref().or(s.base_records.as_ref()) {
                let distinct: std::collections::BTreeSet<&u32> = ids.iter().collect();
                if ids.is_empty() || distinct.len() != ids.len() {
                    return Err(Error::source(
                        &whole,
                        format!("[{name}] step {n}: records names each record once, at least one"),
                    ));
                }
            }
            if s.removes.is_some() && s.whole.is_none() {
                return Err(Error::source(
                    &whole,
                    format!("[{name}] step {n}: removes goes with whole"),
                ));
            }
            if s.held.is_some() && s.up_to.is_none() {
                return Err(Error::source(
                    &whole,
                    format!("[{name}] step {n}: held goes with up_to"),
                ));
            }
            if let Some(swaps) = s.swaps {
                steps.push(match s.blocks {
                    Some(blocks) => RestoreStep::Swaps { swaps, blocks },
                    None => RestoreStep::RegionSwaps(swaps),
                });
                continue;
            }
            if let (Some(blocks), Some(from)) = (s.landblocks, &s.from) {
                steps.push(RestoreStep::Landblocks {
                    blocks,
                    from: id(from)?,
                });
                continue;
            }
            if let (Some(id), Some(url), Some(sha256), Some(or)) =
                (s.image, &s.url, &s.sha256, s.or)
            {
                steps.push(RestoreStep::Image {
                    id,
                    url: url.clone(),
                    sha256: sha256.clone(),
                    cut: s.cut,
                    or,
                });
                continue;
            }
            if let (Some(layout), Some(picture), Some(becomes)) = (s.layout, s.picture, s.becomes) {
                steps.push(RestoreStep::LayoutPicture {
                    layout,
                    picture,
                    becomes,
                });
                continue;
            }
            if let (Some(types), Some(from)) = (s.terrain_palettes, &s.from) {
                steps.push(RestoreStep::TerrainPalettes {
                    types,
                    from: id(from)?,
                });
                continue;
            }
            if let (Some(types), Some(from)) = (s.terrain_textures, &s.from) {
                steps.push(RestoreStep::TerrainTextures {
                    types,
                    from: id(from)?,
                });
                continue;
            }
            if let (Some(ids), Some(from)) = (s.records, &s.from) {
                steps.push(RestoreStep::Records {
                    ids,
                    from: id(from)?,
                });
                continue;
            }
            if let Some(ids) = s.base_records {
                steps.push(RestoreStep::BaseRecords(ids));
                continue;
            }
            if let (Some(ids), Some(from)) = (s.take_spells, &s.from) {
                steps.push(RestoreStep::TakeSpells {
                    ids,
                    from: id(from)?,
                });
                continue;
            }
            if let (Some(ids), Some(from)) = (s.take_sets, &s.from) {
                steps.push(RestoreStep::TakeSets {
                    ids,
                    from: id(from)?,
                });
                continue;
            }
            if let (Some(true), Some(from)) = (s.take_templates, &s.from) {
                steps.push(RestoreStep::TakeTemplates { from: id(from)? });
                continue;
            }
            if let (Some(ids), Some(from)) = (s.add_spells, &s.from) {
                steps.push(RestoreStep::AddSpells {
                    ids,
                    from: id(from)?,
                });
                continue;
            }
            steps.push(match (s.whole, s.partial, s.adds, s.up_to) {
                (Some(c), ..) => RestoreStep::Whole {
                    capture: id(&c)?,
                    removes: s.removes.unwrap_or(false),
                },
                (_, Some(c), ..) => RestoreStep::Partial(id(&c)?),
                (_, _, Some(c), _) => RestoreStep::Adds(id(&c)?),
                (_, _, _, Some(iteration)) => RestoreStep::UpTo {
                    iteration,
                    held: s
                        .held
                        .unwrap_or_default()
                        .iter()
                        .map(|c| id(c))
                        .collect::<Result<_, _>>()?,
                },
                _ => unreachable!("one of the four, checked above"),
            });
        }
        files.insert(
            name,
            RestoreFile {
                base: row.base,
                steps,
            },
        );
    }
    Ok(Some(Restore { files }))
}

/// The patch's migrations at `path` (its `migrations.toml`), in its order; none without the file.
///
/// # Errors
/// A file that does not read; an item or a `to` that is none of the game's items; a `to` of
/// another kind than its item's, or the item itself; both `to` and `remove`, or neither; a
/// `forget` with any of them; a `refund` without `remove`; an empty reason; an item migrated twice.
fn read_migrations<D: Dialect>(
    store: &dyn SourceStore,
    path: &Path,
) -> Result<Vec<Migrate>, Error> {
    if !store.is_file(path) {
        return Ok(Vec::new());
    }
    let text = store.read_to_string(path).map_err(|e| Error::io(path, e))?;
    crate::format::check::<D>(path, &text)?;
    let file: MigrationsFile = toml::from_str(&text).map_err(|e| Error::toml(path, &text, &e))?;
    let item_of = |text: &str, at: &Loc| {
        let words: Vec<&str> = text.split_whitespace().collect();
        D::item(text, &words).ok_or_else(|| {
            Error::source(at, format!("{text:?} is no item: one of {}", D::ITEM_FORMS))
        })
    };
    let kind_of = |item: &str| {
        item.split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    let mut out: Vec<Migrate> = Vec::new();
    for row in file.migrate {
        let at = Loc::new(path, line_of(&text, row.span().start));
        let row = row.into_inner();
        let item = item_of(&row.item, &at)?;
        if out.iter().any(|m| m.item == item) {
            return Err(Error::source(
                &at,
                format!("{item} is migrated twice: a patch says once what becomes of it"),
            ));
        }
        if row.reason.trim().is_empty() {
            return Err(Error::source(
                &at,
                format!("{item}: a migration says why, in `reason`"),
            ));
        }
        if row.forget {
            if row.to.is_some() || row.remove || row.refund.is_some() {
                return Err(Error::source(
                    &at,
                    format!("{item}: `forget` stands alone, without `to`, `remove` or `refund`"),
                ));
            }
            out.push(Migrate {
                item,
                to: MigrateTo::Forgotten,
                reason: row.reason,
                at,
            });
            continue;
        }
        let to = match (row.to, row.remove) {
            (Some(_), true) => {
                return Err(Error::source(
                    &at,
                    format!("{item}: `to` or `remove`, not both"),
                ));
            }
            (None, false) => {
                return Err(Error::source(
                    &at,
                    format!("{item}: say what it becomes, `to = \"...\"` or `remove = true`"),
                ));
            }
            (Some(to), false) => {
                if row.refund.is_some() {
                    return Err(Error::source(
                        &at,
                        format!("{item}: a refund goes with `remove`, not with `to`"),
                    ));
                }
                let to = item_of(&to, &at)?;
                if to == item {
                    return Err(Error::source(
                        &at,
                        format!("{item} becomes itself: a rename that keeps the item needs no migration"),
                    ));
                }
                if kind_of(&to) != kind_of(&item) {
                    return Err(Error::source(
                        &at,
                        format!("{item} becomes {to}, another kind of item"),
                    ));
                }
                MigrateTo::Item(to)
            }
            (None, true) => MigrateTo::Removed {
                refund: row.refund.unwrap_or_default(),
            },
        };
        out.push(Migrate {
            item,
            to,
            reason: row.reason,
            at,
        });
    }
    Ok(out)
}

/// The 1-based line of byte `offset` in `text`.
fn line_of(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].matches('\n').count() + 1
}

/// The pin at `path`, when there is one.
fn read_pin(store: &dyn SourceStore, path: &Path) -> Result<Option<Pin>, Error> {
    if !store.is_file(path) {
        return Ok(None);
    }
    let text = store.read_to_string(path).map_err(|e| Error::io(path, e))?;
    let pin: PinFile = toml::from_str(&text).map_err(|e| Error::toml(path, &text, &e))?;
    for (key, value) in [("source", &pin.source), ("revision", &pin.revision)] {
        if value.trim().is_empty() {
            return Err(Error::source(
                &Loc::new(path, 0),
                format!("{key}: a checkpoint names its snapshot's {key}"),
            ));
        }
    }
    Ok(Some(Pin {
        source: pin.source,
        revision: pin.revision,
        url: pin.url,
        sha256: pin.sha256,
        converter: pin.converter,
        rest: pin.rest,
    }))
}

/// The acknowledgements of the `drift.toml` at `path`.
fn read_drift<D: Dialect>(store: &dyn SourceStore, path: &Path) -> Result<Vec<Ack>, Error> {
    let text = store.read_to_string(path).map_err(|e| Error::io(path, e))?;
    let file: DriftFile = toml::from_str(&text).map_err(|e| Error::toml(path, &text, &e))?;
    let mut out: Vec<Ack> = Vec::new();
    for row in file.drift {
        let at = Loc::at(path, &text, row.span().start);
        let r = row.into_inner();
        let item = match (&r.item, &r.layer, &r.pack) {
            (Some(item), None, None) => {
                match Scope::parse::<D>(item).map_err(|why| Error::source(&at, why))? {
                    Scope::Item(name) => name,
                    Scope::Landblock(_) => {
                        return Err(Error::source(
                            &at,
                            "a drift names one item, not a landblock",
                        ));
                    }
                }
            }
            (None, Some(layer), None) if r.field.is_none() => format!("layer {layer}"),
            (None, None, Some(pack)) if r.field.is_none() => format!("pack {pack}"),
            (None, Some(_), None) => {
                return Err(Error::source(&at, "a layer's drift names no field"));
            }
            (None, None, Some(_)) => {
                return Err(Error::source(&at, "a pack's drift names no field"));
            }
            _ => {
                return Err(Error::source(
                    &at,
                    "a drift names an item, a layer or a pack, one of them",
                ));
            }
        };
        if let Some(prev) = out.iter().find(|a| a.item == item && a.field == r.field) {
            return Err(Error::source(
                &at,
                format!("this drift is acknowledged already ({})", prev.at),
            ));
        }
        out.push(Ack {
            item,
            field: r.field,
            layer: r.layer,
            pack: r.pack,
            take: r.take,
            note: r.note,
            at,
        });
    }
    Ok(out)
}
