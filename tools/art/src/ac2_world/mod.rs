//! The AC2-in-AC1 world: Asheron's Call 2's landmass in Asheron's Call's formats, as a world
//! overlay over Asheron's Call's cell and portal files, built from a player's own installs.
//!
//! [`build`] reads acclient 00.00.11.6096's `client_cell_1.dat`, `client_portal.dat`,
//! `client_local_English.dat` and `client_highres.dat`, and Asheron's Call 2's end-of-retail
//! `cell_1.dat`, `portal.dat`, `local_English.dat` and `highres.dat` (refusing any other files, by
//! SHA-256), and writes the world `ac2-in-ac1` into the overlay folder:
//! - the cell overlay: every one of AC1's 65,025 landblocks as a dense record (3 vertex steps a
//!   24 m cell, 25 x 25 vertices 8 m apart), AC2's ground at its true size with AC2's origin on
//!   AC1's, heights lowered 70.95 m so AC2's sea is at 0 m; `lbi_exists` stays AC1's;
//! - the portal overlay: AC1's region with its grid (3 steps), road width (AC2's) and height table
//!   (fitted to the converted heights) set in place; and the map window's picture (`0x0600127D`),
//!   AC1's parchment frame with the converted land, drawn by Dereth's world map, in its marker
//!   box; AC2's ground pictures as the land slots' terrain textures; AC2's road masks as the
//!   region's road alpha maps, stretched to AC2's road width on the converted squares
//!   ([`roads`]); AC2's own cover (its trees, plants, rocks and grass) as the region's scene types
//!   and scene records, grown by AC1's scenery rules from samples of what AC2's own rules grow,
//!   every model AC2's, so the land names none of AC1's scenery ([`grown`], [`scenes`]); AC2's
//!   placed objects as AC1 statics ([`statics`]), set into the ground as AC2 sets them
//!   ([`buried`]), its ledges an AC1 body does not climb made climbable ([`ledges`], [`climb`]),
//!   its shells standing over rooms of their own made buildings you walk into ([`rooms`]), the
//!   ground filling AC2's holes at their doorways kept under the doorways' floors ([`sills`]);
//!   unless `--sky ac1`, AC2's sky as the region's sky, its models among the new records, with
//!   the world's sky tints beside the region (`0x13000001`), which color it by the hour
//!   ([`sky`]); and AC1's character-creation table (`0x0E000002`) with the world's one starting
//!   area, on dry land by Cragstone and named for the nearest of AC2's towns ([`start`]), or
//!   near the point a world's own `start.toml` gives (`--start FILE`, a world repository's
//!   `land/start.toml`); unless `--names off`, the places record (`0x18000002`): AC2's towns and
//!   landmarks where AC2's map names them, which Dereth's map shows in place of AC1's notes
//!   ([`names`]); and for a world of source format 2, the land record (`0x18000001`): what land
//!   it is (`dereth_pack::land`);
//! - with `--vista FILE` (a world repository's `land/vista.toml`), `vista.toml`: the views Dereth
//!   picks from behind character select, where each camera stands and which way it looks, checked
//!   to read as Dereth reads them;
//! - `environments.tsv`: each AC2 cell mesh a building's rooms or a dungeon is drawn with, and the
//!   environment written for it, with the surfaces its cells name;
//! - `looks.tsv`: the dungeons' meshes' surfaces in every look AC2's dungeons dress their kits in
//!   (an olthoi hive's, a haunted hall's), so a world builder dresses a new room in any of them
//!   with no AC2 files;
//! - `creatures.tsv`: AC2's creatures, every family a creature table names, made into the portal
//!   overlay in ids of their own, each family a creature type of its own, and the ids and creature
//!   type each look's weenie names ([`creatures`]);
//! - with `--objects FILE` (a world repository's `land/objects.tsv`), `objects.tsv`: each AC2
//!   object the list names (a shop's door, say) made into the portal overlay as a setup in ids of
//!   its own, and the setup a weenie names to wear it ([`objects`]);
//! - `ground-names.tsv`: each of the land's grounds (a terrain type and its variant) by its AC2
//!   name in words, for a world builder's terrain brush ([`art::GROUND_NAMES`]);
//! - `world.toml`: the world's own rules for Empyrean (`dungeons_by_cells`, since AC2's dungeons
//!   lie under its land; `own_placements`, since the world is built from AC2's content, not a
//!   world database's);
//! - unless `--names off`, `dungeon-names.tsv`: each AC2 dungeon, the AC1 block it went under
//!   and its name where the portals that lead in give one, from the install's own strings
//!   ([`dungeon_names`]);
//! - every AC2 dungeon written under an AC1 block, those `--vaults LIST` names where it puts
//!   them and the rest under free blocks beyond AC2's landmass ([`vaults`]), and with
//!   `--placements LIST`, `placements.tsv`: the things the world places itself (a
//!   dungeon's portals and the spots they lead to), Empyrean's own placements table, each row's
//!   cell checked to be one the world has.
//!
//! The overlay's iterations are numbered from its content ([`iteration`]): the ledger keeps each
//! content built with its generation, so a world rebuilt with changes is numbered past the one
//! players already hold, and the same content always takes the same numbers.
//!
//! Beside the overlay folder, the build's reports: `README.txt` (how it was made, and its inputs'
//! and outputs' SHA-256), `stats.txt`, `dungeons.tsv` (AC1's dungeon blocks, their cells taken
//! off, and what lies over them now), `dungeons-ac2.tsv` (each AC2 dungeon, the AC1 block it lies
//! under and where its corner stands), `dungeon-cells.tsv` (each AC2 dungeon cell, `XXYYLLLL`, and
//! the AC1 cell it is now), `dungeons-left.tsv` (AC2's cells written nowhere, by block, and why:
//! rooms under more than one shell, a building's passed over, a mesh that makes no cell, or a
//! cell its block's count names that its file doesn't hold), `buildings-ac2.tsv` (each of AC2's
//! buildings with rooms: where it stands, its rooms and those standing beyond its block, its first
//! doorway and the room it leads into), `doorways-ac2.tsv` (each of their doorways out to the
//! land, its floor, and how far its ground stood over the floor before and after it was lowered),
//! `ac1-removed.tsv` (each block's AC1 buildings, their rooms, its statics and its
//! house restrictions left off the converted block), `worst-loss.tsv` (the AC2 vertices the
//! conversion moves most), `kinds.tsv` (each AC2 kind's AC1 slot and variant), `map-picture.png`
//! (the map window's new picture), `ground.tsv` (each terrain slot's AC2 picture),
//! `road-maps.tsv` (each road alpha map's AC2 mask), `cover-kinds.tsv` and `cover-setups.tsv`
//! (AC2's cover kinds and the setups their scenes place), `statics-showing.tsv` (the placed
//! statics left showing above the converted ground where AC2 sets them into its own: past the cap
//! on raising the land, or on a square with a water corner), `statics-joined.tsv` (each group of
//! placed statics standing against each other, moved up or down as one, and how far apart its
//! pieces would have stood moved alone), `statics-surfaces.tsv` (each placed
//! model's material not drawn with its own picture: drawn in a plain color, from a smaller level,
//! or not at all), `statics-made.tsv` (each placed model with weights or a behavior table, and how
//! it was made: still, at rest, or moving), `statics-left.tsv` (each object whose placements are
//! left out, and why), `statics-effects.tsv` (each object that plays effects,
//! whether it draws anything of its own, and the AC1 emitters and lights they became),
//! `cell-objects.tsv` (each object AC2's rooms' and dungeons' cells place, at each scale it is
//! placed at: drawn, drawn playing an effect, an effect's particles alone, or left out and why),
//! `ledges.tsv` (each placement with ledges AC1's bodies do not
//! climb, and the land raised and ramps made for them), `ramps.tsv` (each ramp, and the walk
//! along its foot before and after) and `sky.tsv` (each AC2 sky object of each day, and what it
//! became). The same inputs give the same bytes, the reports too. With `--reports off` (the
//! launcher's builds) only `stats.txt` is written beside the overlay folder, and the overlay
//! folder holds no `creatures.tsv` or `objects.tsv`: the land is the same either way.
//!
//! Everything it writes is made from the player's own installs and stays with them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};

mod art;
mod buried;
mod cleared;
mod clearing;
mod climb;
mod creatures;
mod cutout;
mod dense;
mod dungeon_names;
mod effects;
mod frills;
mod ground;
mod grounded;
mod grown;
pub use grown::Frills;
mod iteration;
mod joined;
mod kinds;
mod layer;
mod ledges;
mod names;
mod objects;
mod passage;
mod pinned;
mod placeholder;
mod polys;
mod region;
mod roads;
mod rooms;
mod scenes;
mod sills;
mod sky;
#[cfg(test)]
mod spiral;
mod start;
mod statics;
mod steep;
mod table;
mod textures;
mod vaults;

use crate::ac2_world::dense::{DenseWorld, Grid};
use crate::ac2_world::ground::Ac2Ground;
use crate::ac2_world::scenes::Key;
use auberean_assets::Context;
use auberean_dat::locate::DatName;
use auberean_world::records::WorldRecords;
use dereth_assets::{CellLandblock, Decode, DenseLand, LandblockInfo, Region, RenderSurface};
use dereth_dat::overlay::{container_name, OverlayDir, OverlayWriter};
use dereth_dat::{DatFile, ModernDat};
use dereth_primitives::{DataId, Vec3};
use dereth_scene::world_map::picture;
use sha2::{Digest, Sha256};

/// The world key the overlay is written for, for a world that names its land by its exact files
/// (before source format 2); a world of format 2 names it by its land and the land's content
/// ([`Numbered::world`]).
const WORLD_KEY: &str = "ac2-in-ac1";

/// The land format this converter makes: what a world's rows depend on in the land (its cells'
/// ids, the dungeons' places, collision, floors). It rises only when one of those changes, and a
/// world of source format 2 is built only by a converter of the format it names. A change of look
/// alone (the cover, the sky, a picture) leaves it.
pub const LAND_FORMAT: u32 = 1;

/// The converter's revision: it rises with any change to what the converter makes from the same
/// installs and recipe, look included, so a land's number ([`dereth_pack::land::land_number`])
/// names its content exactly on every machine. The pinned conversion of the retail-data tier
/// fails on a changed output whose revision did not rise.
pub const LAND_REVISION: u32 = 5;
/// The content this converter makes of the test sets (the whole default conversion of the
/// retail-data tier's AC1 and AC2 files), pinned by that tier for [`LAND_REVISION`]. It moves with
/// any change to what the converter makes there, whether or not the revision rises, and the
/// converter says it beside its land format and revision (`pinned content <digest>`): a launcher
/// whose converter says another pin than the one that built its land builds that land again.
pub const PINNED_CONTENT: &str = "49227c6084f5b6b98e7b4650718c09485eb56ce893a2eba2b60a86250c75a33c";
/// The region record.
const REGION_ID: u32 = 0x1300_0000;
/// The map window's picture.
const MAP_ID: u32 = 0x0600_127D;
/// The character-creation table.
const CHARGEN_ID: u32 = 0x0E00_0002;
/// The overlay's deletions record (its id in the overlay's own range), for the content digest.
const TOMBSTONES_ID: u32 = 0xFFFF_0002;
/// A deletion's mask covering a block's every record, its cells among them.
const BLOCK_FAMILY: u32 = 0xFFFF_0000;
/// Vertex steps a 24 m cell.
const STEPS: usize = 3;
/// The greatest rounding error the fitted height table may make, in meters.
const MAX_ROUNDING: f64 = 2.0;
/// How far round a placed static AC1's scenery is kept off, meters.
const SCENERY_MARGIN: f64 = 4.0;

/// The files read: acclient 00.00.11.6096's, and Asheron's Call 2's at the end of retail as the AC
/// Community Preservation Project archives them and the launcher fetches them, the files players
/// have. Each one the land is drawn from counts, the English strings and the high-resolution
/// pictures as much as the cells and the portal file.
///
/// Each is known by the SHA-256 of the copies players hold, and AC1's also by its records digest
/// ([`dereth_dat::overlay::records_digest`]): the same records in another layout (the launcher's
/// copy of the English strings is one) are the same file to the land.
const INPUTS: [Input; 8] = [
    Input {
        side: Side::Ac1,
        name: "client_cell_1.dat",
        sha256: &["6db0abf00fbceed62c3f1ee842ee7c1f423d732bed77a5b7c102ee89a52ab99e"],
        records: Some("91c96e7cea652377df72b200b0ef4d0427de1fead9202d7aa5e6344b5bfe5364"),
    },
    Input {
        side: Side::Ac1,
        name: "client_portal.dat",
        sha256: &["dc6e500ba22e6b186db7171e3f3345238b6444c85d798adc85e550973b8d12e4"],
        records: Some("2a92f1f908191dcef2b21c68fbda891179feb902db5749b770f9bf3a9cd6f062"),
    },
    Input {
        side: Side::Ac2,
        name: "cell_1.dat",
        sha256: &["49aa87ab218153b38acd763cf8beea5adef171db2836a1a5623c1f32331bf5fa"],
        records: None,
    },
    Input {
        side: Side::Ac2,
        name: "portal.dat",
        sha256: &["d2161c83e662f8009a1733ebb9cb5004f4079dc4feeec0211963178eb6999c7c"],
        records: None,
    },
    Input {
        side: Side::Ac1,
        name: "client_local_English.dat",
        sha256: &[
            "667c8119238b6a586c061d1730b2453aedb3de499affb9ef10df30d639e108ba",
            "e85c820280c88fac7df6c8043f5e24596e9c8774193af4123d756546f78fb2bb",
        ],
        records: Some("5c4f4aeb9e59a51455296c7ec0e520f2b1c26e7f1b1cf7af632516dacb061851"),
    },
    Input {
        side: Side::Ac1,
        name: "client_highres.dat",
        sha256: &["503e0828d14f2f9ccbc31431e1055ac188464bf4b499de37f4c3d5b2d9f3e727"],
        records: Some("5a0cb5f97babb9ff710e3f710432222c74bc53e94a060caba67aa773b920b4cc"),
    },
    Input {
        side: Side::Ac2,
        name: "local_English.dat",
        sha256: &["821851e8995a046780b7eab1b9b212fe774a51ade0a4d1fcc23d69a5f607b2b3"],
        records: None,
    },
    Input {
        side: Side::Ac2,
        name: "highres.dat",
        sha256: &["ff74aab435bed14e746fe133f0a1efdd571834aa1deb04c0e3e84c5a446bec42"],
        records: None,
    },
];

/// A file the land is read from: whose it is, its name, the SHA-256 of each copy players hold,
/// and its records digest, the same in every layout of it (AC1's files).
struct Input {
    side: Side,
    name: &'static str,
    sha256: &'static [&'static str],
    records: Option<&'static str>,
}

impl Input {
    /// Whether the file at `path`, of SHA-256 `got`, is this one: a copy players hold, or one
    /// holding the same records.
    fn holds(&self, path: &Path, got: &str) -> bool {
        self.sha256.contains(&got)
            || self.records.is_some_and(|want| {
                DatFile::open(path)
                    .ok()
                    .and_then(|f| dereth_dat::overlay::records_digest(&f).ok())
                    .is_some_and(|d| crate::ac2_world::iteration::hex(&d) == want)
            })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Ac1,
    Ac2,
}

/// What a world build is asked to do.
#[derive(Debug, Clone)]
pub struct Args {
    /// The Asheron's Call install (acclient 00.00.11.6096's files).
    pub ac1: PathBuf,
    /// The Asheron's Call 2 install (its end-of-retail files).
    pub ac2: PathBuf,
    /// The overlay folder written.
    pub out: PathBuf,
    /// The height table: `fitted` to the converted heights, or `ac2`'s own.
    pub table: String,
    /// The most levels of detail a static's models are given (one unless asked).
    pub levels: usize,
    /// Whether the portal overlay names AC2's towns and landmarks (its places record); on unless
    /// asked.
    pub names: bool,
    /// AC2 dungeons written under AC1 blocks (`--vaults`, [`vaults`]).
    pub vaults: Option<PathBuf>,
    /// The world's own placements (`--placements`), written beside the rules.
    pub placements: Option<PathBuf>,
    /// Where new characters start (`--start`, a `start.toml`): a world's own, else the tool's
    /// ([`start::START_TOML`]).
    pub start: Option<PathBuf>,
    /// The views behind character select (`--vista`, a `vista.toml`), copied into the overlay
    /// folder; none unless given.
    pub vista: Option<PathBuf>,
    /// Whether AC2's frills (its grass and small plants, drawn only near the viewer in AC2) are
    /// grown with its cover ([`grown`]): those that stand upright, without the grass and the frills
    /// that lie along the ground, unless asked (`--frills on` grows every one, `--frills off` none).
    /// The cover's trees, bushes and rocks grow either way.
    pub frills: grown::Frills,
    /// Whether the land grows by AC2's own scenery as its scenery layer (`--scenery layer`, the
    /// default: [`layer`]), or by AC1 scenes made of samples of it (`--scenery scenes`).
    pub scenery_layer: bool,
    /// The AC2 objects the land does not grow (`--scenery-omit`, a list read from the world
    /// repository: [`layer::read_omit`]), and the single placed statics it leaves out, each an
    /// AC2 block and an entity's index there ([`layer::read_omit_placed`]). With one, `--frills`
    /// grows every frill it does not name unless asked otherwise.
    pub scenery_omit: Option<PathBuf>,
    /// The AC2 objects made as looks a world's rows wear (`--objects`, a list read from the world
    /// repository: [`objects`]).
    pub objects: Option<PathBuf>,
    /// The sky: AC2's (`--sky ac2`, the default), every day or the `--sky-day`th alone, with its
    /// tints ([`sky`]); or AC1's own (`--sky ac1`).
    pub sky: bool,
    pub sky_day: Option<usize>,
    /// The ledger of the contents written so far, each with its generation ([`iteration`]).
    pub ledger: PathBuf,
    /// Whether to build from installs whose files are not the expected ones (`--any-install`),
    /// which may give a world that matches no one else's.
    pub any_install: bool,
    /// The land the world repository pins (`[land]`), which the build must be unless it is a new
    /// land.
    pub pin: Option<Pin>,
    /// Whether the build is a new land (`--new-land`): content the repository does not pin yet,
    /// numbered in its ledger as the next generation; for a world of format 2, a recipe its
    /// recipe ledger does not hold yet, added to it.
    pub new_land: bool,
    /// Whether the build writes its reports (`--reports on|off`, on unless told): off, it writes
    /// beside the overlay folder only `stats.txt`, and no `creatures.tsv` or `objects.tsv` in it.
    pub reports: bool,
    /// The land a world of source format 2 asks for, by format and recipe; `None` for a world that
    /// pins its land's exact content ([`Self::pin`]).
    pub land: Option<FormatLand>,
    /// The command line, for the build's notes.
    pub command: String,
}

/// The land a world repository pins in its `[land]`: its content digest and generation, and the
/// converter's commit it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub content: String,
    pub generation: u32,
    pub converter: Option<String>,
}

/// The land a world repository of source format 2 asks for: the land format it needs, its recipe
/// and the ledger that numbers recipes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatLand {
    /// The world's key, which the land's overlay names with its number.
    pub key: String,
    /// The land format the world needs.
    pub land_format: u32,
    /// The digest of the converter's arguments and the files they name.
    pub recipe: [u8; 32],
    /// The world's recipe ledger.
    pub recipes: PathBuf,
}

/// A land of a world of format 2, numbered: its recipe's generation, whether the recipe is new
/// to the world's ledger, the land's number and the world's key, which its overlay names with the
/// number and the content ([`Self::world`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Numbered {
    pub recipe_generation: u32,
    pub new_recipe: bool,
    pub land: u32,
    pub key: String,
}

impl Numbered {
    /// The world the land's overlay names once its content is known (`content`, the digest of
    /// what it holds): its key, its number and its content
    /// ([`dereth_dat::overlay::land_content_world`]), so a land built again with other content is
    /// another world to a client that holds the one before, and is sent to it.
    #[must_use]
    pub fn world(&self, content: &[u8; 32]) -> String {
        dereth_dat::overlay::land_content_world(&self.key, self.land, content)
    }
}

/// The converter's version: a hash of its own code and tables, which decide what land it makes
/// from the same installs (the build script's). `newdereth-world` says it first, and alone with
/// `--version`.
pub const CONVERTER: &str = env!("DERETH_ART_CONVERTER");

/// The usage line of `dereth-art newdereth-world`.
pub const WORLD_USAGE: &str = "dereth-art newdereth-world --world FILE --dats DIR --ac2-dats DIR --out DIR [--new-land] [--any-install]";

/// The options a world repository's `converter_args` may not give: the command line gives them,
/// or `[land]` does.
const NOT_IN_CONVERTER_ARGS: [&str; 4] = ["--ac1", "--ac2", "--out", "--ledger"];

/// The options whose value is a file, read from the world repository's folder.
const FILE_OPTIONS: [&str; 6] = [
    "--vaults",
    "--placements",
    "--start",
    "--vista",
    "--scenery-omit",
    "--objects",
];

/// The options a world repository's `converter_args` may give.
pub const CONVERTER_ARGS: &str = "[--table fitted|ac2] [--levels 1|2|3] [--names on|off] [--frills upright|on|off] [--scenery layer|scenes] [--scenery-omit FILE] [--objects FILE] [--sky ac2|ac1] [--sky-day 1-7] [--vaults FILE --placements FILE] [--start FILE] [--vista FILE] [--any-install]";

impl Args {
    /// The arguments after `newdereth-world`: the world repository's `world.toml` (`--world`),
    /// whose `[land]` gives the converter's arguments, the ledger and the land it pins; the AC1
    /// install (`--dats`), the AC2 install (`--ac2-dats`) and the overlay folder (`--out`); and
    /// `--new-land` to build land the repository does not pin yet, `--any-install` to build from
    /// installs whose files are not the expected ones, and `--reports off` to write none of the
    /// build's reports. The files `[land]` names are read from the repository's folder.
    ///
    /// # Errors
    /// An argument missing or unknown, or a `world.toml` that does not read or has no `[land]`.
    pub fn parse_world(args: &[String]) -> Result<Self, String> {
        let (mut world, mut dats, mut ac2, mut out, mut new_land) = (None, None, None, None, false);
        let (mut reports, mut any_install) = (true, false);
        let mut a = args.iter();
        while let Some(k) = a.next() {
            if k == "--new-land" {
                new_land = true;
                continue;
            }
            if k == "--any-install" {
                any_install = true;
                continue;
            }
            let v = a
                .next()
                .ok_or_else(|| format!("{k} needs a value"))?
                .clone();
            match k.as_str() {
                "--world" => world = Some(PathBuf::from(v)),
                "--dats" => dats = Some(v),
                "--ac2-dats" => ac2 = Some(v),
                "--out" => out = Some(v),
                "--reports" => {
                    reports = match v.as_str() {
                        "on" => true,
                        "off" => false,
                        _ => return Err(format!("--reports {v}: on or off")),
                    };
                }
                _ => return Err(format!("unknown argument {k} {v}")),
            }
        }
        let world: PathBuf = world.ok_or("--world")?;
        let text =
            std::fs::read_to_string(&world).map_err(|e| format!("{}: {e}", world.display()))?;
        let doc: toml::Table =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", world.display()))?;
        let land = doc
            .get("land")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| format!("{}: no [land]", world.display()))?;
        let folder = world.parent().unwrap_or(Path::new("."));
        let from_folder = |v: &str| folder.join(v).to_string_lossy().into_owned();
        let asked = dereth_pack::land::of_text(&text, folder)
            .map_err(|e| format!("{}: {e}", world.display()))?
            .filter(dereth_pack::land::WorldLand::by_format);
        let mut flags: Vec<String> = vec![
            "--ac1".into(),
            dats.ok_or("--dats")?,
            "--ac2".into(),
            ac2.ok_or("--ac2-dats")?,
            "--out".into(),
            out.ok_or("--out")?,
        ];
        // A world of format 2 numbers its land by recipe, and keeps no ledger of contents.
        if asked.is_none() {
            let ledger = land
                .get("ledger")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| format!("{}: [land] names no ledger", world.display()))?;
            flags.extend(["--ledger".into(), from_folder(ledger)]);
        }
        let given = land.get("converter_args").map_or(Ok(Vec::new()), |v| {
            v.as_array()
                .and_then(|a| {
                    a.iter()
                        .map(|x| x.as_str().map(str::to_owned))
                        .collect::<Option<Vec<_>>>()
                })
                .ok_or_else(|| {
                    format!(
                        "{}: [land] converter_args is not a list of words",
                        world.display()
                    )
                })
        })?;
        let mut given = given.into_iter();
        while let Some(k) = given.next() {
            if NOT_IN_CONVERTER_ARGS.contains(&k.as_str()) {
                return Err(format!(
                    "{}: [land] converter_args gives {k}, which the command line or [land] gives",
                    world.display()
                ));
            }
            let file = FILE_OPTIONS.contains(&k.as_str());
            flags.push(k);
            if file {
                if let Some(v) = given.next() {
                    flags.push(from_folder(&v));
                }
            }
        }
        if any_install {
            flags.push("--any-install".into());
        }
        let mut parsed = Self::parse(&flags)?;
        parsed.pin = match (
            land.get("content_sha256").and_then(toml::Value::as_str),
            land.get("generation").and_then(toml::Value::as_integer),
        ) {
            (Some(c), Some(g)) => Some(Pin {
                content: c.to_owned(),
                generation: u32::try_from(g)
                    .map_err(|_| format!("{}: [land] generation {g}", world.display()))?,
                converter: land
                    .get("converter_commit")
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned),
            }),
            _ => None,
        };
        if let Some(w) = asked {
            // A format 2 world's exact pins are its provenance (`[land.authored]`), never checked.
            parsed.pin = None;
            parsed.land = Some(FormatLand {
                key: w.key.clone(),
                land_format: w.land_format.unwrap_or_default(),
                recipe: w.recipe,
                recipes: w.recipes.clone().unwrap_or_default(),
            });
        }
        parsed.new_land = new_land;
        parsed.reports = reports;
        parsed.command = std::iter::once("dereth-art newdereth-world".to_owned())
            .chain(args.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ");
        Ok(parsed)
    }

    /// The converter's own options, as a world repository's `converter_args` gives them, with
    /// the installs, the overlay folder and the ledger.
    ///
    /// # Errors
    /// An argument that is not one of [`CONVERTER_ARGS`] or the installs, the folder and the
    /// ledger, or a required one missing.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let (mut ac1, mut ac2, mut out, mut tab) = (None, None, None, "fitted".to_owned());
        let mut levels = 1;
        let mut names = true;
        let mut vaults = None;
        let mut placements = None;
        let mut start = None;
        let mut vista = None;
        let mut frills = None;
        let mut scenery_layer = true;
        let mut scenery_omit = None;
        let mut objects = None;
        let (mut sky, mut sky_day) = (true, None);
        let mut ledger = None;
        let mut any_install = false;
        let mut a = args.iter();
        while let Some(k) = a.next() {
            if k == "--any-install" {
                any_install = true;
                continue;
            }
            let v = a
                .next()
                .ok_or_else(|| format!("{k} needs a value"))?
                .clone();
            match k.as_str() {
                "--ac1" => ac1 = Some(PathBuf::from(v)),
                "--ac2" => ac2 = Some(PathBuf::from(v)),
                "--out" => out = Some(PathBuf::from(v)),
                "--table" if v == "fitted" || v == "ac2" => tab = v,
                "--names" if v == "on" || v == "off" => names = v == "on",
                "--frills" if v == "on" => frills = Some(grown::Frills::On),
                "--frills" if v == "off" => frills = Some(grown::Frills::Off),
                "--frills" if v == "upright" => frills = Some(grown::Frills::Upright),
                "--scenery" if v == "layer" || v == "scenes" => scenery_layer = v == "layer",
                "--scenery-omit" => scenery_omit = Some(PathBuf::from(v)),
                "--objects" => objects = Some(PathBuf::from(v)),
                "--sky" if v == "ac2" || v == "ac1" => sky = v == "ac2",
                "--sky-day" => {
                    sky_day = Some(
                        v.parse::<usize>()
                            .ok()
                            .filter(|n| (1..=7).contains(n))
                            .ok_or_else(|| format!("--sky-day {v}: 1 to 7"))?,
                    );
                }
                "--vaults" => vaults = Some(PathBuf::from(v)),
                "--placements" => placements = Some(PathBuf::from(v)),
                "--start" => start = Some(PathBuf::from(v)),
                "--vista" => vista = Some(PathBuf::from(v)),
                "--ledger" => ledger = Some(PathBuf::from(v)),
                "--levels" => {
                    levels = v
                        .parse::<usize>()
                        .ok()
                        .filter(|n| (1..=statics::MAX_LEVELS).contains(n))
                        .ok_or_else(|| format!("--levels {v}: 1 to {}", statics::MAX_LEVELS))?;
                }
                _ => return Err(format!("unknown argument {k} {v}")),
            }
        }
        let out: PathBuf = out.ok_or("--out")?;
        let ledger = ledger.unwrap_or_else(|| beside_of(&out).join("generations.tsv"));
        Ok(Self {
            ac1: ac1.ok_or("--ac1")?,
            ac2: ac2.ok_or("--ac2")?,
            out,
            table: tab,
            levels,
            names,
            vaults,
            placements,
            start,
            vista,
            frills: frills.unwrap_or(if scenery_omit.is_some() {
                grown::Frills::On
            } else {
                grown::Frills::Upright
            }),
            scenery_layer,
            scenery_omit,
            objects,
            sky,
            sky_day,
            ledger,
            any_install,
            pin: None,
            new_land: false,
            reports: true,
            land: None,
            command: std::iter::once("dereth-art newdereth-world".to_owned())
                .chain(args.iter().cloned())
                .collect::<Vec<_>>()
                .join(" "),
        })
    }
}

fn sha256(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 8 << 20];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The land a world of format 2 asks for, numbered, before anything is built: refused when the
/// world needs another land format than this converter makes (saying `refused format <the
/// world's> <this converter's>` on standard output, for the launcher), or when its recipe ledger
/// does not hold its recipe and the build is not a new land.
///
/// # Errors
/// The refusals, a ledger that does not read, or a land number past the bounds.
pub fn number_land(l: &FormatLand, new_land: bool) -> Result<Numbered, String> {
    if l.land_format != LAND_FORMAT {
        println!("refused format {} {LAND_FORMAT}", l.land_format);
        return Err(format!(
            "the world needs land format {}, and this converter makes format {LAND_FORMAT}: {}",
            l.land_format,
            if l.land_format > LAND_FORMAT {
                "build it with a newer Dereth"
            } else {
                "the world is older than this Dereth: update the world"
            }
        ));
    }
    let text = match std::fs::read_to_string(&l.recipes) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", l.recipes.display())),
    };
    let mut ledger = crate::ac2_world::iteration::Ledger::parse(&text)?;
    let (recipe_generation, new_recipe) = ledger.generation(&l.recipe);
    if new_recipe && !new_land {
        return Err(format!(
            "the world's recipe ledger {} doesn't hold its land's recipe ({}): the world's author adds it with --new-land and commits the line",
            l.recipes.display(),
            crate::ac2_world::iteration::hex(&l.recipe)
        ));
    }
    let land = dereth_pack::land::land_number(LAND_REVISION, recipe_generation)?;
    Ok(Numbered {
        recipe_generation,
        new_recipe,
        land,
        key: l.key.clone(),
    })
}

/// Adds a new recipe to the world's recipe ledger, once the land it makes is built.
fn record_recipe(l: &FormatLand) -> Result<(), String> {
    let text = match std::fs::read_to_string(&l.recipes) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", l.recipes.display())),
    };
    let mut ledger = crate::ac2_world::iteration::Ledger::parse(&text)?;
    if ledger.generation(&l.recipe).1 {
        std::fs::write(&l.recipes, ledger.text())
            .map_err(|e| format!("{}: {e}", l.recipes.display()))?;
    }
    Ok(())
}

/// Refuses a build that is not the land the world repository pins, before its ledger is
/// touched, unless it is a new land: other content, or the pinned content numbered another
/// generation (the ledger is not the repository's own, or is older than it).
fn check_pin(args: &Args, content: &str, generation: u32, new_content: bool) -> Result<(), String> {
    if args.new_land {
        return Ok(());
    }
    let Some(pin) = &args.pin else {
        return Err(format!(
            "the world pins no land yet (content {content}): --new-land builds it as a new land"
        ));
    };
    if pin.content != content {
        let this = if new_content {
            "a land the world's ledger doesn't list".to_owned()
        } else if generation > pin.generation {
            format!("the ledger's generation {generation}, a newer land")
        } else {
            format!("the ledger's generation {generation}, an older land")
        };
        let by = pin
            .converter
            .as_deref()
            .map(|c| format!(", made by the converter at dereth {}", short(c)))
            .unwrap_or_default();
        return Err(format!(
            "this converter makes another land than the world pins: the world's land is generation {}{by}, and this one is {this}. Move the world to the land this converter makes, or build with the converter the world pins; --new-land builds this one as a new land of its own (content {content})",
            pin.generation
        ));
    }
    if new_content {
        return Err(format!(
            "the ledger {} doesn't hold the land the world pins (generation {}): it isn't the world's own ledger, or is older than it",
            args.ledger.display(),
            pin.generation
        ));
    }
    if pin.generation != generation {
        return Err(format!(
            "the ledger {} numbers the pinned land generation {generation}, the world pins generation {}: it isn't the world's own ledger",
            args.ledger.display(),
            pin.generation
        ));
    }
    Ok(())
}

/// The line a build refused for the world's pinning another land says on standard output, for the
/// launcher to say it in its own words: `refused land <the world's generation> <the converter the
/// world names, or -> <this land's generation in the world's ledger, or ->`. `None` for any other
/// build.
fn refusal(args: &Args, content: &str, generation: u32, new_content: bool) -> Option<String> {
    let pin = args
        .pin
        .as_ref()
        .filter(|p| !args.new_land && p.content != content)?;
    Some(format!(
        "refused land {} {} {}",
        pin.generation,
        pin.converter.as_deref().map_or("-", short),
        if new_content {
            "-".to_owned()
        } else {
            generation.to_string()
        }
    ))
}

/// A commit as it is said: its first nine digits.
fn short(commit: &str) -> &str {
    commit.get(..9).unwrap_or(commit)
}

/// Every input's SHA-256, refusing a file that is not the expected one.
fn check_inputs(args: &Args) -> Result<Vec<String>, String> {
    let lines = std::thread::scope(|s| {
        let jobs: Vec<_> = INPUTS
            .iter()
            .map(|input| {
                let dir = if input.side == Side::Ac1 {
                    &args.ac1
                } else {
                    &args.ac2
                };
                let path = dir.join(input.name);
                let any = args.any_install;
                s.spawn(move || -> Result<String, String> {
                    let got = sha256(&path)?;
                    let want = input.sha256.join(" or ");
                    if input.sha256.contains(&got.as_str()) {
                        return Ok(format!("{got}  {}", path.display()));
                    }
                    if input.holds(&path, &got) {
                        return Ok(format!(
                            "{got}  {} (another layout of the expected file's records)",
                            path.display()
                        ));
                    }
                    if any {
                        eprintln!(
                            "{} is not the expected file (SHA-256 {got}, expected {want}): built from it anyway, so this world may not match anyone else's",
                            path.display()
                        );
                        return Ok(format!(
                            "{got}  {} (not the expected file, {want})",
                            path.display()
                        ));
                    }
                    Err(format!(
                        "{} is not the expected file (SHA-256 {got}, expected {want}); --any-install builds from it anyway",
                        path.display()
                    ))
                })
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.join().expect("a hashing thread"))
            .collect::<Result<Vec<_>, _>>()
    })?;
    Ok(lines)
}

/// AC2's ground, world-wide, and its height table and road width.
fn read_ac2(
    dir: &Path,
) -> Result<
    (
        Ac2Ground,
        [f32; 256],
        f32,
        Vec<crate::ac2_world::steep::Steep>,
    ),
    String,
> {
    read_ac2_area(dir, (0, 0), 255)
}

/// AC2's ground over the `blocks` x `blocks` blocks from AC2 block `origin` (the world's own
/// blocks numbered from it), and its height table and road width.
fn read_ac2_area(
    dir: &Path,
    origin: (usize, usize),
    blocks: usize,
) -> Result<
    (
        Ac2Ground,
        [f32; 256],
        f32,
        Vec<crate::ac2_world::steep::Steep>,
    ),
    String,
> {
    let open = |n: DatName| {
        let p = n.in_dir(dir);
        auberean_dat::DatFile::open(&p).map_err(|e| format!("{}: {e}", p.display()))
    };
    let portal = open(DatName::Portal)?;
    let cell = open(DatName::Cell(1))?;
    let ctx = Context::from_portal(&portal).map_err(|e| format!("AC2 property list: {e:?}"))?;
    let w = WorldRecords::new(portal, cell, None, ctx);
    let r = w.region().map_err(|e| format!("AC2 region: {e:?}"))?;
    let land = &r.land;
    let grid = land.grid();
    let squares = grid.cells_per_side * grid.vertices_per_cell;
    let square_len = f64::from(grid.cell_length) / grid.vertices_per_cell as f64;
    let mut g = Ac2Ground::new(blocks, squares, square_len, land.spec.split);
    let water = r.water.as_ref().ok_or("AC2's region has no water")?;
    let n = (squares + 1) * (squares + 1);
    let mut held = 0;
    for bx in 0..blocks {
        for by in 0..blocks {
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            let (x, y) = ((origin.0 + bx) as i32, (origin.1 + by) as i32);
            g.plane[bx * blocks + by] =
                water.block(land, x, y, f32::NEG_INFINITY).map(|b| b.height);
            let Some(lb) = w.landblock(x, y) else {
                continue;
            };
            if lb.heights.len() != n || lb.vertices.len() != n {
                return Err(format!("AC2 block {bx:02X}{by:02X} is not {n} vertices"));
            }
            let h: Vec<f32> = lb
                .heights
                .iter()
                .map(|&b| land.heights[usize::from(b)])
                .collect();
            let byte = |f: auberean_world::land::Field| -> Vec<u8> {
                lb.vertices
                    .iter()
                    .map(|&v| u8::try_from(f.of(v)).unwrap_or(u8::MAX))
                    .collect()
            };
            g.put_block(
                bx,
                by,
                &h,
                &byte(land.word.terrain),
                &byte(land.word.scene),
                &byte(land.word.road),
            );
            held += 1;
        }
    }
    eprintln!("AC2: {held} blocks, {squares} squares of {square_len} m a block");
    // Each vertex's material group, by its slope as AC2 works it out, and the steep variants.
    let (by_kind, steep) = crate::ac2_world::steep::allocate(&r.terrain, &r.surface);
    let side = g.side();
    let groups = crate::ac2_world::dense::par_map(side, |gx| {
        (0..side)
            .map(|gy| {
                let k = gx * side + gy;
                if g.height[k].is_nan() {
                    return 0;
                }
                #[allow(clippy::cast_possible_wrap)]
                let pitch = g.pitch(gx as i64, gy as i64);
                crate::ac2_world::steep::surface_of(&r.terrain, &r.surface, u32::from(g.kind[k]))
                    .and_then(|s| crate::ac2_world::steep::group_at(s, pitch))
                    .and_then(|gi| u8::try_from(gi).ok())
                    .unwrap_or(0)
            })
            .collect::<Vec<u8>>()
    });
    g.group = groups.into_iter().flatten().collect();
    g.steep = by_kind;
    for v in &steep {
        eprintln!(
            "steep: slot {} variant {} draws AC2 material {:08X} for kinds and groups {:?}",
            v.slot, v.variant, v.material, v.from
        );
    }
    Ok((g, land.heights, land.road_width, steep))
}

/// Percentiles and mean of a set of errors.
fn summary(mut v: Vec<f32>) -> String {
    if v.is_empty() {
        return "none".into();
    }
    v.sort_by(f32::total_cmp);
    let n = v.len();
    let mean = v.iter().map(|&x| f64::from(x)).sum::<f64>() / n as f64;
    // LINT-OK: an index into the list, from a fraction of its length.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let p = |q: f64| v[((n as f64 - 1.0) * q).round() as usize];
    let over = |t: f32| v.iter().filter(|&&x| x > t).count();
    format!(
        "n {n}, mean {mean:.3} m, p50 {:.3}, p99 {:.3}, max {:.3}; over 1 m {}, over 2 m {}, over 5 m {}",
        p(0.5),
        p(0.99),
        v[n - 1],
        over(1.0),
        over(2.0),
        over(5.0)
    )
}

/// The rounding error of `t` over the converted land vertices.
fn rounding_errors(w: &DenseWorld, t: &[f32; 256]) -> Vec<f32> {
    w.vertex
        .iter()
        .filter(|v| !v.water)
        .map(|v| {
            let q = t[usize::from(table::quantize(t, f64::from(v.exact)))];
            (q - v.exact).abs()
        })
        .collect()
}

#[allow(clippy::too_many_lines)]
/// Build the world: read both installs and write the overlay folder and the reports beside it.
///
/// Says first which converter it is (`converter <version>`, [`CONVERTER`]), then what it is doing
/// a line at a time on the standard output, `step <what>` ([`step`]), and last
/// `built <overlay folder> <generation>`; returns the generation.
///
/// # Errors
/// An input that is not the expected file, a build that is not the land the world pins
/// ([`Args::pin`]), or a file that will not read or write.
pub fn build(args: &Args) -> Result<u32, String> {
    println!("converter {CONVERTER}");
    println!("land format {LAND_FORMAT} revision {LAND_REVISION}");
    println!("pinned content {PINNED_CONTENT}");
    // A world of format 2 asks for a land by format and recipe: numbered, or refused, before
    // anything is built.
    let numbered = args
        .land
        .as_ref()
        .map(|l| number_land(l, args.new_land))
        .transpose()?;
    // The world a land of a world of format 2 names takes its content, known once its records are:
    // until then (the ledges' trial walks) it goes by its number alone.
    let numbered_key: String = numbered.as_ref().map_or_else(
        || WORLD_KEY.to_owned(),
        |n| dereth_dat::overlay::land_world(&n.key, n.land),
    );
    let world_key = numbered_key.as_str();
    let t0 = std::time::Instant::now();
    eprintln!("checking the inputs' SHA-256");
    step("inputs");
    let fingerprints = check_inputs(args)?;
    // The view behind character select, read before the build so a file that does not read
    // stops it at once.
    let vista = args.vista.as_ref().map(|p| read_vista(p)).transpose()?;
    eprintln!("reading AC2");
    step("ac2");
    let (mut g, ac2_table, ac2_road, steep) = read_ac2(&args.ac2)?;
    // AC2's placeholder land (the copied islands in the far north, the flat specks) left out as
    // sea; the ground as it was kept to show what that changed.
    let whole = g.clone();
    let dropped = placeholder::drop_placeholder_land(&mut g);
    for p in &dropped {
        eprintln!(
            "left out ({:?}): AC2 blocks {:02X}{:02X}-{:02X}{:02X}, {} blocks",
            p.why, p.south_west.0, p.south_west.1, p.north_east.0, p.north_east.1, p.blocks
        );
    }

    let cell_path = args.ac1.join(ModernDat::Cell.file_name());
    let portal_path = args.ac1.join(ModernDat::Portal.file_name());
    let cell = DatFile::open(&cell_path).map_err(|e| format!("{}: {e}", cell_path.display()))?;
    let portal =
        DatFile::open(&portal_path).map_err(|e| format!("{}: {e}", portal_path.display()))?;
    let region_bytes = portal
        .read(DataId(REGION_ID))
        .map_err(|e| format!("AC1 region: {e}"))?;
    let ac1_region = Region::decode_payload(DataId(REGION_ID), &region_bytes)
        .map_err(|e| format!("AC1 region: {e:?}"))?;
    let ld = &ac1_region.land_defs;
    if ld.num_block_length != 255
        || ld.num_block_width != 255
        || ld.square_length != 24.0
        || ld.lblock_length != 8
        || ld.vertex_per_cell != 1
    {
        return Err(format!("AC1's land definitions are not retail's: {ld:?}"));
    }
    let grid = Grid {
        blocks: 255,
        cells: 8,
        cell_len: f64::from(ld.square_length),
        steps: STEPS,
    };

    eprintln!("sampling {} x {} vertices", grid.side(), grid.side());
    step("land");
    let land_before = land_blocks(&DenseWorld::sample(&whole, grid));
    drop(whole);
    let mut w = DenseWorld::sample(&g, grid);
    let land_after = land_blocks(&w);
    // Every AC1 block that lost its land lies over a stretch left out, and no block gained land.
    let gained = land_after
        .iter()
        .zip(&land_before)
        .filter(|&(&a, &b)| a && !b)
        .count();
    let lost: Vec<usize> = (0..land_before.len())
        .filter(|&k| land_before[k] && !land_after[k])
        .collect();
    let over_dropped = |k: usize| {
        let (bx, by) = (k / 255, k % 255);
        let (x0, y0) = (bx as f64 * 192.0, by as f64 * 192.0);
        dropped.iter().any(|p| {
            let len = g.block_len();
            let (sx, sy) = (p.south_west.0 as f64 * len, p.south_west.1 as f64 * len);
            let (ex, ey) = (
                (p.north_east.0 + 1) as f64 * len,
                (p.north_east.1 + 1) as f64 * len,
            );
            x0 < ex && x0 + 192.0 > sx && y0 < ey && y0 + 192.0 > sy
        })
    };
    if gained != 0 || !lost.iter().all(|&k| over_dropped(k)) {
        return Err(format!(
            "leaving out the placeholder land changed other land: {gained} blocks gained, {} lost elsewhere",
            lost.iter().filter(|&&k| !over_dropped(k)).count()
        ));
    }
    let heights: Vec<f32> = w
        .vertex
        .iter()
        .filter(|v| !v.water)
        .map(|v| v.exact)
        .collect();
    let (fitted, fit) = table::fitted(&heights, MAX_ROUNDING);
    eprintln!("fitted table: mean {:.3} m, max {:.3} m", fit.mean, fit.max);
    // The trade between the mean and the greatest error, for the report.
    let mut ladder = String::new();
    for m in [1.0, 1.5, 2.0, 2.5, 5.0, 100.0] {
        let (_, r) = table::fitted(&heights, m);
        let _ = write!(ladder, " {m} m: mean {:.3}, max {:.3};", r.mean, r.max);
    }
    let lowered = table::lowered(&ac2_table);
    if !table::is_valid(&fitted) {
        return Err("the fitted table is not ascending".into());
    }
    let rounding_fitted = summary(rounding_errors(&w, &fitted));
    let rounding_lowered = summary(rounding_errors(&w, &lowered));
    let chosen = if args.table == "ac2" { lowered } else { fitted };
    if !chosen.windows(2).all(|p| p[0] <= p[1]) || chosen[0] != 0.0 {
        return Err("the chosen table is not ascending from 0".into());
    }
    eprintln!("rounding and cutting");
    w.finish(&g, chosen);

    // AC2's placed statics, made as AC1 models and placed at AC2's places, standing on the
    // converted ground as they stood on AC2's.
    eprintln!("placing AC2's statics");
    step("statics");
    // Each part's time, said on the standard error (`time statics.<part> <seconds>`).
    let mut clock = std::time::Instant::now();
    let mut lap = |part: &str| {
        let now = std::time::Instant::now();
        eprintln!(
            "time statics.{part} {:.2}",
            now.duration_since(clock).as_secs_f64()
        );
        clock = now;
    };
    let ac2_art = crate::ac2_look::source::Ac2::open(&args.ac2)?;
    let (mut ids, mut pictures, mut art_records) = (
        art::Ids::default(),
        art::Pictures::default(),
        art::Records::default(),
    );
    let on_dropped = |bx: usize, by: usize| {
        dropped.iter().any(|p| {
            (p.south_west.0..=p.north_east.0).contains(&bx)
                && (p.south_west.1..=p.north_east.1).contains(&by)
        })
    };
    // AC2's buildings with rooms of their own: their shells are made AC1 buildings below, not
    // placed as statics.
    let ac2_world = statics::world_records(&args.ac2)?;
    let rooms_found = rooms::find(&ac2_world);
    let shells_asked = rooms_found.shells();
    lap("rooms-found");
    // The single placements the world's omit list leaves out.
    let omit_text = match &args.scenery_omit {
        Some(p) => std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
        None => String::new(),
    };
    let omit_placed = layer::read_omit_placed(&omit_text)?;
    let (mut statics, standing) = statics::place_statics(
        &args.ac2,
        &ac2_art,
        &on_dropped,
        &omit_placed,
        &under_of(&g, &w),
        &shells_asked,
        &mut pictures,
        &mut ids,
        &mut art_records,
        args.levels,
    )?;
    lap("placed");
    // The converted ground under every placed static pinned to AC2's, then each stood on it.
    let pin_at = pinned::under(&statics.footprints);
    let pin_weights = pinned::weights(&pin_at, &statics.grounded_footprints);
    let (pinned, pinned_past_cap) = w.pin_to(&g, &pin_at, &pin_weights);
    // The statics standing on AC2's ground whose ground the fit still left off AC2's, pinned again
    // by their own footprints alone.
    let again = pinned::still_off(&statics.grounded_footprints, &|x, y| {
        let u = under_of(&g, &w)(x, y)?;
        (!u.2).then(|| w.height_at(x, y, true) - crate::ac2_world::dense::target_at(&g, x, y))
    });
    let again_at = pinned::under(&again);
    let (pinned_again, _) = w.pin_to(&g, &again_at, &vec![pinned::GROUNDED; again_at.len()]);
    lap("pinned");
    let pinned_line = format!(
        "the ground under the placed statics pinned to AC2's: {pinned} vertices moved, {pinned_past_cap} left past the {} m cap ({} m under statics standing on the ground); {} statics standing on the ground pinned again by their own footprints, {pinned_again} vertices moved",
        pinned::CAP,
        pinned::SHOWN_CAP,
        again.len(),
    );
    eprintln!("{pinned_line}");
    statics::stand(&mut statics, standing, &under_of(&g, &w));
    lap("stood");
    eprintln!(
        "statics: {} placed, {} models, left out {:?}",
        statics.placed, statics.models, statics.left_out
    );
    // AC2's buildings with rooms of their own, made AC1 buildings, by the AC1 block each stands in.
    let mut rooms_passed = rooms_found.passed.clone();
    let mut ac2_buildings: std::collections::BTreeMap<(usize, usize), Vec<rooms::Building>> =
        std::collections::BTreeMap::new();
    let mut room_environments = BTreeMap::new();
    // The looks the buildings' rooms dress their meshes in.
    let mut room_looks = rooms::Looks::new();
    // The objects AC2 places in its cells, made once for the buildings' rooms and the dungeons.
    let mut cell_objects = statics::CellObjects::sharing(std::mem::take(&mut statics.shared));
    for b in rooms::make(
        &rooms_found,
        &statics.shells,
        &ac2_world,
        &ac2_art,
        &mut pictures,
        &mut ids,
        &mut art_records,
        &mut rooms_passed,
        &mut statics.by_block,
        &mut room_environments,
        &mut room_looks,
        &mut cell_objects,
        args.levels,
    )? {
        ac2_buildings.entry(b.block).or_default().push(b);
    }
    lap("buildings");
    // The model of the stand-ins entered from the other land cells a doorway spans.
    let stand_in = rooms::stand_in_model(&mut ids, &mut art_records)?;
    let mut stand_ins = rooms::StandIns::default();
    // AC2's dungeons: every AC2 block's cells no building takes as its rooms, those the list names
    // where it puts them, the rest each under a free AC1 block beyond AC2's landmass.
    eprintln!("making AC2's dungeons");
    step("dungeons");
    let listed = match &args.vaults {
        Some(p) => vaults::parse_list(
            &std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
        )?,
        None => Vec::new(),
    };
    // The rooms a shell stands on are no dungeon: a building's, or left out with the building
    // passed over (dungeons-left.tsv).
    let made: std::collections::BTreeSet<(usize, usize, usize)> =
        ac2_buildings.values().flatten().map(|b| b.ac2).collect();
    let mut left: Vec<((usize, usize), usize, &str)> = rooms_found
        .left
        .iter()
        .map(|(b, lows, why)| (*b, lows.len(), *why))
        .chain(
            rooms_found
                .rooms
                .iter()
                .filter(|(k, _)| !made.contains(k))
                .map(|(k, lows)| ((k.0, k.1), lows.len(), "rooms of a building passed over")),
        )
        .collect();
    let mut taken: BTreeMap<(i32, i32), std::collections::BTreeSet<u16>> = BTreeMap::new();
    for (b, lows) in rooms_found
        .rooms
        .iter()
        .map(|(k, lows)| ((k.0, k.1), lows))
        .chain(rooms_found.left.iter().map(|(b, lows, _)| (*b, lows)))
    {
        #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
        // LINT-OK: an AC2 block index, 0 to 254.
        let at = (b.0 as i32, b.1 as i32);
        taken.entry(at).or_default().extend(lows.iter().copied());
    }
    let dungeons = {
        let (bs, wside) = (w.grid.block_squares(), w.grid.side());
        let beyond = |(bx, by): (usize, usize)| {
            (0..=bs)
                .all(|i| (0..=bs).all(|j| w.vertex[(bx * bs + i) * wside + by * bs + j].no_ground))
        };
        let mut free = (0..255usize)
            .rev()
            .flat_map(|x| (0..255usize).map(move |y| (x, y)))
            .filter(|&b| {
                !ac2_buildings.contains_key(&b)
                    && !statics.by_block.contains_key(&b)
                    && !listed.iter().any(|v| v.block == b)
                    && beyond(b)
            });
        vaults::every(&ac2_world, &taken, &listed, &mut free)?
    };
    let mut vault_cells: std::collections::BTreeMap<(usize, usize), Vec<vaults::Made>> =
        std::collections::BTreeMap::new();
    let (mut dungeon_cells, mut dungeon_closed, mut dungeon_lights, mut dungeon_lights_left) =
        (0usize, 0usize, 0usize, 0usize);
    let mut shared = vaults::Shared::with_objects(cell_objects);
    shared.make_environments(
        &dungeons,
        &ac2_world,
        &ac2_art,
        &mut pictures,
        &mut ids,
        &mut art_records,
    )?;
    for (v, lows) in &dungeons {
        let m = vaults::make(
            v,
            lows,
            &ac2_world,
            &ac2_art,
            &mut pictures,
            &mut ids,
            &mut art_records,
            &mut shared,
            args.levels,
        )?;
        dungeon_cells += m.cells.len();
        dungeon_closed += m.closed;
        dungeon_lights += m.lights;
        dungeon_lights_left += m.lights_left;
        if m.cells_left > 0 {
            #[allow(clippy::cast_sign_loss)]
            // LINT-OK: an AC2 block index, 0 to 254.
            left.push((
                (m.ac2.0 as usize, m.ac2.1 as usize),
                m.cells_left,
                "a mesh that makes no cell",
            ));
        }
        vault_cells.entry(m.block).or_default().push(m);
    }
    let environments_tsv = environments_table(&room_environments, shared.environments());
    // Each dungeon piece in every look AC2's dungeons dress their kits in, so a world builder
    // needs no AC2 files to dress a new room in one.
    let own_looks: Vec<(u32, Vec<DataId>)> = shared
        .environments()
        .map(|(m, r)| (m, r.1.clone()))
        .collect();
    let before: std::collections::BTreeSet<DataId> = art_records.0.keys().copied().collect();
    let look_rows = shared.every_look(
        &own_looks,
        &ac2_world,
        &ac2_art,
        &mut pictures,
        &mut ids,
        &mut art_records,
    )?;
    let looks_tsv = looks_table(&look_rows);
    // Each building room's, dungeon cell's and placed static's surface AC2 details with a picture
    // of its own: the picture, as it is, and the record that names it for the surface.
    let surface_detail = surface_detail_record(
        &ac2_world,
        &ac2_art,
        room_environments
            .iter()
            .filter_map(|(&m, r)| Some((m, r.as_ref()?)))
            .chain(shared.environments()),
        room_looks.iter().chain(shared.looks()),
        &statics.details,
        &mut pictures,
        &mut ids,
        &mut art_records,
    )?;
    let pictures_of = |placed: bool| {
        surface_detail
            .entries
            .iter()
            .filter(|e| statics.details.contains_key(&e.surface.raw()) == placed)
            .map(|e| e.texture)
            .collect::<std::collections::BTreeSet<_>>()
    };
    eprintln!(
        "AC2's surface detail: {} surfaces detailed by {} pictures of their own: {} building and dungeon room surfaces by {}, {} placed statics' surfaces by {}",
        surface_detail.entries.len(),
        surface_detail
            .entries
            .iter()
            .map(|e| e.texture)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        surface_detail.entries.len() - statics.details.len(),
        pictures_of(false).len(),
        statics.details.len(),
        pictures_of(true).len(),
    );
    if !surface_detail.entries.is_empty() {
        art_records.add(
            dereth_assets::ac2_content::surface_detail::SURFACE_DETAIL,
            surface_detail.encode(),
        );
    }
    // What the looks no cell is drawn in added: their surfaces and pictures.
    let added = |kind: u32| {
        art_records
            .0
            .iter()
            .filter(|(id, _)| id.raw() >> 24 == kind && !before.contains(id))
            .fold((0usize, 0usize), |(n, b), (_, bytes)| {
                (n + 1, b + bytes.len())
            })
    };
    let (surfaces_added, _) = added(0x08);
    let (pictures_added, picture_bytes) = added(0x06);
    let looks_line = format!(
        "{LOOKS}: {} lines, {} of the dungeons' {} meshes in up to {} more looks each; {surfaces_added} surfaces and {pictures_added} pictures ({picture_bytes} bytes) made for the looks no cell is drawn in",
        look_rows.len(),
        look_rows
            .iter()
            .map(|(m, _, _)| *m)
            .collect::<std::collections::BTreeSet<u32>>()
            .len(),
        own_looks.len(),
        vaults::DUNGEON_LOOKS.len(),
    );
    eprintln!("{looks_line}");
    let dungeons_line = format!(
        "AC2's dungeons: {} written under AC1 blocks ({} where the list puts them), {dungeon_cells} cells, {dungeon_closed} portals left closed, {dungeon_lights} lights placed, {dungeon_lights_left} left out (dungeons-ac2.tsv, dungeon-cells.tsv)",
        dungeons.len(),
        dungeons.iter().filter(|(v, _)| listed.contains(v)).count(),
    );
    let objects_line = format!(
        "AC2's objects in its rooms and dungeons' cells: {} placed ({} drawing nothing but an effect's particles, {} drawn ones playing one too, {} with their effects' lights left out), {} left out {:?} (cell-objects.tsv)",
        shared.objects.placed,
        shared.objects.effects,
        shared.objects.playing,
        shared.objects.lights_left,
        shared.objects.left.values().sum::<usize>(),
        shared.objects.left,
    );
    eprintln!("{objects_line}");
    let cell_objects_tsv = shared.objects.table();
    for x in 0..255usize {
        for y in 0..255usize {
            #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
            // LINT-OK: an AC2 block index, 0 to 254.
            let n = vaults::missing(&ac2_world, (x as i32, y as i32));
            if n > 0 {
                left.push(((x, y), n, "named by its block's count, not in its file"));
            }
        }
    }
    left.sort_unstable();
    let mut dungeons_left_tsv = String::from("ac2_block\tcells\twhy\n");
    let mut left_by: BTreeMap<&str, usize> = BTreeMap::new();
    for ((x, y), n, why) in &left {
        let _ = writeln!(dungeons_left_tsv, "{x:02X}{y:02X}\t{n}\t{why}");
        *left_by.entry(why).or_default() += n;
    }
    let dungeons_line = format!(
        "{dungeons_line}; AC2 cells left out: {} {left_by:?} (dungeons-left.tsv)",
        left_by.values().sum::<usize>()
    );
    eprintln!("{dungeons_line}");
    let rooms_line = format!(
        "AC2's buildings with rooms: {} made, {} rooms ({} over a dungeon, its interior; {} rooms stand outside their block); passed over {rooms_passed:?}",
        ac2_buildings.values().map(Vec::len).sum::<usize>(),
        ac2_buildings
            .values()
            .flatten()
            .map(|b| b.rooms.len())
            .sum::<usize>(),
        ac2_buildings
            .values()
            .flatten()
            .filter(|b| b.rooms.len() > rooms::MOST_ROOMS)
            .count(),
        ac2_buildings
            .values()
            .flatten()
            .flat_map(|b| &b.rooms)
            .filter(|r| {
                let o = r.frame.origin;
                !(0.0..192.0).contains(&o.x) || !(0.0..192.0).contains(&o.y)
            })
            .count()
    );
    eprintln!("{rooms_line}");
    let mut buildings_tsv = String::from(
        "ac2_shell\tac1_block\tx\ty\tz\trooms\trooms_outside_block\tdoorway_x\tdoorway_y\tdoorway_z\tinside_x\tinside_y\tinside_z\n",
    );
    for b in ac2_buildings.values().flatten() {
        let o = b.info.frame.origin;
        let outside = b
            .rooms
            .iter()
            .filter(|r| {
                let p = r.frame.origin;
                !(0.0..192.0).contains(&p.x) || !(0.0..192.0).contains(&p.y)
            })
            .count();
        let (d, i) = b.doorway.unwrap_or_default();
        let _ = writeln!(
            buildings_tsv,
            "{:02X}{:02X}/{}\t{:02X}{:02X}\t{:.2}\t{:.2}\t{:.2}\t{}\t{outside}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}",
            b.ac2.0,
            b.ac2.1,
            b.ac2.2,
            b.block.0,
            b.block.1,
            o.x,
            o.y,
            o.z,
            b.rooms.len(),
            d.x,
            d.y,
            d.z,
            i.x,
            i.y,
            i.z
        );
    }
    // The land raised to cover what AC2 sets into its ground and the converted ground leaves
    // showing, on dry squares and within the cap.
    let wants =
        crate::ac2_world::buried::wants(&statics.covers, w.grid.side(), &|k| w.meters(k), &w.table);
    let raised = w.raise_to(&g, &wants);
    let past_cap = statics.covers.iter().filter(|c| c.past_cap > 0.0).count();
    let on_water = statics.covers.iter().filter(|c| c.wet > 0.0).count();
    let covered = statics.covers.iter().filter(|c| !c.dry.is_empty()).count();
    let buried_line = format!(
        "statics set into AC2's ground: {} placed by where they are set in ({} more than 0.5 m from where their origin put them); {covered} of them showing more than {} m on dry squares, {raised} vertices raised to cover them; left showing more than {} m: {past_cap} past the {} m cap, {on_water} on squares with a water corner (statics-showing.tsv)",
        statics.set_in,
        statics.moved,
        crate::ac2_world::buried::TOLERANCE,
        crate::ac2_world::buried::TOLERANCE,
        crate::ac2_world::buried::CAP,
    );
    eprintln!("{buried_line}");
    let grounded_line = format!(
        "statics standing on AC2's ground, set on their feet: {} placements, {} of them lower than their origin or buried points alone stood them; {} placements set into the ground lowered to settle them where the converted ground sags",
        statics.grounded, statics.grounded_lower, statics.settled,
    );
    eprintln!("{grounded_line}");
    let joined_line = format!(
        "statics standing against each other, moved as one: {} groups of {} placements (statics-joined.tsv); {} placements of {} objects wider than {} m join none",
        statics.groups,
        statics.grouped,
        statics.too_wide.values().sum::<usize>(),
        statics.too_wide.len(),
        crate::ac2_world::joined::WIDEST,
    );
    eprintln!("{joined_line}");
    // The ground filling AC2's holes kept under the floors of the doorways into them, before the
    // ledges are found, so a step this leaves at a doorway is ramped as any other.
    let block_len = grid.spacing() * grid.block_squares() as f64;
    let to_world = |b: (usize, usize), p: Vec3| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        Vec3::new(
            (b.0 as f64 * block_len + f64::from(p.x)) as f32,
            (b.1 as f64 * block_len + f64::from(p.y)) as f32,
            p.z,
        )
    };
    let land_doorways: Vec<(&rooms::Building, sills::Doorway)> = ac2_buildings
        .values()
        .flatten()
        .flat_map(|b| {
            b.to_land.iter().map(move |d| {
                (
                    b,
                    sills::Doorway {
                        corners: d.corners.iter().map(|&c| to_world(b.block, c)).collect(),
                        inside: to_world(b.block, d.inside),
                        floor: d
                            .floor
                            .iter()
                            .map(|t| t.map(|c| to_world(b.block, c)))
                            .collect(),
                    },
                )
            })
        })
        .collect();
    let sills = sills::lower(
        &mut w,
        &g,
        &land_doorways
            .iter()
            .map(|(_, d)| d.clone())
            .collect::<Vec<_>>(),
    );
    let (over_before, over_after) = sills.counts();
    let sills_line = format!(
        "doorways out to the land: {}; their ground over their floor by more than {} m: {over_before} before, {over_after} after, {} vertices lowered (doorways-ac2.tsv)",
        land_doorways.len(),
        sills::TOLERANCE,
        sills.vertices
    );
    eprintln!("{sills_line}");
    let mut doorways_tsv = String::from(
        "ac2_shell\tac1_block\tx\ty\tfloor_z\tinward_x\tinward_y\twidth\tover_before\tover_after\n",
    );
    for ((b, d), (before, after)) in land_doorways.iter().zip(&sills.over) {
        let Some(a) = sills::across(d) else {
            continue;
        };
        let o = |v: &Option<f64>| v.map_or_else(|| "-".to_owned(), |v| format!("{v:.2}"));
        #[allow(clippy::cast_precision_loss)]
        let _ = writeln!(
            doorways_tsv,
            "{:02X}{:02X}/{}\t{:02X}{:02X}\t{:.2}\t{:.2}\t{:.2}\t{:.3}\t{:.3}\t{:.2}\t{}\t{}",
            b.ac2.0,
            b.ac2.1,
            b.ac2.2,
            b.block.0,
            b.block.1,
            a.middle[0] - b.block.0 as f64 * block_len,
            a.middle[1] - b.block.1 as f64 * block_len,
            a.floor,
            a.inward[0],
            a.inward[1],
            a.to - a.from,
            o(before),
            o(after)
        );
    }
    // AC2's ledges AC1's bodies do not climb: the land raised where they drop to the terrain, a
    // collision-only ramp where they drop to another static.
    eprintln!("making AC2's ledges climbable");
    step("ledges");
    let check = climb::Check {
        ac1: &args.ac1,
        cell: &cell,
        portal: &portal,
        region: (
            REGION_ID,
            region::patch(
                &region_bytes,
                u32::try_from(STEPS).unwrap_or(3),
                ac2_road,
                &w.table,
            )?,
        ),
        dir: beside_of(&args.out).join("work").join("ledge-walks"),
        world_key,
        steps: STEPS,
    };
    // The steps of the shells with AC2's rooms are ramped where AC1 does not climb them.
    let steps_of = rooms_found.shells();
    let climb = climb::make(
        &g,
        &mut w,
        &mut statics,
        &steps_of,
        &mut ids,
        &mut art_records,
        &check,
    )?;
    eprintln!("{}", climb.line);
    // A static's collision past its own block, copied into each block it reaches.
    let (copies, crossing) = statics::cross_block_copies(&mut statics, &mut ids, &mut art_records)?;
    let crossing_line = format!(
        "statics whose collision reaches another block: {crossing}, {copies} collision-only copies placed there"
    );
    eprintln!("{crossing_line}");
    let mut busiest: Vec<(usize, (usize, usize))> = statics
        .by_block
        .iter()
        .map(|(b, v)| (v.len(), *b))
        .collect();
    busiest.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    // AC2's own cover, grown by AC1's scenery rules from scenes made of AC2's samples
    // ([`grown`]): every vertex's scene index names, among its terrain type's, the cover kind AC2
    // grows at the AC2 vertex nearest it. A scene index naming no kind, and the last of every type,
    // name an empty scene description.
    let empty_scene = ac1_region
        .scene_info
        .iter()
        .flatten()
        .position(|d| d.scenes.is_empty())
        .and_then(|k| i32::try_from(k).ok())
        .ok_or("AC1's region has no empty scene description")?;
    eprintln!("growing AC2's cover over AC2's world");
    step("cover");
    let ac2_region = ac2_world
        .region()
        .map_err(|e| format!("AC2 region: {e:?}"))?;
    let census = grown::census(&ac2_world, &ac2_region, &g, &on_dropped);
    eprintln!(
        "AC2's cover: {} objects and {} frills on {} blocks ({} at an uneven scale), {} kinds",
        census.total[0],
        census.total[1],
        census.blocks,
        census.uneven,
        census.vertices.len()
    );
    let wside = grid.side();
    let omit = layer::read_omit(&omit_text)?;
    let (
        scene_info,
        scene_lists,
        cover_kinds_tsv,
        cover_setups_tsv,
        cover_samples_tsv,
        cover_line,
        layer_tsvs,
    ) = if args.scenery_layer {
        // The land grows by AC2's own scenery as its scenery layer: no vertex grows a scene of
        // the region's, which keeps AC1's own.
        for v in &mut w.vertex {
            v.word = crate::ac2_world::clearing::without_scenery(v.word);
        }
        eprintln!("writing AC2's scenery as the land's scenery layer");
        let made = layer::write_layer(
            &census,
            &ac2_world,
            &ac2_region,
            &g,
            &on_dropped,
            &layer::Grows {
                frills: args.frills,
                omit: &omit,
            },
            &statics.clearances,
            &ac2_art,
            &mut pictures,
            &mut ids,
            &mut art_records,
            args.levels,
        )?;
        let line = format!(
            "AC2's cover: {} objects and {} frills grown by AC2 on {} blocks, grown by the scenery layer: {} kinds, {} scenes ({} of them frill copies), {} setups ({} at uneven shapes) of {} models, {} placed objects' clearances; {} tiles ({} bytes) and a head of {} bytes; {} points under water grow nothing; not grown, by placements: {:?}; frills {}, {} objects omitted by list",
            census.total[0],
            census.total[1],
            census.blocks,
            made.kinds,
            made.scenes,
            made.frill_scenes,
            made.setups,
            made.variants,
            made.models,
            made.clearances,
            made.tiles,
            made.tile_bytes,
            made.head_bytes,
            made.under_water,
            made.left_out,
            match args.frills {
                grown::Frills::Off => "off",
                grown::Frills::Upright => "upright",
                grown::Frills::On => "on",
            },
            omit.len(),
        );
        eprintln!("{line}");
        let lists = (0..ac1_region.terrain_types.len())
            .map(|_| vec![empty_scene; usize::from(crate::ac2_world::clearing::NO_SCENE) + 1])
            .collect::<Vec<_>>();
        (
            ac1_region.scene_info.clone().unwrap_or_default(),
            lists,
            grown::kinds_tsv(&census, &BTreeMap::new()),
            String::new(),
            String::new(),
            line,
            Some((made.kinds_tsv, made.setups_tsv)),
        )
    } else {
        let kind_table = grown::KindTable::new(&ac2_region);
        let spacing = grid.spacing();
        let key_of = |i: usize, j: usize| {
            g.nearest_vertex(i as f64 * spacing, j as f64 * spacing)
                .and_then(|v| kind_table.key(&g, v))
        };
        let mut corner_counts: BTreeMap<u16, BTreeMap<Key, usize>> = BTreeMap::new();
        for row in crate::ac2_world::dense::par_map(wside.div_ceil(STEPS), |ci| {
            let i = ci * STEPS;
            let mut c: BTreeMap<(u16, Key), usize> = BTreeMap::new();
            for j in (0..wside).step_by(STEPS) {
                if let Some(k) = key_of(i, j) {
                    *c.entry(((w.vertex[i * wside + j].word >> 2) & 0x1F, k))
                        .or_default() += 1;
                }
            }
            c
        }) {
            for ((slot, k), n) in row {
                *corner_counts.entry(slot).or_default().entry(k).or_default() += n;
            }
        }
        let slots = crate::ac2_world::scenes::Slots::from_counts(&corner_counts);
        let indices = crate::ac2_world::dense::par_map(wside, |i| {
            (0..wside)
                .map(|j| slots.index((w.vertex[i * wside + j].word >> 2) & 0x1F, key_of(i, j)))
                .collect::<Vec<u16>>()
        });
        let mut growing_corners = 0usize;
        for (i, row) in indices.into_iter().enumerate() {
            for (j, index) in row.into_iter().enumerate() {
                let v = &mut w.vertex[i * wside + j];
                v.word = (v.word & 0x07FF) | (index << 11);
                growing_corners += usize::from(
                    i % STEPS == 0
                        && j % STEPS == 0
                        && index != crate::ac2_world::clearing::NO_SCENE,
                );
            }
        }
        let kept_keys = slots.all_keys();
        eprintln!(
            "AC2's cover: {} kinds kept on {} terrain types, {growing_corners} land cell corners grow one; folded into a kept kind: {:?}",
            kept_keys.len(),
            slots.keys.len(),
            slots.folded
        );
        eprintln!("sampling AC2's cover");
        let (samples, middles) = grown::tiles(&ac2_world, &ac2_region, &g, &census, &kept_keys);
        let mut cover_samples_tsv = String::from(
            "ac2_scenery_kind	under_water	sample	x_m	y_m	ac1_block	objects	frills
    ",
        );
        for (k, list) in &middles {
            for (n, &(x, y)) in list.iter().enumerate() {
                let t = &samples[k][n];
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let _ = writeln!(
                    cover_samples_tsv,
                    "{:08X}	{}	{n}	{x:.1}	{y:.1}	{:02X}{:02X}	{}	{}",
                    k.0,
                    k.1,
                    (x / grid.cell_len / grid.cells as f64) as usize,
                    (y / grid.cell_len / grid.cells as f64) as usize,
                    t.iter().filter(|o| !o.frill).count(),
                    t.iter().filter(|o| o.frill).count()
                );
            }
        }
        let made = grown::make_scenes(
            &samples,
            &census,
            &ac2_world,
            &ac2_art,
            &mut pictures,
            &mut ids,
            &mut art_records,
            args.levels,
            args.frills,
        )?;
        let cover_line = format!(
            "AC2's cover: {} objects and {} frills grown by AC2 on {} blocks; {} kinds kept on {} terrain types ({growing_corners} land cell corners grow one); {} scenes of up to {} samples a kind, holding {} objects and {} frills ({} setups of {} models); made as built for their idle bends them: {:08X?}; frills' blended pictures cut out: {}; frills' pictures made brighter beside the ground: {}; frills' models drawn only near: {}; left out of the samples {:?}; frills {}",
            census.total[0],
            census.total[1],
            census.blocks,
            kept_keys.len(),
            slots.keys.len(),
            made.scenes,
            grown::TILES_PER_KEY,
            made.objects[0],
            made.objects[1],
            made.setups,
            made.models,
            made.bent,
            made.cut_out,
            made.brightened_pictures,
            made.near_only,
            made.left_out,
            match args.frills {
                grown::Frills::Off => "off",
                grown::Frills::Upright => "upright",
                grown::Frills::On => "on",
            },
        );
        eprintln!("{cover_line}");
        // The region's scene types: AC1's, then one for each kept kind (its samples' scenes, with the
        // ambient sounds of the terrain type it is commonest on), and each terrain type's list.
        let mut scene_info = ac1_region.scene_info.clone().unwrap_or_default();
        let mut desc_of: BTreeMap<Key, i32> = BTreeMap::new();
        for key in &kept_keys {
            let Some(scenes) = made.scenes_of.get(key).filter(|s| !s.is_empty()) else {
                continue;
            };
            let home = corner_counts
                .iter()
                .filter_map(|(slot, c)| c.get(key).map(|n| (*n, *slot)))
                .max()
                .map_or(0, |(_, slot)| slot);
            let stb_index = ac1_region
                .terrain_types
                .get(usize::from(home))
                .and_then(|t| t.scene_types.first())
                .and_then(|&d| usize::try_from(d).ok())
                .and_then(|d| scene_info.get(d))
                .map_or(0, |d| d.stb_index);
            desc_of.insert(*key, i32::try_from(scene_info.len()).unwrap_or(empty_scene));
            scene_info.push(dereth_assets::region::SceneDesc {
                stb_index,
                scenes: scenes.clone(),
            });
        }
        let scene_lists = slots.lists(
            ac1_region.terrain_types.len(),
            &|k| desc_of.get(&k).copied().unwrap_or(empty_scene),
            empty_scene,
        );
        let cover_kinds_tsv = grown::kinds_tsv(&census, &samples);
        (
            scene_info,
            scene_lists,
            cover_kinds_tsv,
            made.tsv,
            cover_samples_tsv,
            cover_line,
            None,
        )
    };
    // The statics keep it off: every cell under a static, or within the margin, names nothing.
    let cells_side = grid.blocks * grid.cells;
    let mut cleared = std::collections::BTreeSet::new();
    for f in &statics.footprints {
        for c in
            crate::ac2_world::clearing::cells_under(*f, SCENERY_MARGIN, grid.cell_len, cells_side)
        {
            cleared.insert(c);
        }
    }
    for &(cx, cy) in &cleared {
        let k = cx * STEPS * wside + cy * STEPS;
        w.vertex[k].word = crate::ac2_world::clearing::without_scenery(w.vertex[k].word);
    }
    eprintln!(
        "scenery cleared from {} cells under the statics",
        cleared.len()
    );
    let mut statics_blocks = String::from("ac1_block\tstatics\n");
    for (n, (bx, by)) in &busiest {
        let _ = writeln!(statics_blocks, "{bx:02X}{by:02X}\t{n}");
    }

    // The loss against AC2's own land vertices: the converted ground at each, exact and rounded.
    eprintln!("measuring the loss");
    let side2 = g.side();
    let rows = par_rows(side2, |gx| {
        let mut out = Vec::new();
        for gy in 0..side2 {
            if !g.is_land(gx, gy) {
                continue;
            }
            let (x, y) = (gx as f64 * g.square_len, gy as f64 * g.square_len);
            let want = table::lower(f64::from(g.height[gx * side2 + gy]));
            #[allow(clippy::cast_possible_truncation)]
            let exact = (w.height_at(x, y, false) - want).abs() as f32;
            #[allow(clippy::cast_possible_truncation)]
            let rounded = (w.height_at(x, y, true) - want).abs() as f32;
            // The steepest rise to a neighbor: a cliff or a spike 10 m wide.
            let h0 = g.height[gx * side2 + gy];
            let mut relief = 0f32;
            for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let (a, b) = (gx as i64 + dx, gy as i64 + dy);
                if a < 0 || b < 0 || a >= side2 as i64 || b >= side2 as i64 {
                    continue;
                }
                // LINT-OK: both checked non-negative and inside the world just above.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let h = g.height[a as usize * side2 + b as usize];
                if !h.is_nan() {
                    relief = relief.max((h - h0).abs());
                }
            }
            out.push((exact, rounded, gx, gy, relief));
        }
        out
    });
    let loss: Vec<(f32, f32, usize, usize, f32)> = rows.into_iter().flatten().collect();
    let big: Vec<&(f32, f32, usize, usize, f32)> = loss.iter().filter(|l| l.1 > 5.0).collect();
    let big_steep = big.iter().filter(|l| l.4 > 10.0).count();
    let loss_exact = summary(loss.iter().map(|l| l.0).collect());
    let loss_rounded = summary(loss.iter().map(|l| l.1).collect());
    let mut worst = loss.clone();
    worst.sort_by(|a, b| b.1.total_cmp(&a.1).then((a.2, a.3).cmp(&(b.2, b.3))));
    let mut worst_tsv = String::from(
        "x_m\ty_m\tac2_block\tac1_block\tac2_height_lowered\tconverted\terror\tsteepest_neighbor_rise\n",
    );
    for &(_, e, gx, gy, relief) in worst.iter().take(200) {
        let (x, y) = (gx as f64 * g.square_len, gy as f64 * g.square_len);
        // LINT-OK: a point of the world, a few tens of thousands of meters, to its block's index.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (lbx, lby) = ((x / 192.0) as usize, (y / 192.0) as usize);
        let want = table::lower(f64::from(g.height[gx * side2 + gy]));
        let _ = writeln!(
            worst_tsv,
            "{x}\t{y}\t{:02X}{:02X}\t{:02X}{:02X}\t{want:.2}\t{:.2}\t{e:.2}\t{relief:.2}",
            gx / g.squares,
            gy / g.squares,
            lbx,
            lby,
            w.height_at(x, y, true)
        );
    }

    // Per AC1 block.
    eprintln!("reading AC1's landblocks");
    step("blocks");
    let s = grid.block_squares();
    let side = grid.side();
    let mut land_blocks = 0;
    let mut part_water = 0;
    let mut all_water = 0;
    let mut edge_blocks = 0;
    let mut basin_blocks = 0;
    let water_vertices = w.vertex.iter().filter(|v| v.water).count();
    let water_vertices_in_ac2 = w.vertex.iter().filter(|v| v.water && !v.no_ground).count();
    let land_vertices = w.vertex.iter().filter(|v| !v.water).count();
    let floored = w.vertex.iter().filter(|v| v.floored).count();
    let edge_vertices = w.edge_rule.iter().filter(|&&e| e).count();
    let mut dungeons = String::from(
        "block\tenv_cells\tconverted_land_vertices\tconverted_water_vertices\tnonzero_heights\tmax_height_m\tstill_all_zero\n",
    );
    let (mut dungeon_count, mut dungeon_land, mut dungeon_nonzero) = (0, 0, 0);
    let cell_rev = dereth_dat::decompose::revision_over(&cell);
    let portal_rev = dereth_dat::decompose::revision_over(&portal);
    if args.out.exists() {
        std::fs::remove_dir_all(&args.out).map_err(|e| format!("{}: {e}", args.out.display()))?;
    }
    std::fs::create_dir_all(&args.out).map_err(|e| format!("{}: {e}", args.out.display()))?;
    // The cell records, with their versions: written once everything the overlay holds is known,
    // in an iteration numbered from it.
    let mut records = Vec::with_capacity(255 * 255);
    // AC1's content taken off the converted blocks, by block and in all; the rooms' numbers, by
    // block, deleted through the overlay where it writes no cell of its own in their place.
    let mut removed = cleared::Removed::default();
    let mut removed_blocks = 0usize;
    let mut removed_tsv =
        String::from("block\tbuildings\trooms\tdungeon_cells\tobjects\trestrictions\n");
    let mut removed_rooms: std::collections::BTreeMap<u32, Vec<u32>> =
        std::collections::BTreeMap::new();
    let mut versions = Vec::with_capacity(255 * 255);
    // Each AC2 dungeon, where it went, and each of its cells' new number.
    let mut dungeons_tsv = String::from(
        "ac2_block\tac1_block\tcorner_x\tcorner_y\tcorner_z\tcells\tfirst_cell\tlast_cell\tportals_closed\tlights\tlights_left\n",
    );
    let mut dungeon_cells_tsv = String::from("ac2_cell\tac1_cell\n");
    // Each AC2 room, of a dungeon or a building, and the AC1 cell it became, for its own light.
    let mut room_pairs: Vec<(u32, u32)> = Vec::new();
    // Each AC2 dungeon written and the AC1 block it went under, for their names.
    let mut placed_dungeons: Vec<(u16, u16)> = Vec::new();
    // Each dungeon's own ambient and fog, by the cells it was given.
    let mut dungeon_light = dereth_assets::ac2_content::dungeon_light::DungeonLight::default();
    // Each block written and how many cells it has, for the placements' cells.
    let mut written_cells: std::collections::BTreeMap<(usize, usize), u32> =
        std::collections::BTreeMap::new();
    // AC2's props standing in buildings' rooms, taken into the rooms.
    let mut props_in_rooms = 0usize;
    for bx in 0..255usize {
        for by in 0..255usize {
            #[allow(clippy::cast_possible_truncation)]
            let id = DataId(((bx as u32) << 24) | ((by as u32) << 16) | 0xFFFF);
            let ac1 = cell
                .read(id)
                .ok()
                .and_then(|b| CellLandblock::decode_payload(id, &b).ok());
            let placed = statics.by_block.get(&(bx, by));
            let with_rooms = ac2_buildings.get(&(bx, by));
            let vaults_here = vault_cells.get(&(bx, by));
            // AC1's landblock info, with its buildings, its cells and its statics taken off: the
            // block's info is written whenever that takes something, so AC1's own is read through
            // only where it held nothing.
            let lid = DataId(id.raw() & 0xFFFF_0000 | 0xFFFE);
            let ac1_cleared = cell
                .read(lid)
                .ok()
                .and_then(|b| LandblockInfo::decode_payload(lid, &b).ok())
                .map(|i| {
                    cleared::clear(&i, &|k| {
                        cell.read(DataId(k)).ok().and_then(|b| {
                            dereth_assets::EnvCell::decode_payload(DataId(k), &b).ok()
                        })
                    })
                });
            if let Some(c) = ac1_cleared.as_ref().filter(|c| c.removed.any()) {
                removed.add(&c.removed);
                removed_blocks += 1;
                let _ = writeln!(
                    removed_tsv,
                    "{bx:02X}{by:02X}\t{}\t{}\t{}\t{}\t{}",
                    c.removed.buildings,
                    c.removed.rooms,
                    c.removed.cells,
                    c.removed.objects,
                    c.removed.restrictions,
                );
                if !c.cell_numbers.is_empty() {
                    removed_rooms.insert(lid.raw() & 0xFFFF_0000, c.cell_numbers.clone());
                }
            }
            let write_info = ac1_cleared.as_ref().is_some_and(|c| c.removed.any())
                || placed.is_some()
                || with_rooms.is_some()
                || vaults_here.is_some();
            let lbi_exists = ac1.as_ref().map_or(0, |l| l.lbi_exists) | u32::from(write_info);
            let (mut land, mut water, mut edge, mut basin) = (0, 0, false, false);
            let (mut nonzero, mut top) = (0, 0f32);
            for i in 0..=s {
                for j in 0..=s {
                    let k = (bx * s + i) * side + by * s + j;
                    let v = &w.vertex[k];
                    if v.water {
                        water += 1;
                    } else {
                        land += 1;
                    }
                    edge |= w.edge_rule[k];
                    basin |= v.floored;
                    if w.height[k] != 0 {
                        nonzero += 1;
                    }
                    #[allow(clippy::cast_possible_truncation)]
                    let m = w.meters(k) as f32;
                    top = top.max(m);
                }
            }
            land_blocks += usize::from(land > 0);
            part_water += usize::from(land > 0 && water > 0);
            all_water += usize::from(land == 0);
            edge_blocks += usize::from(edge);
            basin_blocks += usize::from(basin);
            // AC1's dungeon test: all heights 0, cells, no buildings.
            if ac1
                .as_ref()
                .is_some_and(|l| l.lbi_exists != 0 && l.height.iter().all(|&h| h == 0))
            {
                let lid = DataId(id.raw() & 0xFFFF_0000 | 0xFFFE);
                let info = cell
                    .read(lid)
                    .ok()
                    .and_then(|b| LandblockInfo::decode_payload(lid, &b).ok());
                if let Some(info) = info.filter(|i| i.num_cells > 0 && i.buildings.is_empty()) {
                    dungeon_count += 1;
                    dungeon_land += usize::from(land > 0);
                    dungeon_nonzero += usize::from(nonzero > 0);
                    let _ = writeln!(
                        dungeons,
                        "{bx:02X}{by:02X}\t{}\t{land}\t{water}\t{nonzero}\t{top:.2}\t{}",
                        info.num_cells,
                        nonzero == 0
                    );
                }
            }
            let (words, hs, split, fine) = w.block(bx, by);
            let rec = CellLandblock::from_dense(
                id,
                lbi_exists,
                DenseLand {
                    steps: STEPS,
                    terrain: words.into(),
                    height: hs.into(),
                    split: split.into(),
                    fine: fine.into(),
                },
            );
            let bytes = rec.encode();
            if bytes.len() != 2584 {
                return Err(format!("{id:?}: a dense record of {} bytes", bytes.len()));
            }
            let version = cell
                .base_entry(id)
                .map_or(1, |e| u16::try_from(e.bits >> 16).unwrap_or(1).max(1));
            versions.push(version);
            records.push((id, bytes));
            // AC2's statics, AC2's buildings with rooms and the AC1 buildings copied in, added to
            // what is left of AC1's (its dungeon cells, where it has them).
            if write_info {
                let mut info = ac1_cleared.map_or_else(|| cleared::empty(lid), |c| c.info);
                // AC2's props standing in a building's rooms go with the rooms.
                let mut objects: Vec<dereth_assets::world::ObjectEntry> =
                    placed.into_iter().flatten().cloned().collect();
                let with_rooms: Vec<rooms::Building> = with_rooms
                    .into_iter()
                    .flatten()
                    .cloned()
                    .map(|mut b| {
                        props_in_rooms +=
                            rooms::take_props_inside(&mut objects, &mut b, &art_records, &portal);
                        b
                    })
                    .collect();
                info.objects.extend(objects);
                let mut added = Vec::new();
                for b in &with_rooms {
                    added.push((info.buildings.len(), b));
                    // Each room's AC1 cell, numbered from the block's next, for its own light.
                    let first = 0x0100 + info.num_cells;
                    #[allow(clippy::cast_possible_truncation)] // LINT-OK: block indices, 0 to 254.
                    let block_id = ((bx as u32) << 24) | ((by as u32) << 16);
                    for (k, &ac2) in b.ac2_rooms.iter().enumerate() {
                        room_pairs.push((ac2, block_id | (first + u32::try_from(k).unwrap_or(0))));
                    }
                    for (rid, bytes) in rooms::add(&mut info, b) {
                        versions.push(1);
                        records.push((rid, bytes));
                    }
                }
                let s = rooms::add_stand_ins(&mut info, &added, stand_in);
                stand_ins.added += s.added;
                stand_ins.held += s.held;
                for m in vaults_here.into_iter().flatten() {
                    let first = 0x0100 + info.num_cells;
                    let block = |x: usize, y: usize| u16::try_from((x << 8) | y).ok();
                    if let (Ok(ax), Ok(ay)) = (usize::try_from(m.ac2.0), usize::try_from(m.ac2.1)) {
                        if let (Some(ac2), Some(ac1)) = (block(ax, ay), block(bx, by)) {
                            placed_dungeons.push((ac2, ac1));
                        }
                    }
                    let _ = writeln!(
                        dungeons_tsv,
                        "{:02X}{:02X}\t{bx:02X}{by:02X}\t{:.2}\t{:.2}\t{:.2}\t{}\t{first:04X}\t{:04X}\t{}\t{}\t{}",
                        m.ac2.0,
                        m.ac2.1,
                        m.at.x,
                        m.at.y,
                        m.at.z,
                        m.cells.len(),
                        first + u32::try_from(m.cells.len()).unwrap_or(1) - 1,
                        m.closed,
                        m.lights,
                        m.lights_left
                    );
                    for (&low, &k) in &m.numbers {
                        let _ = writeln!(
                            dungeon_cells_tsv,
                            "{:02X}{:02X}{low:04X}\t{bx:02X}{by:02X}{:04X}",
                            m.ac2.0,
                            m.ac2.1,
                            first + u32::from(k)
                        );
                        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                        // LINT-OK: block coordinates, 0 to 254.
                        room_pairs.push((
                            ((m.ac2.0 as u32 & 0xFF) << 24)
                                | ((m.ac2.1 as u32 & 0xFF) << 16)
                                | u32::from(low),
                            ((bx as u32 & 0xFF) << 24)
                                | ((by as u32 & 0xFF) << 16)
                                | (first + u32::from(k)),
                        ));
                    }
                    if let Some(look) = dungeon_look(&ac2_world, m, (bx, by), first) {
                        dungeon_light.dungeons.push(look);
                    }
                    for (rid, bytes) in rooms::add_cells(&mut info, &m.cells) {
                        versions.push(1);
                        records.push((rid, bytes));
                    }
                }
                written_cells.insert((bx, by), info.num_cells);
                let bytes = info.encode();
                let version = cell
                    .base_entry(lid)
                    .map_or(1, |e| u16::try_from(e.bits >> 16).unwrap_or(1).max(1));
                versions.push(version);
                records.push((lid, bytes));
            }
        }
    }
    eprintln!("props standing in buildings' rooms: {props_in_rooms} taken into the rooms");
    let stand_ins_line = format!(
        "doorways' other land cells: {} stand-ins, {} cells another building holds",
        stand_ins.added, stand_ins.held
    );
    eprintln!("{stand_ins_line}");
    // AC1's rooms taken off, deleted from the cell file as read through the overlay, but for those
    // the overlay writes anew (AC2's rooms and the buildings copied in, numbered from the block's
    // kept cells).
    let deleted_rooms: Vec<DataId> = {
        let written: std::collections::HashSet<u32> =
            records.iter().map(|(id, _)| id.raw()).collect();
        removed_rooms
            .iter()
            .flat_map(|(&block, r)| r.iter().map(move |&k| block | k))
            .filter(|id| !written.contains(id))
            .map(DataId)
            .collect()
    };
    eprintln!(
        "AC1's content left off the converted blocks: {removed:?} in {removed_blocks} blocks; {} rooms deleted",
        deleted_rooms.len()
    );
    // AC2's ground pictures as the land slots' terrain textures, each slot by its own kind and
    // each other kind of the slot on the land by an entry of its own.
    eprintln!("taking AC2's ground pictures");
    step("pictures");
    let mut slot_counts = std::collections::BTreeMap::new();
    for v in w.vertex.iter().filter(|v| !v.water && !v.no_ground) {
        *slot_counts
            .entry(((v.word >> 2) & 0x1F, (v.word >> 7) & 0xF))
            .or_insert(0usize) += 1;
    }
    let ground = art::ground_textures(
        &ac2_art,
        &ac1_region,
        &slot_counts,
        &steep,
        grid.cell_len,
        &mut pictures,
        &mut ids,
        &mut art_records,
    )?;
    // AC2's road masks as AC1's road alpha maps, the road reaching as far into a converted square
    // as AC2's reaches into its own.
    let (road_maps, road_maps_tsv) = art::road_maps(
        &ac2_art,
        &ac1_region,
        g.square_len / grid.spacing(),
        &mut ids,
        &mut art_records,
    )?;
    // Each dungeon's own ambient and fog, beside the region.
    eprintln!(
        "AC2's dungeons' own light: {} dungeons, {} with a fog of their own",
        dungeon_light.dungeons.len(),
        dungeon_light
            .dungeons
            .iter()
            .filter(|d| d.fog.is_some())
            .count()
    );
    if !dungeon_light.dungeons.is_empty() {
        art_records.add(
            dereth_assets::ac2_content::dungeon_light::DUNGEON_LIGHT,
            dungeon_light.encode(),
        );
    }
    // The dungeons' and buildings' rooms lit as AC2 bakes their lights, each vertex's color.
    // One record per block, each read with its block.
    let room_light = dereth_ac2_convert::room_light::bake(&ac2_world, &room_pairs);
    let room_light_blocks =
        dereth_assets::ac2_content::room_light::RoomLight::encode_blocks(&room_light);
    eprintln!(
        "AC2's room light: {} of {} rooms, {} vertices, {} blocks, {} bytes packed, the largest block {}",
        room_light.len(),
        room_pairs.len(),
        room_light.iter().map(|c| c.colors.len()).sum::<usize>(),
        room_light_blocks.len(),
        room_light_blocks.iter().map(|(_, b)| b.len()).sum::<usize>(),
        room_light_blocks.iter().map(|(_, b)| b.len()).max().unwrap_or(0)
    );
    for (id, bytes) in room_light_blocks {
        art_records.add(id, bytes);
    }
    // AC2's sky as AC1's, its models among the new records, and its tints beside the region.
    let sky = if args.sky {
        eprintln!("converting AC2's sky");
        let s = sky::convert(
            &args.ac2,
            &ac2_art,
            &ac1_region,
            args.sky_day,
            &mut ids,
            &mut art_records,
        )?;
        art_records.add(
            dereth_assets::ac2_content::sky_tints::SKY_TINTS,
            s.tints.encode(),
        );
        eprintln!("{}", s.line);
        Some(s)
    } else {
        None
    };
    // Every cut-out picture made, its texels wholly there or clear and black, as AC1's are.
    let cut_out = cutout::cut_out_pictures(&mut art_records, &mut ids)?;
    let cut_out_line = format!(
        "cut-out pictures made as AC1's: {} in place, {} copied for the cut-outs among their surfaces",
        cut_out.made, cut_out.copied
    );
    eprintln!("{cut_out_line}");
    // AC2's creatures, each family in ids of its own, for a world's weenies to name.
    eprintln!("making AC2's creatures");
    let mut creatures_made = creatures::make(&ac2_art, &mut art_records)?;
    // AC2's objects a world's rows wear, each a setup in ids of its own.
    let objects_made = match &args.objects {
        Some(p) => {
            let list = objects::read_list(
                &std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
            )?;
            let made = objects::make(
                &ac2_world,
                &ac2_art,
                &list,
                &mut pictures,
                &mut art_records,
                args.levels,
            )?;
            eprintln!(
                "AC2's objects worn by the world's rows: {} of {} made",
                made.made(),
                list.len()
            );
            Some(made)
        }
        None => None,
    };
    // Every new record's id is free: the converted world names none of AC1's scenery records.
    check_free(&portal, art_records.0.keys().copied())?;
    // Each family's icon a picture: its own drawn one, or one AC1's files hold.
    for f in &creatures_made {
        if let Some(icon) = f.table.icon {
            let held =
                art_records.0.contains_key(&DataId(icon)) || portal.read(DataId(icon)).is_ok();
            if icon >> 24 != 0x06 || !held {
                return Err(format!(
                    "creature {}: its icon {icon:08X} is no picture",
                    f.table.name
                ));
            }
        }
    }
    // Each family a creature type of its own, in AC1's table of their names.
    let ac1_types = portal
        .read(DataId(creatures::TYPES_ID))
        .map_err(|e| format!("AC1 creature types: {e}"))?;
    let ac1_types_read =
        dereth_assets::tables::EnumMapper::decode_payload(DataId(creatures::TYPES_ID), &ac1_types)
            .map_err(|e| format!("AC1 creature types: {e:?}"))?;
    if ac1_types_read.encode() != ac1_types {
        return Err("AC1's creature types do not encode back to their own bytes".into());
    }
    let ac1_types = ac1_types_read;
    art_records.add(
        DataId(creatures::TYPES_ID),
        creatures::number_types(&ac1_types, &mut creatures_made).encode(),
    );
    let tm = ac1_region
        .land_surf
        .tex_merge
        .as_ref()
        .ok_or("AC1's region has no terrain textures")?;
    let patched = region::patch(
        &region_bytes,
        u32::try_from(STEPS).unwrap_or(3),
        ac2_road,
        &chosen,
    )?;
    let patched = crate::ac2_world::textures::append_terrain_textures(
        &patched,
        &tm.terrain_desc,
        &ground.extra,
    )?;
    let patched = crate::ac2_world::textures::patch_terrain_textures(
        &patched,
        &tm.terrain_desc,
        &ground.set,
    )?;
    let patched = crate::ac2_world::textures::patch_road_maps(&patched, &tm.road_maps, &road_maps)?;
    let patched = crate::ac2_world::scenes::splice(
        &patched,
        ac1_region.scene_info.as_deref().unwrap_or_default(),
        &scene_info,
        &ac1_region.terrain_types,
        &scene_lists,
    )?;
    let patched = match &sky {
        Some(s) => sky::splice(&patched, &s.groups)?,
        None => patched,
    };

    // The world's starting area: AC1's creation table with the one area, the dry land nearest the
    // start point on the converted land, named for the nearest of AC2's towns.
    eprintln!("placing the starting area");
    step("start");
    let labels = names::read_labels(&args.ac2)?;
    let block_records: std::collections::HashMap<u32, &[u8]> = records
        .iter()
        .filter(|(id, _)| id.raw() & 0xFFFF == 0xFFFF)
        .map(|(id, b)| (id.raw(), b.as_slice()))
        .collect();
    let mut blocks = std::collections::HashMap::new();
    let start_point = match &args.start {
        Some(p) => start::parse_start(
            &std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
        )?,
        None => start::start_point(),
    };
    let start_at = start::nearest_dry(start_point, |cell, local| {
        let id = cell.0 | 0xFFFF;
        let block = blocks.entry(id).or_insert_with(|| {
            let lb = CellLandblock::decode_payload(DataId(id), block_records.get(&id)?).ok()?;
            start::collision(&lb, STEPS, ac2_road, &chosen)
        });
        start::dry_ground(block.as_ref()?, cell, local)
    })
    .ok_or("no dry land near the start point")?;
    let (start_name, start_town_m) = start::nearest_town(&labels, start::world_point(&start_at))
        .ok_or("AC2's map names no town")?;
    let ac1_chargen = portal
        .read(DataId(CHARGEN_ID))
        .map_err(|e| format!("AC1 creation table: {e}"))?;
    let ac1_cg = dereth_assets::tables::CharGen::decode_payload(DataId(CHARGEN_ID), &ac1_chargen)
        .map_err(|e| format!("AC1 creation table: {e:?}"))?;
    if ac1_cg.encode() != ac1_chargen {
        return Err("AC1's creation table does not encode back to its own bytes".into());
    }
    let chargen = start::creation_table(&ac1_cg, &start_name, start_at).encode();
    let start_line = format!(
        "starting area: {start_name} (the nearest of AC2's towns, {start_town_m:.0} m away) at {:#010X} {:.3} {:.3} {:.3}, the dry land nearest world meters ({}, {}), {} m over the ground; AC1's creation table's only area, every heritage's start",
        start_at.cell.0,
        start_at.frame.origin.x,
        start_at.frame.origin.y,
        start_at.frame.origin.z,
        start_point.0,
        start_point.1,
        start::ABOVE_GROUND,
    );
    eprintln!("{start_line}");

    // AC2's towns and landmarks, which Dereth's map names in place of AC1's notes: a record of the
    // portal overlay.
    let (places_record, named) = if args.names {
        eprintln!("naming AC2's places");
        let (doc, towns, landmarks) = names::document(
            &labels,
            dereth_dat::overlay::plain_world(world_key),
            |x, y| w.height_at(x, y, true),
        );
        let line = format!(
            "places: {towns} towns and {landmarks} landmarks of AC2's {} map labels",
            labels.len()
        );
        (Some(dereth_pack::land::places_record(&doc)), line)
    } else {
        (None, "places: none (--names off)".to_owned())
    };

    // The overlay's iteration, from everything it holds (the map picture is drawn from the land,
    // which is in it, and the land record names this content), so a changed overlay is a new
    // iteration to a client holding an older one.
    let content = crate::ac2_world::iteration::digest(
        records
            .iter()
            .map(|(id, b)| (id.raw(), b.as_slice()))
            .chain(std::iter::once((REGION_ID, patched.as_slice())))
            .chain(std::iter::once((CHARGEN_ID, chargen.as_slice())))
            .chain(std::iter::once((
                TOMBSTONES_ID,
                dereth_dat::overlay::encode_tombstones(
                    &removed_rooms
                        .keys()
                        .map(|&block| dereth_dat::overlay::Tombstone {
                            id: block,
                            mask: BLOCK_FAMILY,
                            iteration: 0,
                        })
                        .collect::<Vec<_>>(),
                )
                .as_slice(),
            )))
            .chain(art_records.0.iter().map(|(id, b)| (id.raw(), b.as_slice())))
            .chain(
                places_record
                    .iter()
                    .map(|b| (dereth_pack::land::PLACES_RECORD, b.as_slice())),
            ),
    );
    let ledger_path = &args.ledger;
    // A first build has no ledger yet: its content is the first generation. A world of format 2
    // keeps none: its land is numbered by recipe and revision, in one iteration past the files'.
    let ledger_text = match std::fs::read_to_string(ledger_path) {
        _ if numbered.is_some() => String::new(),
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", ledger_path.display())),
    };
    let mut ledger = crate::ac2_world::iteration::Ledger::parse(&ledger_text)?;
    let (generation, new_content) = match &numbered {
        Some(n) => (n.land, false),
        None => ledger.generation(&content),
    };
    let hex = crate::ac2_world::iteration::hex(&content);
    if numbered.is_some() {
        // Checked by format and recipe above.
    } else if let Err(e) = check_pin(args, &hex, generation, new_content) {
        if let Some(line) = refusal(args, &hex, generation, new_content) {
            println!("{line}");
        }
        return Err(e);
    }
    if new_content {
        std::fs::write(ledger_path, ledger.text())
            .map_err(|e| format!("{}: {e}", ledger_path.display()))?;
        eprintln!(
            "new content: generation {generation} added to {} (keep it for the next build)",
            ledger_path.display()
        );
    }
    // A land of a world of format 2 is one iteration past the files', as every land over them is:
    // its number and its content are its world's name, so a client holding a land of other content
    // holds another world, and whatever a server serves over it takes the iterations after.
    let count = if numbered.is_some() { 1 } else { generation };
    let land_key: String = numbered
        .as_ref()
        .map_or_else(|| WORLD_KEY.to_owned(), |n| n.world(&content));
    let world_key = land_key.as_str();
    let cell_iterations = crate::ac2_world::iteration::iterations(cell_rev, count);
    let portal_iterations = crate::ac2_world::iteration::iterations(portal_rev, count);
    let cell_iteration = *cell_iterations.last().unwrap_or(&cell_rev);
    let portal_iteration = *portal_iterations.last().unwrap_or(&portal_rev);
    eprintln!(
        "generation {generation}: iterations to cell {cell_iteration}, portal {portal_iteration}"
    );
    step("writing");
    let mut cw = OverlayWriter::open_or_create(
        &args.out.join(container_name(ModernDat::Cell)),
        &cell,
        "client_cell_1.dat",
        world_key,
        0,
    )
    .map_err(|e| format!("cell overlay: {e:?}"))?;
    // AC1's cells go by their blocks, before the blocks' own records are written: a block's
    // deletion covers all of AC1's records of it, and the overlay's own are read over it.
    for &block in removed_rooms.keys() {
        cw.tombstone(DataId(block), BLOCK_FAMILY, cell_iteration)
            .map_err(|e| format!("{block:08X}: {e:?}"))?;
    }
    for ((id, bytes), version) in records.iter().zip(&versions) {
        cw.put(*id, bytes, *version, cell_iteration, 0)
            .map_err(|e| format!("{id:?}: {e:?}"))?;
    }
    for i in &cell_iterations {
        cw.add_iteration(*i, 0).map_err(|e| format!("{e:?}"))?;
    }
    cw.flush(0).map_err(|e| format!("{e:?}"))?;
    drop(cw);
    let mut pw = OverlayWriter::open_or_create(
        &args.out.join(container_name(ModernDat::Portal)),
        &portal,
        "client_portal.dat",
        world_key,
        0,
    )
    .map_err(|e| format!("portal overlay: {e:?}"))?;
    let rversion = portal
        .base_entry(DataId(REGION_ID))
        .map_or(1, |e| u16::try_from(e.bits >> 16).unwrap_or(1).max(1));
    pw.put(DataId(REGION_ID), &patched, rversion, portal_iteration, 0)
        .map_err(|e| format!("region: {e:?}"))?;
    let cversion = portal
        .base_entry(DataId(CHARGEN_ID))
        .map_or(1, |e| u16::try_from(e.bits >> 16).unwrap_or(1).max(1));
    pw.put(DataId(CHARGEN_ID), &chargen, cversion, portal_iteration, 0)
        .map_err(|e| format!("creation table: {e:?}"))?;
    for (id, bytes) in &art_records.0 {
        let version = portal
            .base_entry(*id)
            .map_or(1, |e| u16::try_from(e.bits >> 16).unwrap_or(1).max(1));
        pw.put(*id, bytes, version, portal_iteration, 0)
            .map_err(|e| format!("{id:?}: {e:?}"))?;
    }
    // The land's own records: its places, and for a land of a world of format 2, what land it is.
    // A folder an older converter wrote keeps neither file beside them.
    let built = match (&numbered, &args.land) {
        (Some(n), Some(l)) => Some(dereth_pack::land::BuiltLand {
            format: LAND_FORMAT,
            revision: LAND_REVISION,
            recipe: crate::ac2_world::iteration::hex(&l.recipe),
            recipe_generation: n.recipe_generation,
            land: n.land,
            world: land_key.clone(),
            content: hex.clone(),
        }),
        _ => None,
    };
    for (id, record) in [
        (dereth_pack::land::PLACES_RECORD, places_record.clone()),
        (
            dereth_pack::land::LAND_RECORD,
            built.as_ref().map(dereth_pack::land::BuiltLand::record),
        ),
    ] {
        if let Some(bytes) = record {
            pw.put(DataId(id), &bytes, 1, portal_iteration, 0)
                .map_err(|e| format!("{id:#010X}: {e:?}"))?;
        } else {
            pw.forget(DataId(id))
                .map_err(|e| format!("{id:#010X}: {e:?}"))?;
        }
    }
    for name in [dereth_pack::land::BUILT, dereth_pack::land::PLACES_FILE] {
        let p = args.out.join(name);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    for i in &portal_iterations {
        pw.add_iteration(*i, 0).map_err(|e| format!("{e:?}"))?;
    }
    pw.flush(0).map_err(|e| format!("{e:?}"))?;
    drop(pw);

    // The map window's picture, drawn from the land as the overlay now holds it.
    eprintln!("drawing the map");
    step("map");
    let (map_record, map_rgb, map_size) = map_picture(&args.ac1, &args.out, &portal, world_key)?;
    let mut pw = OverlayWriter::open_or_create(
        &args.out.join(container_name(ModernDat::Portal)),
        &portal,
        "client_portal.dat",
        world_key,
        0,
    )
    .map_err(|e| format!("portal overlay: {e:?}"))?;
    let mversion = portal
        .base_entry(DataId(MAP_ID))
        .map_or(1, |e| u16::try_from(e.bits >> 16).unwrap_or(1).max(1));
    pw.put(DataId(MAP_ID), &map_record, mversion, portal_iteration, 0)
        .map_err(|e| format!("map picture: {e:?}"))?;
    pw.flush(0).map_err(|e| format!("{e:?}"))?;
    drop(pw);
    if args.reports {
        write_png(
            &beside_of(&args.out).join("map-picture.png"),
            &map_rgb,
            map_size,
        )?;
    }
    // The world's own rules, which Empyrean reads from the overlay folder: AC2's dungeons lie
    // under its land, so a position is in a dungeon by its cell (Empyrean's V563).
    let rules = args.out.join(WORLD_RULES);
    std::fs::write(&rules, WORLD_RULES_TEXT).map_err(|e| format!("{}: {e}", rules.display()))?;
    // The view behind character select, which Dereth reads from the overlay folder.
    let vista_file = args.out.join(VISTA);
    if let Some(text) = &vista {
        std::fs::write(&vista_file, text).map_err(|e| format!("{}: {e}", vista_file.display()))?;
    } else if vista_file.exists() {
        std::fs::remove_file(&vista_file).map_err(|e| format!("{}: {e}", vista_file.display()))?;
    }
    // The things the world places itself, which Empyrean reads from the overlay folder (V565).
    let placed = args.out.join(PLACEMENTS);
    if let Some(p) = &args.placements {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let n = check_placements(&text, &written_cells)?;
        std::fs::write(&placed, &text).map_err(|e| format!("{}: {e}", placed.display()))?;
        eprintln!("{PLACEMENTS}: {n} placements");
    } else if placed.exists() {
        std::fs::remove_file(&placed).map_err(|e| format!("{}: {e}", placed.display()))?;
    }
    // AC2's dungeons by the names of the portals that lead in, from the player's own strings.
    let dungeon_names_path = args.out.join(dungeon_names::FILE);
    let dungeons_named = if args.names {
        let names = dungeon_names::resolve(&args.ac2, &dungeon_names::tokens()?)?;
        let (doc, named) = dungeon_names::document(&placed_dungeons, &names);
        std::fs::write(&dungeon_names_path, doc)
            .map_err(|e| format!("{}: {e}", dungeon_names_path.display()))?;
        format!(
            "{}: {named} of the {} dungeons named",
            dungeon_names::FILE,
            placed_dungeons.len()
        )
    } else {
        if dungeon_names_path.exists() {
            std::fs::remove_file(&dungeon_names_path)
                .map_err(|e| format!("{}: {e}", dungeon_names_path.display()))?;
        }
        format!("{}: none (--names off)", dungeon_names::FILE)
    };

    // The environment each AC2 cell mesh was made as, and the dungeons' pieces in every look.
    let environments_path = args.out.join(ENVIRONMENTS);
    std::fs::write(&environments_path, &environments_tsv)
        .map_err(|e| format!("{}: {e}", environments_path.display()))?;
    let looks_path = args.out.join(LOOKS);
    std::fs::write(&looks_path, &looks_tsv)
        .map_err(|e| format!("{}: {e}", looks_path.display()))?;
    // The ids each creature look's weenie names, for a world's author.
    if args.reports {
        let creature_table = args.out.join(creatures::TABLE);
        std::fs::write(&creature_table, creatures::table(&creatures_made))
            .map_err(|e| format!("{}: {e}", creature_table.display()))?;
        if let Some(made) = &objects_made {
            let objects_table = args.out.join(objects::TABLE);
            std::fs::write(&objects_table, made.table())
                .map_err(|e| format!("{}: {e}", objects_table.display()))?;
        }
    }
    // The land's grounds by name, for a world builder's terrain brush.
    let ground_names = args.out.join(art::GROUND_NAMES);
    std::fs::write(&ground_names, art::ground_names_table(&ground.names))
        .map_err(|e| format!("{}: {e}", ground_names.display()))?;

    // Read it all back through the overlay over AC1's own files.
    eprintln!("verifying");
    step("verifying");
    // The land's own records read back as every reader reads them.
    if dereth_pack::land::BuiltLand::read(&args.out)? != built {
        return Err("the land record reads back otherwise".into());
    }
    let places_back = dereth_pack::land::places(&args.out)?;
    if places_back.map(|d| dereth_pack::land::places_record(&d)) != places_record {
        return Err("the places record reads back otherwise".into());
    }
    let od = OverlayDir::new(&args.out).map_err(|e| format!("{e:?}"))?;
    let cl = od
        .layer_over(ModernDat::Cell, &cell, Some(world_key))
        .map_err(|e| format!("{e:?}"))?
        .ok_or("no cell overlay")?;
    for (id, bytes) in &records {
        let got = cl.read(*id).map_err(|e| format!("{id:?}: {e:?}"))?;
        if &got != bytes {
            return Err(format!("{id:?} reads back otherwise"));
        }
        if id.raw() & 0xFFFF == 0xFFFE {
            LandblockInfo::decode_payload(*id, &got).map_err(|e| format!("{id:?}: {e:?}"))?;
            continue;
        }
        // A room of a building copied in.
        if id.raw() & 0xFFFF < 0xFFFE {
            let c = dereth_assets::EnvCell::decode_payload(*id, &got)
                .map_err(|e| format!("{id:?}: {e:?}"))?;
            if c.encode() != *bytes {
                return Err(format!("{id:?} does not decode to itself"));
            }
            continue;
        }
        let d = CellLandblock::decode_payload(*id, &got).map_err(|e| format!("{id:?}: {e:?}"))?;
        if d.vertex_steps() != STEPS || d.encode() != *bytes {
            return Err(format!("{id:?} does not decode to itself"));
        }
    }
    // The rooms taken off are not there, and no doorway, way between cells or cell seen from
    // another on the converted land names one.
    for id in &deleted_rooms {
        if cl.read(*id).is_ok() {
            return Err(format!("{id:?}: a room taken off still reads"));
        }
    }
    let gone = |id: u32| deleted_rooms.binary_search(&DataId(id)).is_ok();
    let mut points_at_gone = Vec::new();
    for (id, bytes) in records.iter().filter(|(id, _)| id.raw() & 0xFFFF == 0xFFFE) {
        let block = id.raw() & 0xFFFF_0000;
        let info =
            LandblockInfo::decode_payload(*id, bytes).map_err(|e| format!("{id:?}: {e:?}"))?;
        for p in info.buildings.iter().flat_map(|b| &b.portals) {
            for k in std::iter::once(p.other_cell_id).chain(p.stab_list.iter().copied()) {
                if gone(block | u32::from(k)) {
                    points_at_gone.push(format!("{:08X} by a doorway", block | u32::from(k)));
                }
            }
        }
        for k in 0x0100..0x0100 + info.num_cells {
            let Ok(b) = cl.read(DataId(block | k)) else {
                continue;
            };
            let c = dereth_assets::EnvCell::decode_payload(DataId(block | k), &b)
                .map_err(|e| format!("{:08X}: {e:?}", block | k))?;
            let ways = c
                .portals
                .iter()
                .filter(|p| p.flags & 4 == 0)
                .map(|p| p.other_cell_id & 0xFFFF);
            for to in ways.chain(c.visible_cells.iter().map(|&v| u32::from(v))) {
                if gone(block | to) {
                    points_at_gone.push(format!("{:08X} from {:08X}", block | to, block | k));
                }
            }
        }
    }
    if !points_at_gone.is_empty() {
        return Err(format!(
            "{} references to rooms taken off: {:?}",
            points_at_gone.len(),
            &points_at_gone[..points_at_gone.len().min(20)]
        ));
    }
    if gone(start_at.cell.0) {
        return Err(format!(
            "the starting area {:#010X} is in a room taken off",
            start_at.cell.0
        ));
    }
    let pl = od
        .layer_over(ModernDat::Portal, &portal, Some(world_key))
        .map_err(|e| format!("{e:?}"))?
        .ok_or("no portal overlay")?;
    let r = Region::decode_payload(
        DataId(REGION_ID),
        &pl.read(DataId(REGION_ID)).map_err(|e| format!("{e:?}"))?,
    )
    .map_err(|e| format!("converted region: {e:?}"))?;
    let rl = &r.land_defs;
    if rl.vertex_per_cell != 3
        || rl.road_width != ac2_road
        || rl.land_height_table != chosen.to_vec()
    {
        return Err(format!(
            "the converted region's land definitions read back otherwise: {rl:?}"
        ));
    }
    // The terrain textures: each type set reads back as set, every other entry as AC1's, and the
    // variants' entries after them.
    let rtm = r
        .land_surf
        .tex_merge
        .as_ref()
        .ok_or("the converted region lost its terrain textures")?;
    if rtm.terrain_desc.len() != tm.terrain_desc.len() + ground.extra.len()
        || rtm.terrain_desc[tm.terrain_desc.len()..] != ground.extra[..]
    {
        return Err("the variants' terrain textures read back otherwise".into());
    }
    for (d, a) in rtm.terrain_desc.iter().zip(&tm.terrain_desc) {
        let mut want = *a;
        if let Some(&(tex, tile)) = ground.set.get(&a.terrain_type) {
            want.tex_gid = DataId(tex);
            want.tex_tiling = tile;
        }
        if *d != want {
            return Err(format!(
                "terrain texture {} reads back otherwise",
                a.terrain_type
            ));
        }
    }
    // The road maps: each code's texture as made, in AC1's order.
    let want_maps: Vec<(u32, u32)> = tm
        .road_maps
        .iter()
        .map(|m| {
            (
                m.code,
                road_maps.get(&m.code).copied().unwrap_or(m.tex_gid.raw()),
            )
        })
        .collect();
    if rtm
        .road_maps
        .iter()
        .map(|m| (m.code, m.tex_gid.raw()))
        .collect::<Vec<_>>()
        != want_maps
    {
        return Err("the road maps read back otherwise".into());
    }
    let mut same = r.clone();
    same.land_defs = ac1_region.land_defs.clone();
    same.land_surf = ac1_region.land_surf.clone();
    // The scene types read back as made, and every terrain type's list as set; names and colors
    // as AC1's.
    if r.scene_info.as_ref() != Some(&scene_info) {
        return Err("the region's scene types read back otherwise".into());
    }
    for ((t, a), list) in r
        .terrain_types
        .iter()
        .zip(&ac1_region.terrain_types)
        .zip(&scene_lists)
    {
        if t.scene_types != *list
            || t.terrain_name != a.terrain_name
            || t.terrain_color != a.terrain_color
        {
            return Err(format!(
                "terrain type {} reads back with other scene types",
                t.terrain_name
            ));
        }
    }
    same.scene_info = ac1_region.scene_info.clone();
    same.terrain_types = ac1_region.terrain_types.clone();
    // The sky reads back as made, its tick sizes AC1's.
    if let Some(s) = &sky {
        let rs = r
            .sky_info
            .as_ref()
            .ok_or("the converted region lost its sky")?;
        let a1 = ac1_region
            .sky_info
            .as_ref()
            .ok_or("AC1's region has no sky")?;
        if rs.day_groups != s.groups
            || rs.tick_size != a1.tick_size
            || rs.light_tick_size != a1.light_tick_size
        {
            return Err("the converted region's sky reads back otherwise".into());
        }
        same.sky_info = ac1_region.sky_info.clone();
    }
    if same != ac1_region {
        return Err("the converted region differs from AC1's outside its land definitions and terrain textures".into());
    }
    for (id, bytes) in &art_records.0 {
        if pl.read(*id).map_err(|e| format!("{id:?}: {e:?}"))? != *bytes {
            return Err(format!("{id:?} reads back otherwise"));
        }
        // Every new record decodes as what it is.
        let decoded = match id.raw() >> 24 {
            0x01 => dereth_assets::GfxObj::decode_payload(*id, bytes).map(|_| ()),
            0x02 => dereth_assets::Setup::decode_payload(*id, bytes).map(|_| ()),
            0x05 => dereth_assets::SurfaceTexture::decode_payload(*id, bytes).map(|_| ()),
            0x06 => RenderSurface::decode_payload(*id, bytes).map(|_| ()),
            0x08 => dereth_assets::Surface::decode_payload(*id, bytes).map(|_| ()),
            0x11 => {
                dereth_assets::motion::GfxObjDegradeInfo::decode_payload(*id, bytes).map(|_| ())
            }
            _ if *id == dereth_assets::ac2_content::sky_tints::SKY_TINTS => {
                dereth_assets::ac2_content::sky_tints::SkyTints::decode(bytes).map(|_| ())
            }
            _ if *id == dereth_assets::ac2_content::surface_detail::SURFACE_DETAIL => {
                dereth_assets::ac2_content::surface_detail::SurfaceDetail::decode(bytes).map(|_| ())
            }
            _ if *id == dereth_assets::ac2_content::room_light::ROOM_LIGHT
                || dereth_assets::ac2_content::room_light::light_block(*id).is_some() =>
            {
                dereth_assets::ac2_content::room_light::RoomLight::decode(bytes).map(|_| ())
            }
            _ if *id == dereth_assets::ac2_content::dungeon_light::DUNGEON_LIGHT => {
                dereth_assets::ac2_content::dungeon_light::DungeonLight::decode(bytes).map(|_| ())
            }
            _ if *id == dereth_assets::ac2_content::particle_curves::PARTICLE_CURVES => {
                dereth_assets::ac2_content::particle_curves::ParticleCurves::decode(bytes)
                    .map(|_| ())
            }
            _ => Ok(()),
        };
        decoded.map_err(|e| format!("{id:?} does not decode: {e:?}"))?;
    }
    for tex in ground
        .set
        .values()
        .map(|&(t, _)| t)
        .chain(ground.extra.iter().map(|d| d.tex_gid.raw()))
    {
        let st = dereth_assets::SurfaceTexture::decode_payload(
            DataId(tex),
            &pl.read(DataId(tex)).map_err(|e| format!("{e:?}"))?,
        )
        .map_err(|e| format!("{tex:08X}: {e:?}"))?;
        let rid = st.source_levels[0];
        let rb = pl.read(rid).map_err(|e| format!("{e:?}"))?;
        let rs = RenderSurface::decode_payload(rid, &rb).map_err(|e| format!("{rid:?}: {e:?}"))?;
        if rs.payload(&rb).is_none_or(<[u8]>::is_empty) {
            return Err(format!("{rid:?} holds no pixels"));
        }
    }
    // The creation table: AC1's, with the one area.
    let cg = pl
        .read(DataId(CHARGEN_ID))
        .map_err(|e| format!("creation table: {e:?}"))?;
    let read_cg = dereth_assets::tables::CharGen::decode_payload(DataId(CHARGEN_ID), &cg)
        .map_err(|e| format!("converted creation table: {e:?}"))?;
    if cg != chargen
        || read_cg != start::creation_table(&ac1_cg, &start_name, start_at)
        || read_cg.starter_areas.len() != 1
    {
        return Err("the creation table reads back otherwise".into());
    }
    let m = pl.read(DataId(MAP_ID)).map_err(|e| format!("{e:?}"))?;
    let ms = RenderSurface::decode_payload(DataId(MAP_ID), &m)
        .map_err(|e| format!("map picture: {e:?}"))?;
    if m != map_record || ms.payload(&m).map(<[u8]>::len) != Some(map_size.0 * map_size.1 * 3) {
        return Err("the map picture reads back otherwise".into());
    }

    // Container digests, for the README and the determinism check.
    let digests: Vec<String> = od
        .containers()
        .iter()
        .map(|p| {
            sha256(p).map(|d| {
                format!(
                    "{d}  {}",
                    p.file_name().unwrap_or_default().to_string_lossy()
                )
            })
        })
        .collect::<Result<_, _>>()?;

    let beside = beside_of(&args.out);
    let mut stats = String::new();
    let _ = writeln!(
        stats,
        "AC2's landmass in AC1 (true size, {STEPS} vertex steps a 24 m cell)"
    );
    let _ = writeln!(
        stats,
        "AC1 blocks written: 65025 (all dense, 1960 bytes each)"
    );
    let _ = writeln!(
        stats,
        "AC2 placeholder land left out as sea (the AC2 Horizon map's rule):"
    );
    for p in &dropped {
        let _ = writeln!(
            stats,
            "  {:?}: AC2 blocks {:02X}{:02X}-{:02X}{:02X} (x {:02X}-{:02X}, y {:02X}-{:02X}), {} blocks",
            p.why,
            p.south_west.0,
            p.south_west.1,
            p.north_east.0,
            p.north_east.1,
            p.south_west.0,
            p.north_east.0,
            p.south_west.1,
            p.north_east.1,
            p.blocks
        );
    }
    let _ = writeln!(
        stats,
        "  AC1 land blocks: {} with it, {} without; all {} lost lie over the stretches left out, none gained",
        land_before.iter().filter(|&&b| b).count(),
        land_after.iter().filter(|&&b| b).count(),
        lost.len()
    );
    let _ = writeln!(stats, "land blocks (any land vertex): {land_blocks}");
    let _ = writeln!(stats, "  partly water: {part_water}");
    let _ = writeln!(stats, "entirely water blocks: {all_water}");
    let _ = writeln!(stats, "vertices (world, unique): {} land, {water_vertices} water ({water_vertices_in_ac2} inside AC2's world)", land_vertices);
    let _ = writeln!(stats, "basin: land vertices AC2 has below its sea, floored at 0 m: {floored} in {basin_blocks} AC1 blocks");
    let _ = writeln!(stats, "edge rule (lower water plane wins): {edge_vertices} vertices changed, in {edge_blocks} AC1 blocks");
    let _ = writeln!(
        stats,
        "height table: {} ({} m to {} m)",
        args.table, chosen[1], chosen[255]
    );
    let _ = writeln!(stats, "  fits by greatest error allowed:{ladder}");
    let _ = writeln!(stats, "  fitted with the greatest rounding error at most {MAX_ROUNDING} m: mean {:.3} m, max {:.3} m over the converted land heights", fit.mean, fit.max);
    let _ = writeln!(
        stats,
        "rounding error on land vertices, fitted table: {rounding_fitted}"
    );
    // The land as written: each vertex's table entry moved by its fine height byte. A vertex a
    // pass moved (lowered under a floor, raised at a ledge, pinned under a static) is off its
    // exact height by what the pass moved it.
    #[allow(clippy::cast_possible_truncation)]
    let written: Vec<f32> = w
        .vertex
        .iter()
        .enumerate()
        .filter(|(_, v)| !v.water)
        .map(|(k, v)| (w.meters(k) - f64::from(v.exact)).abs() as f32)
        .collect();
    let _ = writeln!(
        stats,
        "land vertices as written, with their fine heights, against their exact heights: {}",
        summary(written)
    );
    let _ = writeln!(
        stats,
        "rounding error on land vertices, AC2's own table lowered: {rounding_lowered}"
    );
    let _ = writeln!(
        stats,
        "loss at AC2's land vertices, resampling only: {loss_exact}"
    );
    let _ = writeln!(
        stats,
        "loss at AC2's land vertices, resampled and rounded: {loss_rounded}"
    );
    let _ = writeln!(
        stats,
        "  of the {} over 5 m, {big_steep} rise more than 10 m to a neighbor 10 m away (cliffs, spikes)",
        big.len()
    );
    let _ = writeln!(
        stats,
        "AC1 dungeon blocks (all heights 0, cells, no buildings): {dungeon_count}"
    );
    let _ = writeln!(
        stats,
        "AC1's content left off the converted blocks, in {removed_blocks} blocks (ac1-removed.tsv): {} buildings, {} rooms, {} dungeon cells, {} statics, {} house restriction entries",
        removed.buildings, removed.rooms, removed.cells, removed.objects, removed.restrictions
    );
    let _ = writeln!(
        stats,
        "  cells deleted from the cell file through the overlay: {}; written anew as AC2's: {}",
        deleted_rooms.len(),
        (removed.rooms + removed.cells) - deleted_rooms.len()
    );
    let _ = writeln!(
        stats,
        "  with converted land: {dungeon_land}; no longer all heights 0: {dungeon_nonzero}"
    );
    let _ = writeln!(
        stats,
        "map window picture {MAP_ID:#010X}: AC1's frame, the converted land drawn into its marker box (map-picture.png)"
    );
    let _ = writeln!(stats, "{named}");
    let _ = writeln!(stats, "{dungeons_named}");
    let _ = writeln!(stats, "{start_line}");
    let _ = writeln!(
        stats,
        "terrain textures from AC2's ground: {} (AC1's land slots and the road), {} more for the slots' other kinds, their steep ground and AC2's roads 2 and 3 (ground.tsv)",
        ground.set.len(),
        ground.extra.len()
    );
    let _ = writeln!(
        stats,
        "road alpha maps from AC2's road masks: {} (road-maps.tsv)",
        road_maps.len()
    );
    let _ = writeln!(stats, "{cover_line} (cover-kinds.tsv, cover-setups.tsv)");
    let _ = writeln!(stats, "{cut_out_line}");
    let _ = writeln!(
        stats,
        "overlay records added or written over for them: {}",
        art_records.0.len()
    );
    let mut by_kind: std::collections::BTreeMap<u32, (usize, usize)> =
        std::collections::BTreeMap::new();
    for (id, b) in &art_records.0 {
        let e = by_kind.entry(id.raw() >> 24).or_default();
        e.0 += 1;
        e.1 += b.len();
    }
    for (k, (n, bytes)) in &by_kind {
        let _ = writeln!(
            stats,
            "  {k:02X}: {n} records, {:.1} MB",
            *bytes as f64 / 1e6
        );
    }
    let _ = writeln!(
        stats,
        "AC2's statics: {} placed, {} models; left out: {:?} (statics.tsv)",
        statics.placed, statics.models, statics.left_out
    );
    let _ = writeln!(stats, "  their models' materials, by how they are drawn (models, placements; statics-surfaces.tsv):");
    for (way, (models, placements)) in &statics.surfaces {
        let _ = writeln!(stats, "    {way}: {models} models, {placements} placements");
    }
    let _ = writeln!(
        stats,
        "  their models, by how they were made (models, placements; statics-made.tsv):"
    );
    for (way, (models, placements)) in &statics.made {
        let _ = writeln!(stats, "    {way}: {models} models, {placements} placements");
    }
    let _ = writeln!(
        stats,
        "  of them, {} draw nothing but an effect, made AC1 objects that play its particles, and {} draw and play effects too (statics-effects.tsv)",
        statics.effects, statics.mesh_effects
    );
    let _ = writeln!(
        stats,
        "  of them, {} models ({} placements) have no polygons to collide with and collide by AC2's cylinders or spheres",
        statics.rounded.0, statics.rounded.1
    );
    let _ = writeln!(
        stats,
        "  of them, {} models ({} placements) are walked through in AC2, their entities' ethereal properties say, and collide with nothing",
        statics.passed.0, statics.passed.1
    );
    let _ = writeln!(stats, "{rooms_line}");
    let _ = writeln!(stats, "{dungeons_line}");
    let _ = writeln!(stats, "{objects_line}");
    let _ = writeln!(stats, "{looks_line}");
    let _ = writeln!(stats, "{pinned_line}");
    let _ = writeln!(stats, "{buried_line}");
    let _ = writeln!(stats, "{grounded_line}");
    let _ = writeln!(stats, "{joined_line}");
    let _ = writeln!(stats, "{}", climb.line);
    let _ = writeln!(stats, "{sills_line}");
    let _ = writeln!(stats, "{stand_ins_line}");
    let _ = writeln!(
        stats,
        "{}",
        sky.as_ref()
            .map_or("sky: AC1's (--sky ac1)", |s| s.line.as_str())
    );
    match &numbered {
        Some(n) => {
            let _ = writeln!(
                stats,
                "overlay content {} is land {} (land format {LAND_FORMAT}, revision {LAND_REVISION}, recipe generation {}), world \"{}\": iteration {cell_rev} over the cell file, {portal_rev} over the portal file",
                crate::ac2_world::iteration::hex(&content),
                n.land,
                n.recipe_generation,
                land_key
            );
        }
        None => {
            let _ = writeln!(
                stats,
                "overlay content {} is generation {generation} (generations.tsv): iterations {cell_rev}..={cell_iteration} over the cell file, {portal_rev}..={portal_iteration} over the portal file",
                crate::ac2_world::iteration::hex(&content)
            );
        }
    }
    let _ = writeln!(stats, "overlay containers:");
    for d in &digests {
        let _ = writeln!(stats, "  {d}");
    }
    // Inside AC2's world: the water's kinds and the land's slots.
    let mut by_slot = [0usize; 32];
    let mut roads = 0usize;
    for v in w.vertex.iter().filter(|v| !v.no_ground) {
        by_slot[usize::from((v.word >> 2) & 0x1F)] += 1;
        roads += usize::from(!v.water && v.word & 3 != 0);
    }
    let _ = writeln!(
        stats,
        "water vertices inside AC2's world by slot: running {}, fresh {}, shallow sea {}, shallow still sea {}, deep sea {}",
        by_slot[16], by_slot[17], by_slot[18], by_slot[19], by_slot[20]
    );
    // Each kind of water, wading and deep; and the ground under it kept land at the water's height.
    let mut by_class = std::collections::BTreeMap::<(kinds::WaterKind, bool), usize>::new();
    let mut shore = std::collections::BTreeMap::<kinds::WaterKind, usize>::new();
    for v in w.vertex.iter().filter(|v| !v.no_ground) {
        if let Some(k) = v.water_kind {
            *by_class
                .entry((k, kinds::is_wading((v.word >> 2) & 0x1F)))
                .or_default() += 1;
        }
    }
    let step = w.grid.spacing();
    for (k, _) in w.vertex.iter().enumerate().filter(|(_, v)| v.shore) {
        // The kind of the water it was under.
        let (x, y) = (
            (k / w.grid.side()) as f64 * step,
            (k % w.grid.side()) as f64 * step,
        );
        let near = g.nearest_vertex(x, y).map_or(0, |n| g.kind[n]);
        let plane = g.plane(x, y).0.unwrap_or(f64::from(table::SEA));
        let sea = (plane - f64::from(table::SEA)).abs() < 0.005;
        *shore
            .entry(kinds::water_kind(u32::from(near), sea))
            .or_default() += 1;
    }
    let class = |k, wading| by_class.get(&(k, wading)).copied().unwrap_or(0);
    let _ = writeln!(
        stats,
        "water vertices inside AC2's world by kind and depth (wading under {} m, deep from it): river {} wading, {} deep; lake {} wading, {} deep; sea {} wading, {} deep",
        kinds::WADING_DEPTH,
        class(kinds::WaterKind::River, true),
        class(kinds::WaterKind::River, false),
        class(kinds::WaterKind::Lake, true),
        class(kinds::WaterKind::Lake, false),
        class(kinds::WaterKind::Sea, true),
        class(kinds::WaterKind::Sea, false),
    );
    let at = |k| shore.get(&k).copied().unwrap_or(0);
    let _ = writeln!(
        stats,
        "shore: vertices under AC2's water kept land at its height, AC2's bank standing over {} m above it halfway to land: {} (river {}, lake {}, sea {})",
        crate::ac2_world::dense::SHORE_RISE,
        shore.values().sum::<usize>(),
        at(kinds::WaterKind::River),
        at(kinds::WaterKind::Lake),
        at(kinds::WaterKind::Sea),
    );
    let _ = writeln!(stats, "road vertices: {roads}");
    let slots: Vec<String> = (0..32)
        .filter(|&k| !(16..=20).contains(&k) && by_slot[k] > 0)
        .map(|k| format!("{k}:{}", by_slot[k]))
        .collect();
    let _ = writeln!(stats, "land vertices by AC1 slot: {}", slots.join(" "));
    let mut kinds_tsv = String::from("ac2_kind\tac1_slot\tvariant\n");
    for (k, (slot, v)) in kinds::kinds().slots.iter().enumerate() {
        let _ = writeln!(kinds_tsv, "{k}\t{slot}\t{v}");
    }
    let mut readme = String::new();
    let _ = writeln!(
        readme,
        "AC2's landmass in AC1's formats: the world overlay `{world_key}` in overlay/."
    );
    let _ = writeln!(
        readme,
        "Made from your own installs' files: it holds their content, so it is for your own server."
    );
    let _ = writeln!(readme);
    let _ = writeln!(readme, "Made by:");
    let _ = writeln!(readme, "  {}", args.command);
    let _ = writeln!(readme, "The same inputs give the same output bytes.");
    if args.any_install {
        let _ = writeln!(
            readme,
            "Built with --any-install: an input that is not the expected file may give a world that matches no one else's."
        );
    }
    let _ = writeln!(readme);
    let _ = writeln!(readme, "Inputs (SHA-256):");
    for f in &fingerprints {
        let _ = writeln!(readme, "  {f}");
    }
    let _ = writeln!(readme);
    let _ = writeln!(readme, "Outputs (SHA-256):");
    for d in &digests {
        let _ = writeln!(readme, "  {d}");
    }
    let _ = writeln!(readme);
    let _ = writeln!(
        readme,
        "AC2's placeholder land (the copied islands in the far north, the flat specks) is left out as sea: see stats.txt."
    );
    let _ = writeln!(readme, "overlay/world.toml: the world's own rules for Empyrean (dungeons_by_cells: AC2's dungeons lie under its land, so a position is in a dungeon by its cell; own_placements: none of ACE's world database is placed in it).");
    if let Some(p) = &args.placements {
        let _ = writeln!(readme, "overlay/placements.tsv: the things the world places itself, from {} (Empyrean's own placements; a portal leads where the portaldestination it links to stands).", p.display());
    }
    let _ = writeln!(readme, "The portal overlay's character-creation table (0x0E000002) offers one starting area: see stats.txt.");
    if let Some(p) = &args.vista {
        let _ = writeln!(
            readme,
            "overlay/vista.toml: the views Dereth picks from behind character select, from {}.",
            p.display()
        );
    }
    let _ = writeln!(readme, "The portal overlay's places record (0x18000002): AC2's towns and landmarks where AC2's map names them, which Dereth's map shows in place of AC1's notes (on by default; --names off leaves it out). For a world's land, its land record (0x18000001) says what land it is.");
    let _ = writeln!(readme, "overlay/dungeon-names.tsv: each AC2 dungeon, the AC1 block it lies under and its name, the name of the portals that lead in from the AC2 install's own strings (on by default; --names off leaves it out).");
    let _ = writeln!(readme, "overlay/environments.tsv: each AC2 cell mesh, whether a building's rooms or the dungeons are drawn with it, the environment made of it and the surfaces its cells name.");
    let _ = writeln!(readme, "overlay/looks.tsv: the dungeons' meshes' surfaces in every look AC2's dungeons dress their kits in, by its appearance key.");
    let _ = writeln!(readme, "overlay/objects.tsv (with --objects): each AC2 object the world's list names, the drawable entity it is drawn as, and the setup a world's weenie names to wear it.");
    let _ = writeln!(readme, "overlay/creatures.tsv: AC2's creatures, every look of each family, and the setup, motion table, combat table, texture swaps and creature type a world's weenie names for each.");
    let _ = writeln!(readme, "overlay/ground-names.tsv: each of the land's grounds, its terrain type and variant, and its AC2 name in words, for a world builder's terrain brush.");
    let _ = writeln!(readme, "The converted blocks hold none of AC1's buildings, its cells (its dungeons' among them), its statics or its house restrictions (ac1-removed.tsv).");
    let _ = writeln!(readme, "Beside it: stats.txt, dungeons.tsv (AC1's dungeon blocks, their cells taken off), dungeons-ac2.tsv (each AC2 dungeon and the AC1 block it lies under), dungeon-cells.tsv (each AC2 dungeon cell's AC1 cell), dungeons-left.tsv (AC2's cells left out, and why), cell-objects.tsv (each AC2 object its rooms' and dungeons' cells place, at each scale: what it became, or why it was left out), buildings-ac2.tsv (each AC2 building with rooms: where it stands, its rooms, those beyond its block, its first doorway), doorways-ac2.tsv (each doorway out to the land: where it stands, its floor, and how far its ground stood over the floor before and after it was lowered), ac1-removed.tsv, worst-loss.tsv, kinds.tsv, map-picture.png (the map window's picture 0x0600127D, also in the portal overlay), ground.tsv (each terrain slot's AC2 ground picture), road-maps.tsv (each road alpha map's AC2 mask), cover-kinds.tsv (each of AC2's cover kinds: what AC2 grows on it, and its samples), cover-setups.tsv (each AC1 setup the cover's scenes place: its AC2 object, lift and least slope); with the scenery layer, layer-kinds.tsv (each of the layer's kinds: its name, its AC2 scenery kind and its points) and layer-setups.tsv (each AC1 setup the layer draws an AC2 object with: its shape, how many AC2 grows, whether it collides).");
    for (name, body) in [
        ("README.txt", &readme),
        ("stats.txt", &stats),
        ("dungeons.tsv", &dungeons),
        ("ac1-removed.tsv", &removed_tsv),
        ("worst-loss.tsv", &worst_tsv),
        ("kinds.tsv", &kinds_tsv),
        ("ground.tsv", &ground.tsv),
        ("road-maps.tsv", &road_maps_tsv),
        ("cover-kinds.tsv", &cover_kinds_tsv),
        ("cover-setups.tsv", &cover_setups_tsv),
        ("cover-samples.tsv", &cover_samples_tsv),
        ("statics.tsv", &statics.tsv),
        ("statics-blocks.tsv", &statics_blocks),
        ("statics-showing.tsv", &statics.showing_tsv),
        ("statics-joined.tsv", &statics.joined_tsv),
        ("statics-surfaces.tsv", &statics.surfaces_tsv),
        ("statics-made.tsv", &statics.made_tsv),
        ("statics-left.tsv", &statics.left_tsv),
        ("statics-effects.tsv", &statics.effects_tsv),
        ("cell-objects.tsv", &cell_objects_tsv),
        ("ledges.tsv", &climb.tsv),
        ("ramps.tsv", &climb.ramps_tsv),
        ("dungeons-ac2.tsv", &dungeons_tsv),
        ("dungeons-left.tsv", &dungeons_left_tsv),
        ("buildings-ac2.tsv", &buildings_tsv),
        ("doorways-ac2.tsv", &doorways_tsv),
        ("dungeon-cells.tsv", &dungeon_cells_tsv),
        (
            "sky.tsv",
            &sky.as_ref().map(|s| s.tsv.clone()).unwrap_or_default(),
        ),
    ] {
        // The launcher reads the content it built from `stats.txt` alone.
        if !args.reports && name != "stats.txt" {
            continue;
        }
        let p = beside.join(name);
        std::fs::write(&p, body).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if let (Some((kinds, setups)), true) = (&layer_tsvs, args.reports) {
        for (name, body) in [("layer-kinds.tsv", kinds), ("layer-setups.tsv", setups)] {
            let p = beside.join(name);
            std::fs::write(&p, body).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    // A new recipe of a world of format 2 goes into the world's ledger now that its land is
    // built.
    if let (Some(n), Some(l)) = (&numbered, &args.land) {
        if n.new_recipe {
            record_recipe(l)?;
            eprintln!(
                "new recipe: generation {} added to {} (commit it with the world)",
                n.recipe_generation,
                l.recipes.display()
            );
        }
    }
    eprint!("{stats}");
    stage_time("");
    eprintln!("done in {:.0} s", t0.elapsed().as_secs_f64());
    println!("built {} {generation}", args.out.display());
    Ok(generation)
}

/// What the build is doing now, a line on the standard output (`step <what>`), as the art tool
/// says it for whoever drives it: `inputs`, `ac2`, `land`, `statics`, `dungeons`, `ledges`, `cover`,
/// `blocks`, `pictures`, `start`, `writing`, `map`, `verifying`.
fn step(what: &str) {
    stage_time(what);
    println!("step {what}");
}

/// The time the stage before took, said on the standard error as each stage starts (`time <stage>
/// <seconds>`): a profile of the build, which no report or file holds.
fn stage_time(next: &str) {
    use std::sync::Mutex;
    static LAST: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
    let now = std::time::Instant::now();
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((stage, at)) = last.take() {
        eprintln!("time {stage} {:.2}", now.duration_since(at).as_secs_f64());
    }
    *last = (!next.is_empty()).then(|| (next.to_owned(), now));
}

/// Refuses a new record's id that AC1's portal file or the client's own records already hold.
fn check_free(portal: &DatFile, ids: impl Iterator<Item = DataId>) -> Result<(), String> {
    let layers = dereth_client_runtime::assets::client_layers();
    let taken: std::collections::BTreeSet<DataId> = layers.iter().flat_map(|l| l.ids()).collect();
    for id in ids {
        if portal.read(id).is_ok() || taken.contains(&id) {
            return Err(format!("{id:?} is already taken"));
        }
    }
    Ok(())
}

/// Per AC1 block (x major), whether it holds a land vertex.
fn land_blocks(w: &DenseWorld) -> Vec<bool> {
    let s = w.grid.block_squares();
    let side = w.grid.side();
    let b = w.grid.blocks;
    (0..b * b)
        .map(|k| {
            let (bx, by) = (k / b, k % b);
            (0..=s).any(|i| (0..=s).any(|j| !w.vertex[(bx * s + i) * side + by * s + j].water))
        })
        .collect()
}

/// A map picture: its record, its pixels as RGB, and its width and height.
type MapPicture = (Vec<u8>, Vec<u8>, (usize, usize));

/// The folder the overlay folder sits in, where the notes beside it go.
/// A landblock's info with nothing in it ([`cleared::empty`]).
fn cleared_empty(id: DataId) -> LandblockInfo {
    cleared::empty(id)
}

fn beside_of(out: &Path) -> PathBuf {
    out.parent().unwrap_or(Path::new(".")).to_path_buf()
}

/// The map window's picture over AC1's files with the overlay in `out` laid on: the retail
/// picture's frame with the converted land in its marker box, drawn as a world builder's publish
/// draws it again over the land as its world edits it ([`picture::draw`]). The record, its pixels
/// as RGB, and its size.
fn map_picture(
    ac1: &Path,
    out: &Path,
    portal: &DatFile,
    world_key: &str,
) -> Result<MapPicture, String> {
    let bytes = portal
        .read(DataId(MAP_ID))
        .map_err(|e| format!("AC1 map picture: {e}"))?;
    let store = dereth_dat::RetailDatStore::open_dir(ac1)
        .map_err(|e| format!("{e:?}"))?
        .with_overlay(
            &OverlayDir::new(out).map_err(|e| format!("{e:?}"))?,
            Some(world_key),
        )
        .map_err(|e| format!("{e:?}"))?;
    let grid = dereth_scene::world_map::MapGrid::read(&store)?;
    let drawn = picture::draw(&bytes, grid).map_err(|e| format!("AC1 map picture: {e}"))?;
    Ok((drawn.record, drawn.rgb, drawn.size))
}

/// An RGB picture as a PNG.
fn write_png(path: &Path, rgb: &[u8], (w, h): (usize, usize)) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut e = png::Encoder::new(
        std::io::BufWriter::new(f),
        u32::try_from(w).unwrap_or(0),
        u32::try_from(h).unwrap_or(0),
    );
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .and_then(|mut wr| wr.write_image_data(rgb))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn par_rows<T: Send, F: Fn(usize) -> T + Sync>(n: usize, f: F) -> Vec<T> {
    crate::ac2_world::dense::par_map(n, f)
}

/// The file of the world's own rules in its overlay folder, as Empyrean reads it.
const WORLD_RULES: &str = "world.toml";
/// The file in the overlay folder that names the views behind character select, as Dereth reads it.
const VISTA: &str = dereth_client_runtime::vista::FILE;

/// The views behind character select at `path`, as they are copied into the overlay folder.
///
/// # Errors
/// The file does not read, or does not read as Dereth reads its views.
fn read_vista(path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    dereth_client_runtime::vista::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text)
}

/// The ground under a world point as the statics ask for it ([`statics::Under`]): AC2's, the
/// converted world's as it stands now, whether the converted square has a water corner, and the
/// square. None off AC2's land or the converted world.
fn under_of<'a>(
    g: &'a Ac2Ground,
    w: &'a DenseWorld,
) -> impl Fn(f64, f64) -> Option<statics::Under> + 'a {
    let (step, wside) = (w.grid.spacing(), w.grid.side());
    // LINT-OK: square indices of a world a few thousand squares wide.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    move |x: f64, y: f64| {
        let ac2_ground = g.ground(x, y)?;
        if x < 0.0 || y < 0.0 {
            return None;
        }
        let (i, j) = ((x / step).floor() as usize, (y / step).floor() as usize);
        if i + 1 >= wside || j + 1 >= wside {
            return None;
        }
        let wet = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)]
            .iter()
            .any(|&(a, b)| w.vertex[a * wside + b].water);
        Some((ac2_ground, w.height_at(x, y, true), wet, (i, j)))
    }
}

/// The table of the environment each AC2 cell mesh was made as, in the overlay folder.
const ENVIRONMENTS: &str = "environments.tsv";

/// The surface detail of the cells and statics made: for each surface the building rooms and
/// dungeon cells draw with, in their meshes' own looks (`own`) and in every look a cell dresses a
/// mesh in (`looks`), and each surface of the placed statics and the buildings' shells
/// (`statics`, [`statics::Statics::details`]), whose material AC2 details with a picture of its
/// own, that picture (written as an image texture, as it is) and its scale, blended as AC2 blends
/// it, by a signed add.
///
/// # Errors
/// A picture that will not read.
#[allow(clippy::too_many_arguments)]
fn surface_detail_record<'a>(
    wr: &auberean_world::records::WorldRecords,
    ac2: &dereth_ac2_convert::source::Ac2,
    own: impl Iterator<Item = (u32, &'a rooms::Room)>,
    looks: impl Iterator<Item = (&'a (u32, u32, u32), &'a Vec<DataId>)>,
    statics: &BTreeMap<u32, (u32, [f32; 2])>,
    pictures: &mut art::Pictures,
    ids: &mut art::Ids,
    out: &mut art::Records,
) -> Result<dereth_assets::ac2_content::surface_detail::SurfaceDetail, String> {
    use dereth_assets::ac2_content::surface_detail::{
        DetailBlend, SurfaceDetail, SurfaceDetailEntry,
    };
    let mut found: BTreeMap<u32, (u32, [f32; 2])> = statics.clone();
    let mut take =
        |mesh: u32, look: Option<&auberean_world::look::PartLook>, surfaces: &[DataId]| {
            for (surface, picture, scale) in
                dereth_ac2_convert::cell::surface_details(wr, ac2, mesh, look, surfaces)
            {
                found.entry(surface.raw()).or_insert((picture, scale));
            }
        };
    for (mesh, room) in own {
        take(mesh, None, &room.1);
    }
    for (&(mesh, key, strength), surfaces) in looks {
        let look = auberean_world::place::appearance_look(wr, key, f32::from_bits(strength));
        take(mesh, look.as_ref(), surfaces);
    }
    let mut record = SurfaceDetail::default();
    for (surface, (picture, tiling)) in found {
        let (texture, _) = pictures.texture(
            ac2,
            picture,
            dereth_ac2_convert::surface::MODEL_IMAGE_CATEGORY,
            ids,
            out,
        )?;
        record.entries.push(SurfaceDetailEntry {
            surface: DataId(surface),
            texture,
            tiling,
            blend: DetailBlend::SignedAdd,
        });
    }
    Ok(record)
}

/// The light of the dungeon `m`, made in block `block` from its cell `first` on: AC2's ambient and
/// fog for the dungeon's own block. `None` when AC2 names none, or the dungeon has no cells.
fn dungeon_look(
    ac2: &auberean_world::records::WorldRecords,
    m: &vaults::Made,
    block: (usize, usize),
    first: u32,
) -> Option<dereth_assets::ac2_content::dungeon_light::DungeonLook> {
    use dereth_assets::ac2_content::dungeon_light::{DungeonFog, DungeonLook};
    let count = u32::try_from(m.cells.len()).ok().filter(|&n| n > 0)?;
    let lights = auberean_world::inside::BlockLights::of(ac2, m.ac2.0, m.ac2.1)?;
    let id = (u32::try_from(block.0).ok()? << 24) | (u32::try_from(block.1).ok()? << 16);
    let rgb = |c: &auberean_world::color::Color| [c.r, c.g, c.b];
    Some(DungeonLook {
        first: id | first,
        last: id | (first + count - 1),
        ambient: rgb(&lights.ambient),
        fog: lights.fog.map(|(c, near, far)| DungeonFog {
            color: rgb(&c),
            near,
            far,
        }),
    })
}

/// `environments.tsv`: a line per AC2 cell mesh and what it was made for (a building's rooms, or
/// the dungeons), with the environment made and the surfaces its cells name, in order. A mesh
/// that makes no cell has no line.
fn environments_table<'a>(
    rooms: &BTreeMap<u32, Option<rooms::Room>>,
    dungeons: impl Iterator<Item = (u32, &'a rooms::Room)>,
) -> String {
    let mut s = String::from("mesh\tmade_for\tenvironment\tsurfaces\n");
    let rows = rooms
        .iter()
        .filter_map(|(&m, r)| Some((m, "building", r.as_ref()?)))
        .chain(dungeons.map(|(m, r)| (m, "dungeon", r)));
    for (mesh, made_for, (env, surfaces, _, _)) in rows {
        let surfaces: Vec<String> = surfaces
            .iter()
            .map(|d| format!("{:08X}", d.raw()))
            .collect();
        let _ = writeln!(
            s,
            "{mesh:08X}\t{made_for}\t{:08X}\t{}",
            env.raw(),
            surfaces.join(" ")
        );
    }
    s
}

/// The table of each dungeon piece's surfaces in every look AC2's dungeons dress their kits in, in
/// the overlay folder.
const LOOKS: &str = "looks.tsv";

/// `looks.tsv`: a line per AC2 cell mesh the dungeons are drawn with (`made_for` `dungeon` in
/// `environments.tsv`) and appearance key of [`vaults::DUNGEON_LOOKS`] whose look changes the
/// mesh's materials, `mesh appearance surfaces`, tab-separated, the ids in hex and the surfaces
/// apart by spaces, in the slots of the mesh's dungeon environment (one for each of its materials,
/// then the clear one its own list ends with). A key with no line for a mesh draws it in its own
/// surfaces. The header line is the table's version.
fn looks_table(rows: &[(u32, u32, Vec<DataId>)]) -> String {
    let mut s = String::from("mesh\tappearance\tsurfaces\n");
    for (mesh, key, surfaces) in rows {
        let surfaces: Vec<String> = surfaces
            .iter()
            .map(|d| format!("{:08X}", d.raw()))
            .collect();
        let _ = writeln!(s, "{mesh:08X}\t{key:08X}\t{}", surfaces.join(" "));
    }
    s
}

/// The file in the overlay folder holding the things the world places itself, as Empyrean reads
/// it: one landblock instance a line, `guid wcid cell x y z qw qx qy qz [links]`, tab-separated.
const PLACEMENTS: &str = "placements.tsv";

/// How many placements `text` holds, each in a cell the world has: an outdoor cell of any block,
/// or one of the cells of a block this world writes (`written`, its cell count).
///
/// # Errors
/// A line that does not read, or a cell the world does not have.
fn check_placements(
    text: &str,
    written: &std::collections::BTreeMap<(usize, usize), u32>,
) -> Result<usize, String> {
    let mut n = 0;
    for (k, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') || line.starts_with("guid\t") {
            continue;
        }
        let bad = |what: &str| format!("placements line {}: {what}: `{line}`", k + 1);
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 10 && f.len() != 11 {
            return Err(bad("expected 10 or 11 tab-separated fields"));
        }
        let cell = f[2].trim();
        let cell = u32::from_str_radix(cell.trim_start_matches("0x"), 16)
            .map_err(|_| bad("the cell is not hex"))?;
        let (block, low) = (
            ((cell >> 24) as usize, ((cell >> 16) & 0xFF) as usize),
            cell & 0xFFFF,
        );
        let has = (1..=0x40).contains(&low)
            || written
                .get(&block)
                .is_some_and(|&c| (0x0100..0x0100 + c).contains(&low));
        if !has {
            return Err(bad(&format!("cell {cell:08X} is not one this world has")));
        }
        n += 1;
    }
    Ok(n)
}

/// The world's own rules: AC2's dungeons lie under its land, so Empyrean tells a dungeon by its
/// cells rather than by flat land; and the world is AC2's, so none of AC1's people, creatures,
/// doors, portals or houses from ACE's world database are placed in it.
const WORLD_RULES_TEXT: &str = "# This world's own rules, read by Empyrean.
# The dungeons lie under the land: a position is in a dungeon by its cell.
dungeons_by_cells = true
# The world places its own things: nothing from the world database is placed in it.
own_placements = true
";

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the AC2 world's build)

    /// The looks table starts with its header, the version a world builder reads it by, and names
    /// each mesh, appearance and surface in eight hex digits, the surfaces apart by single spaces.
    #[test]
    fn the_looks_table_is_its_header_then_a_line_per_mesh_and_look() {
        let rows = [(
            0x0100_001C,
            0x4100_0026,
            vec![
                DataId(0x0800_D001),
                DataId(0x0800_D002),
                DataId(0x0800_CFEE),
            ],
        )];
        assert_eq!(
            looks_table(&rows),
            "mesh\tappearance\tsurfaces\n0100001C\t41000026\t0800D001 0800D002 0800CFEE\n"
        );
    }

    /// The installs' files are held to the expected ones unless `--any-install` says otherwise;
    /// the ledger goes beside the overlay folder unless named; the start point is the tool's unless
    /// a world names its own.
    #[test]
    fn any_install_is_asked_for_and_the_ledger_is_beside_the_overlay() {
        let args = |extra: &[&str]| {
            let mut a: Vec<String> = ["--ac1", "a", "--ac2", "b", "--out", "w/overlay"]
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
            a.extend(extra.iter().map(|s| (*s).to_owned()));
            Args::parse(&a)
        };
        let plain = args(&[]).expect("reads");
        assert!(!plain.any_install);
        assert_eq!(plain.ledger, Path::new("w").join("generations.tsv"));
        assert!(args(&["--any-install"]).expect("reads").any_install);
        assert_eq!(
            args(&["--ledger", "l.tsv"]).expect("reads").ledger,
            PathBuf::from("l.tsv")
        );
        assert!(args(&["--bogus", "x"]).is_err());
        // The start point is the tool's own unless a world gives its own file.
        assert_eq!(plain.start, None);
        assert_eq!(
            args(&["--start", "land/start.toml"]).expect("reads").start,
            Some(PathBuf::from("land/start.toml"))
        );
        // No view behind character select unless a world gives its own file.
        assert_eq!(plain.vista, None);
        assert_eq!(
            args(&["--vista", "land/vista.toml"]).expect("reads").vista,
            Some(PathBuf::from("land/vista.toml"))
        );
    }

    /// The land grows by AC2's scenery as its scenery layer unless `--scenery scenes` asks for
    /// AC1 scenes; an omit list read from the world makes the grass its to name, every other frill
    /// growing unless `--frills` says otherwise.
    #[test]
    fn the_land_grows_by_its_scenery_layer_and_an_omit_list_names_the_grass() {
        let args = |extra: &[&str]| {
            let mut a: Vec<String> = ["--ac1", "a", "--ac2", "b", "--out", "w/overlay"]
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
            a.extend(extra.iter().map(|s| (*s).to_owned()));
            Args::parse(&a).expect("reads")
        };
        assert!(args(&[]).scenery_layer);
        assert!(!args(&["--scenery", "scenes"]).scenery_layer);
        assert_eq!(args(&[]).scenery_omit, None);
        let listed = args(&["--scenery-omit", "land/scenery-omit.tsv"]);
        assert_eq!(
            listed.scenery_omit,
            Some(PathBuf::from("land/scenery-omit.tsv"))
        );
        assert_eq!(listed.frills, grown::Frills::On);
        assert_eq!(
            args(&["--scenery-omit", "x", "--frills", "off"]).frills,
            grown::Frills::Off
        );
        assert!(FILE_OPTIONS.contains(&"--scenery-omit"));
    }

    /// AC2's grass and the frills that lie along the ground are left out of the cover unless
    /// `--frills on` asks for them; its upright frills grow unless `--frills off` leaves them out.
    #[test]
    fn the_cover_grows_only_upright_frills_unless_asked() {
        let args = |extra: &[&str]| {
            let mut a: Vec<String> = ["--ac1", "a", "--ac2", "b", "--out", "w/overlay"]
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
            a.extend(extra.iter().map(|s| (*s).to_owned()));
            Args::parse(&a).expect("reads")
        };
        assert_eq!(args(&[]).frills, grown::Frills::Upright);
        assert_eq!(
            args(&["--frills", "upright"]).frills,
            grown::Frills::Upright
        );
        assert!(Args::parse(
            &[
                "--ac1",
                "a",
                "--ac2",
                "b",
                "--out",
                "w/overlay",
                "--frills",
                "no-grass"
            ]
            .map(str::to_owned)
        )
        .is_err());
        assert_eq!(args(&["--frills", "on"]).frills, grown::Frills::On);
        assert_eq!(args(&["--frills", "off"]).frills, grown::Frills::Off);
    }

    /// A world's view behind character select is taken as written when it reads as Dereth reads
    /// it, and refused otherwise; a world repository's `converter_args` names it from its folder.
    #[test]
    fn a_worlds_view_is_read_from_its_folder_and_refused_when_dereth_would_not_read_it() {
        let w = world_toml(
            "land-vista",
            "converter_args = [\"--vista\", \"land/vista.toml\"]
ledger = \"land/generations.tsv\"
",
        );
        let folder = w.parent().expect("folder");
        let a = world_args(&w, &[]).expect("reads");
        let file = folder.join("land/vista.toml");
        assert_eq!(a.vista.as_deref(), Some(file.as_path()));
        std::fs::create_dir_all(folder.join("land")).expect("folder");
        let good = "version = 1
camera = \"0x5A5B [20 30 90] yaw 1 pitch -0.1\"
";
        std::fs::write(&file, good).expect("writes");
        assert_eq!(read_vista(&file).as_deref(), Ok(good));
        std::fs::write(
            &file,
            "version = 1
",
        )
        .expect("writes");
        assert!(read_vista(&file).is_err());
        let _ = std::fs::remove_dir_all(folder);
    }
    use crate::ac2_world::*;

    /// A world repository's `world.toml` in a fresh folder, its `[land]` holding `land`.
    fn world_toml(name: &str, land: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dereth-art-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let p = dir.join("world.toml");
        std::fs::write(&p, format!("[world]\nname = \"w\"\n\n[land]\n{land}")).expect("writes");
        p
    }

    fn world_args(world: &Path, extra: &[&str]) -> Result<Args, String> {
        let mut a: Vec<String> = vec![
            "--world".into(),
            world.to_string_lossy().into_owned(),
            "--dats".into(),
            "ac1".into(),
            "--ac2-dats".into(),
            "ac2".into(),
            "--out".into(),
            "built/overlay".into(),
        ];
        a.extend(extra.iter().map(|s| (*s).to_owned()));
        Args::parse_world(&a)
    }

    /// A world repository's `[land]` gives the converter its arguments, the ledger and the land it
    /// pins; the files it names are read from the repository's folder, and the command line gives
    /// only the installs and the folder.
    #[test]
    fn a_world_repositorys_land_gives_the_converter_its_arguments_ledger_and_pin() {
        let w = world_toml(
            "land-args",
            "converter_args = [\"--vaults\", \"land/vaults.txt\", \"--start\", \"land/start.toml\", \"--names\", \"off\"]\nledger = \"land/generations.tsv\"\ncontent_sha256 = \"ab12\"\ngeneration = 4\n",
        );
        let folder = w.parent().expect("folder");
        let a = world_args(&w, &[]).expect("reads");
        assert_eq!((a.ac1, a.ac2), (PathBuf::from("ac1"), PathBuf::from("ac2")));
        assert_eq!(a.out, PathBuf::from("built/overlay"));
        assert_eq!(a.ledger, folder.join("land/generations.tsv"));
        assert_eq!(a.vaults, Some(folder.join("land/vaults.txt")));
        assert_eq!(a.start, Some(folder.join("land/start.toml")));
        assert!(!a.names);
        assert_eq!(
            a.pin,
            Some(Pin {
                content: "ab12".into(),
                generation: 4,
                converter: None,
            })
        );
        assert!(!a.new_land);
        assert!(world_args(&w, &["--new-land"]).expect("reads").new_land);
        // The reports are written unless the command line says off.
        assert!(a.reports);
        assert!(
            !world_args(&w, &["--reports", "off"])
                .expect("reads")
                .reports
        );
        assert!(world_args(&w, &["--reports", "maybe"]).is_err());
        // The command line gives the installs and the folder, and nothing else.
        assert!(world_args(&w, &["--ledger", "x.tsv"]).is_err());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// `converter_args` can't give what the command line or `[land]` gives, a world repository
    /// names its ledger, and a land not pinned yet reads with no pin.
    #[test]
    fn a_world_repositorys_land_is_refused_where_it_gives_the_command_lines_part_or_no_ledger() {
        for (name, land) in [
            (
                "land-out",
                "converter_args = [\"--out\", \"x\"]\nledger = \"l.tsv\"\n",
            ),
            (
                "land-ledger",
                "converter_args = [\"--ledger\", \"x\"]\nledger = \"l.tsv\"\n",
            ),
            ("land-none", "converter_args = []\n"),
        ] {
            let w = world_toml(name, land);
            assert!(world_args(&w, &[]).is_err(), "{name}");
            let _ = std::fs::remove_dir_all(w.parent().expect("folder"));
        }
        let w = world_toml("land-new", "ledger = \"l.tsv\"\n");
        assert_eq!(world_args(&w, &[]).expect("reads").pin, None);
        let _ = std::fs::remove_dir_all(w.parent().expect("folder"));
    }

    /// An install whose files are not the expected ones is refused with a flag to build from it
    /// anyway, and the command line takes that flag.
    #[test]
    fn the_flag_an_unexpected_install_is_refused_with_is_one_the_command_line_takes() {
        let w = world_toml("land-any-install", "ledger = \"l.tsv\"\n");
        let folder = w.parent().expect("folder").to_path_buf();
        for side in ["ac1", "ac2"] {
            std::fs::create_dir_all(folder.join(side)).expect("folder");
        }
        for input in &INPUTS {
            let side = if input.side == Side::Ac1 {
                "ac1"
            } else {
                "ac2"
            };
            std::fs::write(folder.join(side).join(input.name), "not the expected file")
                .expect("writes");
        }
        let at = |extra: &[&str]| {
            let mut a = world_args(&w, extra)?;
            a.ac1 = folder.join("ac1");
            a.ac2 = folder.join("ac2");
            Ok::<_, String>(a)
        };
        let plain = at(&[]).expect("reads");
        assert!(!plain.any_install);
        let refused = check_inputs(&plain).expect_err("refused");
        let flag = refused
            .split_whitespace()
            .find(|w| w.starts_with("--"))
            .expect("a flag in the refusal");
        let anyway = at(&[flag]).expect("the suggested command line reads");
        assert!(anyway.any_install, "{refused}");
        assert_eq!(check_inputs(&anyway).map(|l| l.len()), Ok(INPUTS.len()));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A world repository of source format 2 asks for its land by format and recipe: no ledger
    /// of contents, and its exact pins (now provenance under `[land.authored]`) are no pin.
    #[test]
    fn a_format_2_worlds_land_is_asked_for_by_its_format_and_recipe_and_pins_nothing() {
        let dir = std::env::temp_dir().join(format!("dereth-art-land-f2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("land")).expect("folder");
        std::fs::write(dir.join("land/vaults.txt"), "a vault\n").expect("writes");
        let w = dir.join("world.toml");
        std::fs::write(
            &w,
            "format_version = 2\nkey = \"a-world\"\n\n[land]\nland_format = 1\nrecipes = \"land/recipes.tsv\"\nconverter_args = [\"--vaults\", \"land/vaults.txt\"]\n\n[land.authored]\ncontent_sha256 = \"ab12\"\ngeneration = 4\n",
        )
        .expect("writes");
        let a = world_args(&w, &[]).expect("reads");
        assert_eq!(a.pin, None);
        let asked = dereth_pack::land::read(&w).expect("reads").expect("a land");
        assert_eq!(
            a.land,
            Some(FormatLand {
                key: "a-world".into(),
                land_format: 1,
                recipe: asked.recipe,
                recipes: dir.join("land/recipes.tsv"),
            })
        );
        assert_eq!(a.vaults, Some(dir.join("land/vaults.txt")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A land of a world of format 2 is built only in the land format the world needs, from a
    /// recipe its ledger holds (or a new land's, which `--new-land` adds), and is numbered by the
    /// converter's revision and the recipe's generation, naming its world by that number.
    #[test]
    fn a_format_2_land_is_refused_in_another_format_or_from_an_unknown_recipe_and_numbered_by_revision_and_recipe(
    ) {
        let dir = std::env::temp_dir().join(format!("dereth-art-number-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let land = FormatLand {
            key: "a-world".into(),
            land_format: LAND_FORMAT,
            recipe: [7; 32],
            recipes: dir.join("recipes.tsv"),
        };
        for other in [LAND_FORMAT + 1, LAND_FORMAT.saturating_sub(1)] {
            if other == LAND_FORMAT {
                continue;
            }
            let e = number_land(
                &FormatLand {
                    land_format: other,
                    ..land.clone()
                },
                true,
            )
            .expect_err("another format");
            assert!(e.contains("land format"), "{e}");
        }
        let e = number_land(&land, false).expect_err("a recipe the ledger lacks");
        assert!(e.contains("--new-land"), "{e}");
        let n = number_land(&land, true).expect("a new land");
        assert_eq!(
            n,
            Numbered {
                recipe_generation: 1,
                new_recipe: true,
                land: LAND_REVISION * 1000 + 1,
                key: "a-world".into(),
            }
        );
        assert!(n
            .world(&[1; 32])
            .starts_with(&format!("a-world land {} ", LAND_REVISION * 1000 + 1)));
        // Its recipe recorded, a later recipe is the next generation, and the first keeps its own.
        record_recipe(&land).expect("recorded");
        let later = FormatLand {
            recipe: [8; 32],
            ..land.clone()
        };
        record_recipe(&later).expect("recorded");
        assert_eq!(
            number_land(&later, false).expect("held").recipe_generation,
            2
        );
        let n = number_land(&land, false).expect("held");
        assert_eq!((n.recipe_generation, n.new_recipe), (1, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A land built again under the same number names another world when what it holds changed,
    /// so a client holding the land before is sent the new one rather than told it has it; built
    /// again holding the same, it names the same world. Every land over the same files holds the
    /// same iterations, so the name is what tells them apart.
    #[test]
    fn a_land_built_again_with_other_content_names_another_world_and_with_the_same_the_same() {
        let n = Numbered {
            recipe_generation: 4,
            new_recipe: false,
            land: LAND_REVISION * 1000 + 4,
            key: "a-world".into(),
        };
        let records = |light: &[u8]| -> [u8; 32] {
            crate::ac2_world::iteration::digest([
                (REGION_ID, b"the region".as_slice()),
                (0x0D00_8001, light),
            ])
        };
        let before = n.world(&records(b"no light"));
        let again = n.world(&records(b"no light"));
        let lit = n.world(&records(b"a room light"));
        assert_eq!(before, again, "the same content, the same world");
        assert_ne!(before, lit, "other content, another world");
        for w in [&before, &lit] {
            assert_eq!(
                dereth_dat::overlay::split_land(w),
                Some(("a-world", n.land)),
                "{w}"
            );
            assert_eq!(dereth_dat::overlay::plain_world(w), "a-world");
        }
        // A client names the world it holds to a server by the name's hash.
        assert_ne!(
            dereth_dat::overlay::world_hash(&before),
            dereth_dat::overlay::world_hash(&lit)
        );
    }

    /// A build is taken only as the land the world pins, numbered as it pins it: other content,
    /// a ledger that numbers it otherwise (one older than the repository's), or no pin at all are
    /// refused unless the build is a new land.
    #[test]
    fn a_build_is_refused_unless_it_is_the_pinned_land_or_a_new_one() {
        let mut a = Args::parse(&["--ac1", "a", "--ac2", "b", "--out", "o"].map(str::to_owned))
            .expect("reads");
        a.pin = Some(Pin {
            content: "ab12".into(),
            generation: 4,
            converter: Some("47ced4bf571c9b3a85da584dab90b0af6cf59564".into()),
        });
        assert!(check_pin(&a, "ab12", 4, false).is_ok());
        assert_eq!(refusal(&a, "ab12", 4, false), None);
        // Another land: said plainly, what to do first, the digest last for the command line.
        let other = check_pin(&a, "cd34", 5, true).unwrap_err();
        assert!(
            other.starts_with("this converter makes another land than the world pins: the world's land is generation 4, made by the converter at dereth 47ced4bf5, and this one is a land the world's ledger doesn't list. Move the world")
                && other.contains("--new-land")
                && other.ends_with("(content cd34)"),
            "{other}"
        );
        assert!(check_pin(&a, "cd34", 6, false)
            .unwrap_err()
            .contains("the ledger's generation 6, a newer land"));
        // And the line the launcher says it from.
        assert_eq!(
            refusal(&a, "cd34", 5, true).as_deref(),
            Some("refused land 4 47ced4bf5 -")
        );
        assert_eq!(
            refusal(&a, "cd34", 6, false).as_deref(),
            Some("refused land 4 47ced4bf5 6")
        );
        let stale = check_pin(&a, "ab12", 2, false).unwrap_err();
        assert!(
            stale.contains("generation 2") && stale.contains("generation 4"),
            "{stale}"
        );
        let missing = check_pin(&a, "ab12", 4, true).unwrap_err();
        assert!(missing.contains("doesn't hold"), "{missing}");
        a.new_land = true;
        assert!(check_pin(&a, "cd34", 5, true).is_ok());
        a.new_land = false;
        a.pin = None;
        assert!(check_pin(&a, "ab12", 1, true)
            .unwrap_err()
            .contains("--new-land"));
    }

    /// Each AC1 input is known by any of the copies players hold, and by its records in another
    /// layout; a file that is none of them, and holds no records, is not it.
    #[test]
    fn an_input_is_any_copy_players_hold_or_one_of_its_records() {
        let local = INPUTS
            .iter()
            .find(|i| i.name == "client_local_English.dat")
            .expect("the English strings");
        assert_eq!(local.sha256.len(), 2, "research's copy and the launcher's");
        assert!(local.records.is_some());
        let dir = std::env::temp_dir().join(format!("dereth-art-inputs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let path = dereth_dat::ModernDat::Local.in_dir(&dir);
        std::fs::write(&path, "not a data file").expect("writes");
        for copy in local.sha256 {
            assert!(local.holds(&path, copy), "{copy}");
        }
        assert!(!local.holds(&path, &"0".repeat(64)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn placements_must_stand_in_cells_the_world_has() {
        let written = std::collections::BTreeMap::from([((0x6E, 0x8F), 0x86u32)]);
        let row = |cell: &str| {
            format!(
                "0x76E8F000	24037	{cell}	1	2	3	1	0	0	0
"
            )
        };
        let header = "guid	wcid	cell	x	y	z	qw	qx	qy	qz	links
";
        assert_eq!(
            check_placements(
                &format!(
                    "{header}# a note
{}",
                    row("0x6E8F0185")
                ),
                &written
            ),
            Ok(1)
        );
        assert_eq!(check_placements(&row("0x12340040"), &written), Ok(1));
        assert!(check_placements(&row("0x6E8F0186"), &written).is_err());
        assert!(check_placements(&row("0x6E900100"), &written).is_err());
        assert!(check_placements(
            "0x76E8F000	1
",
            &written
        )
        .is_err());
    }
    /// The converter's revision and the content it makes of the test sets, pinned: a change to
    /// what the converter makes from the same installs is a new land, so it raises
    /// [`LAND_REVISION`] and pins the content anew in [`PINNED_CONTENT`]. The same content on every
    /// machine is what lets a land's number name it: pinned on Windows (x86_64), and the same pin
    /// must hold on macOS (aarch64).
    const PINNED: (u32, &str) = (5, PINNED_CONTENT);

    /// The whole default conversion of the test sets (`DERETH_TEST_DAT_DIR`'s AC1 files and
    /// `AUBEREAN_TEST_DAT_DIR`'s AC2 files, whatever their hashes) makes the content [`PINNED`]
    /// for this revision.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn the_default_conversion_of_the_test_sets_is_the_content_pinned_for_this_land_revision() {
        let ac1 = dereth_dat::testing::dat_dir();
        let ac2 = auberean_dat::testing::require_target_install();
        let dir = std::env::temp_dir().join(format!("dereth-art-pinned-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = dir.join("overlay");
        let mut args = Args::parse(&[
            "--ac1".to_owned(),
            ac1.to_string_lossy().into_owned(),
            "--ac2".to_owned(),
            ac2.to_string_lossy().into_owned(),
            "--out".to_owned(),
            out.to_string_lossy().into_owned(),
            "--any-install".to_owned(),
        ])
        .expect("arguments");
        args.new_land = true;
        build(&args).expect("the conversion");
        let stats = std::fs::read_to_string(dir.join("stats.txt")).expect("stats");
        let content = stats
            .lines()
            .find_map(|l| l.strip_prefix("overlay content "))
            .and_then(|l| l.split_whitespace().next())
            .expect("the content line")
            .to_owned();
        // Its rooms' light is a record for each block, by the block's id, naming its block's
        // rooms alone, small enough to go in one message; never one record of every room.
        let portal = OverlayDir::new(&out)
            .and_then(|d| d.open(ModernDat::Portal).map_err(Into::into))
            .expect("the portal overlay");
        let blocks: Vec<DataId> = portal
            .iter_ids()
            .filter(|id| dereth_assets::ac2_content::room_light::light_block(*id).is_some())
            .collect();
        let has_one_record = portal
            .entry(dereth_assets::ac2_content::room_light::ROOM_LIGHT)
            .is_some();
        let mut rooms = 0;
        for id in &blocks {
            let bytes = portal.read(*id).expect("the block's room light");
            assert!(bytes.len() < 8 << 20, "{id:?}: {} bytes", bytes.len());
            let r = dereth_assets::ac2_content::room_light::RoomLight::decode(&bytes)
                .expect("the block's room light reads");
            rooms += r.len();
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!has_one_record, "one room light record of every room");
        assert!(
            !blocks.is_empty() && rooms > blocks.len(),
            "{} blocks, {rooms} rooms",
            blocks.len()
        );
        assert_eq!(
            (LAND_REVISION, content.as_str()),
            PINNED,
            "the converter makes other content than this revision's: raise LAND_REVISION and pin the new content (and the same pin must hold on every system)"
        );
    }

    /// A small area built twice gives the same bytes: AC2's ground about Cragstone read, sampled
    /// onto the dense grid, rounded into a height table fitted to it and cut, block by block.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_small_area_built_twice_gives_the_same_bytes() {
        let dir = auberean_dat::testing::require_target_install();
        let build = || -> (Vec<u8>, usize) {
            // AC2's blocks are 160 m: four of them about Cragstone hold the three AC1 blocks built.
            let (g, ..) = read_ac2_area(&dir, (0x6E, 0xA8), 4).expect("AC2's ground");
            let grid = Grid {
                blocks: 3,
                cells: 8,
                cell_len: 24.0,
                steps: STEPS,
            };
            let mut w = DenseWorld::sample(&g, grid);
            let heights: Vec<f32> = w
                .vertex
                .iter()
                .filter(|v| !v.water)
                .map(|v| v.exact)
                .collect();
            let (t, _) = table::fitted(&heights, MAX_ROUNDING);
            w.finish(&g, t);
            let mut out = Vec::new();
            for bx in 0..3 {
                for by in 0..3 {
                    let (words, h, cuts, fine) = w.block(bx, by);
                    out.extend(words.iter().flat_map(|w| w.to_le_bytes()));
                    out.extend(h);
                    out.extend(cuts);
                    out.extend(fine);
                }
            }
            (out, heights.len())
        };
        let (first, land) = build();
        assert!(land > 1000, "the area is land: {land} land vertices");
        assert_eq!(first, build().0);
    }
    /// The pedestal AC2 places at 8AB5 (AC1's 7396, static 36): the converted ground under it,
    /// pinned to AC2's, stands within 0.15 m of AC2's at its origin, nearer than the converted
    /// triangles alone stood it.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn the_ground_under_a_placed_static_is_pinned_to_ac2s() {
        let dir = auberean_dat::testing::require_target_install();
        // AC2's block 8AB4 and AC1's 7396 share a south-west corner (960 m is six AC2 blocks and
        // five AC1 blocks), so the area's meters are block 7396's own.
        let (g, ..) = read_ac2_area(&dir, (0x8A, 0xB4), 2).expect("AC2's ground");
        let grid = Grid {
            blocks: 1,
            cells: 8,
            cell_len: 24.0,
            steps: STEPS,
        };
        let mut w = DenseWorld::sample(&g, grid);
        let heights: Vec<f32> = w
            .vertex
            .iter()
            .filter(|v| !v.water)
            .map(|v| v.exact)
            .collect();
        let (t, _) = table::fitted(&heights, MAX_ROUNDING);
        w.finish(&g, t);
        // The pedestal's box on the ground, and its origin.
        let footprint = (63.0, 170.0, 72.5, 180.0);
        let origin = (67.85, 175.85);
        let off = |w: &DenseWorld| {
            w.height_at(origin.0, origin.1, true) - dense::target_at(&g, origin.0, origin.1)
        };
        let before = off(&w);
        let at = pinned::under(&[footprint]);
        let (moved, past_cap) = w.pin_to(&g, &at, &vec![1.0; at.len()]);
        let after = off(&w);
        assert!(
            moved > 0 && past_cap == 0,
            "{moved} moved, {past_cap} past the cap"
        );
        assert!(
            after.abs() < 0.15,
            "the ground at its origin is {after:.3} m off AC2's"
        );
        assert!(
            after.abs() < before.abs(),
            "{before:.3} m off before, {after:.3} m after"
        );
    }

    /// AC2's building at 66A9 (AC1's 558D) has its hall reach into a hillside, and AC2's ground
    /// a hole there. The converted ground filling the hole stood well over the floor of its
    /// doorway, and held a body walked in up on it, short of the hall; lowered at the doorway, it
    /// stands under the floor.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn the_ground_filling_the_hole_at_a_doorway_into_a_hill_is_lowered_under_its_floor() {
        use auberean_assets::mesh::CellMesh;
        use dereth_primitives::frame::V3 as _;
        let dir = auberean_dat::testing::require_target_install();
        // AC2's block 66A8 and AC1's 558C share a south-west corner, so the area's meters are
        // block 558C's own.
        let (g, ..) = read_ac2_area(&dir, (0x66, 0xA8), 3).expect("AC2's ground");
        let grid = Grid {
            blocks: 2,
            cells: 8,
            cell_len: 24.0,
            steps: STEPS,
        };
        let mut w = DenseWorld::sample(&g, grid);
        let heights: Vec<f32> = w
            .vertex
            .iter()
            .filter(|v| !v.water)
            .map(|v| v.exact)
            .collect();
        let (t, _) = table::fitted(&heights, MAX_ROUNDING);
        w.finish(&g, t);
        // The hall's doorway out to the land, in the area's meters, its heights lowered as the
        // land's are; and the middle of the hall's points.
        let wr = statics::world_records(&dir).expect("AC2's records");
        let hall = wr.cell(0x66, 0xA9, 0x0100).expect("the hall");
        let mesh = wr.get::<CellMesh>(hall.mesh.0).expect("its mesh");
        let (points, floor) = rooms::floor_of(&mesh);
        let place = |v: Vec3| {
            let r = hall.frame.rotation;
            let r = dereth_primitives::Quat {
                w: r.w,
                x: r.x,
                y: r.y,
                z: r.z,
            };
            let v = rooms::turn(r, v);
            let o = hall.frame.origin;
            // The hall's block is one north of the area's corner.
            #[allow(clippy::cast_possible_truncation)]
            Vec3::new(
                o.x + v.x,
                o.y + v.y + 160.0,
                table::lower(f64::from(o.z + v.z)) as f32,
            )
        };
        let way = hall
            .portals
            .iter()
            .find(|p| p.flags & 2 != 0)
            .expect("a way out");
        let polygon =
            &mesh.mesh.physics_polygons[usize::from(mesh.portals[usize::from(way.portal)].polygon)];
        #[allow(clippy::cast_precision_loss)]
        let n = points.len() as f32;
        let d = sills::Doorway {
            corners: polygon
                .vertices
                .iter()
                .map(|&i| place(points[usize::from(i)]))
                .collect(),
            inside: points
                .iter()
                .map(|&p| place(p))
                .fold(Vec3::ZERO, |a, p| a.add(p))
                .mul(1.0 / n),
            floor: floor.iter().map(|t| t.map(place)).collect(),
        };
        // The hall's floor just inside stands over the doorway's lowest corner.
        let a = sills::across(&d).expect("an upright doorway");
        let bottom = d.corners.iter().map(|c| c.z).fold(f32::INFINITY, f32::min);
        assert!(
            a.floor > f64::from(bottom) + 0.2,
            "the floor at {:.2} m, the doorway's foot at {bottom:.2} m",
            a.floor
        );
        let before = sills::over(&w, &d).expect("an upright doorway");
        assert!(
            before > 1.0,
            "the ground stood {before:.2} m over the doorway's floor"
        );
        sills::lower(&mut w, &g, std::slice::from_ref(&d));
        let after = sills::over(&w, &d).expect("an upright doorway");
        assert!(
            after <= sills::TOLERANCE,
            "the ground stands {after:.2} m over the doorway's floor"
        );
    }
}
