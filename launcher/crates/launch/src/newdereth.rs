//! The New Dereth data set: the data files a New Dereth world is played on, converted from the
//! player's own Asheron's Call 2 files by the art tool beside the client ([`PROGRAM`]), on the
//! player's own computer. Nothing of Asheron's Call 2 ships with Dereth.
//!
//! **What it is built from**: the New Dereth world's `world.toml` (its world repository, which
//! pins the land it is built on: its content digest and its files' hashes, under `[land]`), the
//! player's Asheron's Call files
//! (the Library's default Modern set) and Asheron's Call 2 files (Auberean's library's default
//! set, the one place either Library's Add Folder or Download fills).
//!
//! **Where it is kept**: [`FOLDER`] in the launcher's library folder. A build writes into a
//! folder of its own beside it and takes its place only once it is whole, so a build that fails
//! leaves the set there as it was.
//!
//! **The tool's lines.** A build prints `converter <version>` first ([`converter_of`]), its land
//! format and revision ([`land_of`]) and the content it is pinned to make ([`pinned_of`]), then
//! `step <what>` a line as it goes and `built <dir> <generation>` at the end
//! ([`crate::ac2_look::Line::read`] reads both); its `stats.txt` names the content it built
//! ([`content_of_stats`]).
//!
//! **When it is built again** ([`Built::is_land_of`]): when it is not the land the world pins,
//! its content digest and its files' hashes compared with the world's `[land]`, as Lyceum compares
//! a land it is given; or, for a world that names its land by format, when this launcher's
//! converter makes other land of that format ([`Built::wants_building`]).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The art tool, beside the client.
pub const PROGRAM: &str = crate::ac2_look::PROGRAM;

/// The tool's command that builds the data set.
pub const COMMAND: &str = "newdereth-world";

/// The data set's folder in the launcher's library folder.
pub const FOLDER: &str = "newdereth";

/// The folder a build writes into, beside [`FOLDER`], until it is whole.
pub const BUILDING: &str = ".newdereth-building";

/// The folder the data set it replaces is moved to while the new one takes its place.
pub const REPLACED: &str = ".newdereth-replaced";

/// The file in the launcher's data folder that holds everything the last build said, made anew by
/// each build.
pub const BUILD_LOG: &str = "newdereth-build.log";

/// The folder the build is told to write the data files into, in the folder it builds in.
pub const OVERLAY: &str = "overlay";

/// The file in the data set's folder that says it is the launcher's New Dereth data set, which a
/// hosted world may play without being held to it ([`is_data_set`]): what it was built from.
pub const MARKER: &str = "newdereth.json";

/// Whether the data overlay folder `overlay` is the data files of a New Dereth data set the
/// launcher built: its folder holds [`MARKER`].
#[must_use]
pub fn is_data_set(overlay: &Path) -> bool {
    overlay
        .parent()
        .is_some_and(|set| set.join(MARKER).is_file())
}

/// The build's report that names the content it built, beside the folder of data files.
pub const STATS: &str = "stats.txt";

/// The steps a build says, in the order it takes them, each with the page's words for it. A build
/// may say others; each still counts as a step.
pub const STEPS: [(&str, &str); 13] = [
    ("inputs", "Reading the files"),
    ("ac2", "Reading Asheron's Call 2"),
    ("land", "Land"),
    ("statics", "Buildings and objects"),
    ("dungeons", "Dungeons"),
    ("ledges", "Ledges"),
    ("cover", "Ground cover"),
    ("blocks", "Blocks"),
    ("pictures", "Pictures"),
    ("start", "Starting area"),
    ("writing", "Writing"),
    ("map", "Map"),
    ("verifying", "Checking"),
];

/// What a build step says on the page: the step's plain words, or "Building" for one not known.
#[must_use]
pub fn step_words(step: &str) -> &'static str {
    let first = step.split_whitespace().next().unwrap_or("");
    STEPS
        .iter()
        .find(|(s, _)| *s == first)
        .map_or("Building", |(_, w)| w)
}

/// The converter's version, from its first line `converter <version>`; `None` for any other line.
#[must_use]
pub fn converter_of(line: &str) -> Option<String> {
    let version = line.trim().strip_prefix("converter ")?.trim();
    (!version.is_empty() && !version.contains(char::is_whitespace)).then(|| version.to_owned())
}

/// The land format and revision a converter says it makes, from its line `land format <f> revision
/// <r>` (after `converter <version>`, and alone with `--version`); `None` for any other line.
#[must_use]
pub fn land_of(line: &str) -> Option<(u32, u32)> {
    let mut w = line.trim().strip_prefix("land format ")?.split_whitespace();
    let format = w.next()?.parse().ok()?;
    let (Some("revision"), Some(revision), None) = (w.next(), w.next(), w.next()) else {
        return None;
    };
    Some((format, revision.parse().ok()?))
}

/// The content a converter is pinned to make of the test sets, from its line `pinned content
/// <digest>` (after its land format and revision, and with `--version`), lower case; `None` for
/// any other line. Two converters of one revision saying other pins make other land.
#[must_use]
pub fn pinned_of(line: &str) -> Option<String> {
    let digest = line.trim().strip_prefix("pinned content ")?.trim();
    (!digest.is_empty() && digest.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| digest.to_ascii_lowercase())
}

/// What this launcher's converter makes, as it says with `--version`: its land format and
/// revision, and the content it is pinned to make, when it says one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolLand {
    pub format: u32,
    pub revision: u32,
    pub pinned: Option<String>,
}

impl ToolLand {
    /// The converter's lines `text`; `None` when they say no land format and revision.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let (format, revision) = text.lines().find_map(land_of)?;
        Some(Self {
            format,
            revision,
            pinned: text.lines().find_map(pinned_of),
        })
    }
}

/// The land a Dereth release's art tool makes, as the release's notes end by saying it, on their
/// line `New Dereth land revision <r> (land format <f>).`: its land format and revision. `None`
/// for notes without the line (a release from before it).
#[must_use]
pub fn release_land(notes: &str) -> Option<(u32, u32)> {
    notes.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("New Dereth land revision ")?;
        let (revision, format) = rest.strip_suffix(").")?.split_once(" (land format ")?;
        Some((format.trim().parse().ok()?, revision.trim().parse().ok()?))
    })
}

/// The revision of the newer land a Dereth release makes than this launcher's converter `tool`
/// does, as the release's `notes` say ([`release_land`]): a later revision of the same land format,
/// or any revision of a later format. `None` when the release makes the same land or older, or its
/// notes don't say.
#[must_use]
pub fn newer_land(tool: &ToolLand, notes: &str) -> Option<u32> {
    let (format, revision) = release_land(notes)?;
    (format > tool.format || (format == tool.format && revision > tool.revision))
        .then_some(revision)
}

/// The land revision a host is asked to build the data set again for: its converter's, when that
/// makes a later revision of the land format the set `built` holds, and the host has not answered
/// Later to it (`later`, the revision last put off). Asked once a revision: a later one asks again.
/// `None` for a set that pins its exact content, or a converter of another land format (a world
/// release that needs it says so itself).
#[must_use]
pub fn rebuild_offer(
    built: Option<&Built>,
    tool: Option<&ToolLand>,
    later: Option<u32>,
) -> Option<u32> {
    let (land, tool) = (built?.land.as_ref()?, tool?);
    (tool.format == land.format && tool.revision > land.revision && later != Some(tool.revision))
        .then_some(tool.revision)
}

/// A build the converter refused because the world needs another land format than it makes, as
/// it says on its line `refused format <the world's> <the converter's>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatRefusal {
    pub world: u32,
    pub converter: u32,
}

impl FormatRefusal {
    /// The converter's line, or `None` for any other.
    #[must_use]
    pub fn of(line: &str) -> Option<Self> {
        let mut w = line
            .trim()
            .strip_prefix("refused format ")?
            .split_whitespace();
        let world = w.next()?.parse().ok()?;
        let converter = w.next()?.parse().ok()?;
        w.next().is_none().then_some(Self { world, converter })
    }

    /// What the player is told: what is wrong, and what to do.
    #[must_use]
    pub fn words(&self) -> String {
        if self.world > self.converter {
            format!(
                "New Dereth's newest release needs a newer land (format {}) than this launcher builds (format {}). Update Dereth.",
                self.world, self.converter
            )
        } else {
            format!(
                "New Dereth's newest release is older than this launcher's land (format {}, the release's {}). Build it again once New Dereth has a newer release.",
                self.converter, self.world
            )
        }
    }
}

/// A build the converter refused because the world pins another land, as it says on its line
/// `refused land <the world's generation> <the converter the world names, or -> <this land's
/// generation in the world's ledger, or ->`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandRefusal {
    /// The land generation the world is at.
    pub world: u32,
    /// The converter the world names (its commit's first digits).
    pub converter: Option<String>,
    /// The generation this converter's land is in the world's ledger, when it is there.
    pub this: Option<u32>,
}

impl LandRefusal {
    /// The converter's line, or `None` for any other.
    #[must_use]
    pub fn of(line: &str) -> Option<Self> {
        let mut w = line
            .trim()
            .strip_prefix("refused land ")?
            .split_whitespace();
        let world = w.next()?.parse().ok()?;
        let converter = w.next().filter(|c| *c != "-").map(str::to_owned);
        let this = match w.next()? {
            "-" => None,
            n => Some(n.parse().ok()?),
        };
        w.next().is_none().then_some(Self {
            world,
            converter,
            this,
        })
    }

    /// What the player is told: what is wrong, and what to do.
    #[must_use]
    pub fn words(&self) -> String {
        let named = self
            .converter
            .as_deref()
            .map(|c| format!(" (dereth {c})"))
            .unwrap_or_default();
        let world = self.world;
        match self.this {
            Some(n) if n > world => format!(
                "This launcher builds New Dereth's land generation {n}, newer than the New Dereth world on this computer, which is at generation {world}. Update the New Dereth world to generation {n}, or build with the converter the world names{named}."
            ),
            Some(n) => format!(
                "This launcher builds New Dereth's land generation {n}, older than the New Dereth world on this computer, which is at generation {world}. Update the launcher, or build with the converter the world names{named}."
            ),
            None => format!(
                "The New Dereth world on this computer is at land generation {world}, made with a different converter{named} than this launcher's. Update the New Dereth world to a newer land generation, or build with the converter the world names."
            ),
        }
    }
}

/// The land's files in its folder of data files, each by the `[land]` key that pins its SHA-256.
pub const LAND_FILES: [(&str, &str); 4] = [
    ("overlay_cell.dat", "cell_overlay_sha256"),
    ("overlay_portal.dat", "portal_overlay_sha256"),
    ("places.tsv", "places_sha256"),
    ("world.toml", "rules_sha256"),
];

/// One file the land is built from, as the tool opens it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Input {
    /// Whether it is one of Asheron's Call 2's files, else Asheron's Call's.
    pub ac2: bool,
    pub name: &'static str,
    /// What it is, where its name doesn't say.
    pub what: &'static str,
}

impl Input {
    const fn ac1(dat: dereth_dat::ModernDat, what: &'static str) -> Self {
        Self {
            ac2: false,
            name: dat.file_name(),
            what,
        }
    }

    const fn ac2(name: &'static str, what: &'static str) -> Self {
        Self {
            ac2: true,
            name,
            what,
        }
    }
}

/// What the high-resolution textures are called beside their file's name.
const HIGH_RES: &str = ", the high-resolution textures";

/// Every file the land is built from. The tool needs each of them; the high-resolution textures
/// are the ones a set of either game can be without.
pub const INPUTS: [Input; 8] = [
    Input::ac1(dereth_dat::ModernDat::Cell, ""),
    Input::ac1(dereth_dat::ModernDat::Portal, ""),
    Input::ac1(dereth_dat::ModernDat::Local, ""),
    Input::ac1(dereth_dat::ModernDat::HighRes, HIGH_RES),
    Input::ac2("cell_1.dat", ""),
    Input::ac2("portal.dat", ""),
    Input::ac2("local_English.dat", ""),
    Input::ac2("highres.dat", HIGH_RES),
];

/// The files of [`INPUTS`] that Asheron's Call's files `dats` and Asheron's Call 2's `ac2` don't
/// have, each said for the player: which file, whose, and where it comes from. Empty when the land
/// can be built from them.
#[must_use]
pub fn missing_inputs(dats: &Path, ac2: &Path) -> Vec<String> {
    INPUTS
        .iter()
        .filter(|i| !(if i.ac2 { ac2 } else { dats }).join(i.name).is_file())
        .map(|Input { ac2, name, what }| {
            let game = if *ac2 {
                "Asheron's Call 2"
            } else {
                "Asheron's Call"
            };
            format!(
                "Your {game} data files have no {name}{what}. Download them again in the \
                 Library, or add a folder that has it."
            )
        })
        .collect()
}

/// The tool's arguments that build the data set for the world `world` (its `world.toml`) from
/// Asheron's Call's files `dats` and Asheron's Call 2's `ac2` into the folder `out`, writing none
/// of the build's reports.
#[must_use]
pub fn build_args(world: &Path, dats: &Path, ac2: &Path, out: &Path) -> Vec<OsString> {
    vec![
        COMMAND.into(),
        "--reports".into(),
        "off".into(),
        "--world".into(),
        world.into(),
        "--dats".into(),
        dats.into(),
        "--ac2-dats".into(),
        ac2.into(),
        "--out".into(),
        out.into(),
    ]
}

/// The files of the data set's folder of data files that something reads, all a build keeps: the
/// two containers (the portal overlay holds the land's identity and its places, which Dereth's map
/// and Empyrean read); the world's rules, which Empyrean reads; the views behind character select,
/// which Dereth reads; and the names, environments and their looks Lyceum reads when it opens a
/// world over the set.
pub const KEPT: [&str; 8] = [
    "overlay_cell.dat",
    "overlay_portal.dat",
    "world.toml",
    "vista.toml",
    "dungeon-names.tsv",
    "ground-names.tsv",
    "environments.tsv",
    "looks.tsv",
];

/// Leave in the folder a build wrote, `staging`, only what the data set keeps: its folder of data
/// files `overlay` (inside it) holding [`KEPT`]' files, and [`MARKER`] beside it. Everything else
/// the build wrote, its reports among them, goes.
///
/// # Errors
/// A file or folder that won't be taken away, or a folder of data files outside `staging`.
pub fn keep_only_used(staging: &Path, overlay: &Path) -> Result<(), String> {
    let rel = overlay
        .strip_prefix(staging)
        .map_err(|_| format!("{} is not inside {}", overlay.display(), staging.display()))?;
    let drop = |p: &Path| -> Result<(), String> {
        let gone = if p.is_dir() {
            std::fs::remove_dir_all(p)
        } else {
            std::fs::remove_file(p)
        };
        gone.map_err(|e| format!("{}: {e}", p.display()))
    };
    let entries = |dir: &Path| -> Result<Vec<std::fs::DirEntry>, String> {
        std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .collect::<Result<_, _>>()
            .map_err(|e| format!("{}: {e}", dir.display()))
    };
    // Beside the folder of data files: the marker alone, and the folders on the way down to it.
    let mut dir = staging.to_path_buf();
    for next in rel.components() {
        for e in entries(&dir)? {
            let name = e.file_name();
            let keep = name == next.as_os_str() || (dir == staging && name == MARKER);
            if !keep {
                drop(&e.path())?;
            }
        }
        dir.push(next);
    }
    for e in entries(overlay)? {
        let name = e.file_name();
        let keep = e.path().is_file() && KEPT.iter().any(|k| name == *k);
        if !keep {
            drop(&e.path())?;
        }
    }
    Ok(())
}

/// The content digest and generation a build's `stats.txt` names, from its line `overlay content
/// <digest> is generation <n>`; `None` when it names none.
#[must_use]
pub fn content_of_stats(text: &str) -> Option<(String, u32)> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("overlay content ")?;
        let mut words = rest.split_whitespace();
        let digest = words.next()?;
        // A world's own numbering (`is generation <n>`), or a land named by format (`is land
        // <n>`), whose number stands in for its generation.
        let (Some("is"), Some("generation" | "land"), Some(n)) =
            (words.next(), words.next(), words.next())
        else {
            return None;
        };
        let n = n
            .trim_end_matches(|c: char| !c.is_ascii_digit())
            .parse()
            .ok()?;
        Some((digest.to_ascii_lowercase(), n))
    })
}

/// What a world file pins its land to under `[land]`, by key: its content digest
/// (`content_sha256`) and each of [`LAND_FILES`]' hashes it names, lower case. Empty when it pins
/// none or does not read.
#[must_use]
pub fn pins(world_toml: &str) -> std::collections::BTreeMap<String, String> {
    let table = world_toml.parse::<toml::Table>().unwrap_or_default();
    let Some(land) = table.get("land").and_then(toml::Value::as_table) else {
        return std::collections::BTreeMap::new();
    };
    std::iter::once("content_sha256")
        .chain(LAND_FILES.iter().map(|(_, key)| *key))
        .filter_map(|key| {
            let pin = land.get(key)?.as_str()?;
            Some((key.to_owned(), pin.to_ascii_lowercase()))
        })
        .collect()
}

/// What the data set on this computer was built from, kept in the launcher's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Built {
    /// The folder holding its data files, which Lyceum, Empyrean and Dereth are given.
    pub overlay: PathBuf,
    /// The content it holds, by its digest, and that content's generation.
    pub content: String,
    pub generation: u32,
    /// The SHA-256 of each of [`LAND_FILES`] it holds, by the `[land]` key that pins it, taken as
    /// it was built.
    #[serde(default)]
    pub files: std::collections::BTreeMap<String, String>,
    /// The converter's version, as it said it, for the page.
    #[serde(default)]
    pub converter: String,
    /// The content the converter that built it is pinned to make ([`pinned_of`]); empty when it
    /// said none.
    #[serde(default)]
    pub pinned: String,
    /// The steps its build took, which the next build's progress is measured against.
    #[serde(default)]
    pub steps: usize,
    /// What land it is, as its overlay says ([`Land::of`]), for a world that names its land by
    /// format and recipe; `None` for one that pins its exact content.
    #[serde(default)]
    pub land: Option<Land>,
}

/// What a land built for a world of format 2 is, as its overlay folder says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Land {
    pub format: u32,
    pub revision: u32,
    pub recipe: String,
    pub land: u32,
    pub world: String,
}

impl Land {
    /// The land a built land's overlay folder `overlay` says it is
    /// (`dereth_pack::land::BuiltLand::read`), if it says.
    #[must_use]
    pub fn of(overlay: &Path) -> Option<Self> {
        let b = dereth_pack::land::BuiltLand::read(overlay).ok().flatten()?;
        Some(Self {
            format: b.format,
            revision: b.revision,
            recipe: b.recipe,
            land: b.land,
            world: b.world,
        })
    }
}

impl Built {
    /// Whether the set is a land the world `world` (its `world.toml`) can be served on: for a
    /// world that names its land by format and recipe, a land of that format made from that recipe,
    /// whatever converter made it; for one that pins its exact content, that content
    /// ([`Self::is_land_of`]).
    #[must_use]
    pub fn serves(&self, world: &Path) -> bool {
        match dereth_pack::land::read(world) {
            Ok(Some(w)) if w.by_format() => self.land.as_ref().is_some_and(|l| {
                w.land_format == Some(l.format) && l.recipe.eq_ignore_ascii_case(&w.recipe_hex())
            }),
            _ => std::fs::read_to_string(world).is_ok_and(|text| self.is_land_of(&text)),
        }
    }

    /// Whether the set is to be built again for the world `world`: it isn't a land the world can be
    /// served on; or, for a world that names its land by format, this launcher's converter (`tool`,
    /// when known) makes other land of that format than the one that made it, so building again
    /// brings the land up to it and to the servers that run it, and a server's land this
    /// converter makes is never sent whole. Other land is a later revision, or the same revision
    /// pinned to make other content (a converter that says no pin is judged by its revision
    /// alone, and a set whose converter said none is built again by one that says one).
    #[must_use]
    pub fn wants_building(&self, world: &Path, tool: Option<&ToolLand>) -> bool {
        let pins_anything = std::fs::read_to_string(world)
            .is_ok_and(|text| !pins(&text).is_empty())
            || dereth_pack::land::read(world)
                .ok()
                .flatten()
                .is_some_and(|w| w.by_format());
        if !pins_anything {
            return false;
        }
        if !self.serves(world) {
            return true;
        }
        match (&self.land, tool) {
            (Some(l), Some(t)) if t.format == l.format => {
                t.revision > l.revision
                    || (t.revision == l.revision
                        && t.pinned
                            .as_deref()
                            .is_some_and(|p| !p.eq_ignore_ascii_case(&self.pinned)))
            }
            _ => false,
        }
    }

    /// Whether the set is the land `world_toml` pins: the world pins one, and each pin it names,
    /// the content digest and the files' hashes, is the set's. Then it is that world's land, and
    /// current; a world that pins a land the set is not wants it built again.
    #[must_use]
    pub fn is_land_of(&self, world_toml: &str) -> bool {
        let pins = pins(world_toml);
        !pins.is_empty()
            && pins.iter().all(|(key, pin)| {
                let held = if key == "content_sha256" {
                    Some(&self.content)
                } else {
                    self.files.get(key)
                };
                held.is_some_and(|h| h.eq_ignore_ascii_case(pin))
            })
    }
}

/// Where the data files a build said it wrote in `said` (the folder it built in, `staging`) are
/// once that folder has become the data set's folder `set`; `None` when it named a folder outside
/// the one it was given.
#[must_use]
pub fn placed(said: &Path, staging: &Path, set: &Path) -> Option<PathBuf> {
    let rel = said.strip_prefix(staging).ok()?;
    Some(if rel.as_os_str().is_empty() {
        set.to_path_buf()
    } else {
        set.join(rel)
    })
}

/// The build's `stats.txt`: in the folder of data files it wrote, `overlay`, or in a folder above
/// it no higher than the folder it built in, `staging`.
#[must_use]
pub fn stats_file(overlay: &Path, staging: &Path) -> Option<PathBuf> {
    overlay
        .ancestors()
        .take_while(|a| a.starts_with(staging))
        .map(|a| a.join(STATS))
        .find(|f| f.is_file())
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the launcher's half of building the New Dereth data set)
    use super::*;

    /// A host is asked to build the set again once for each later revision of the set's own land
    /// format the converter makes: not for the same or an older one, another format, a set that
    /// pins its exact content, or a revision it answered Later to; a newer revision after Later
    /// asks again.
    #[test]
    fn a_host_is_asked_once_for_each_later_land_revision_of_its_sets_format() {
        let built = |land: Option<(u32, u32)>| Built {
            overlay: PathBuf::from("set"),
            content: "c".into(),
            generation: 4004,
            files: std::collections::BTreeMap::new(),
            converter: String::new(),
            pinned: String::new(),
            steps: 0,
            land: land.map(|(format, revision)| Land {
                format,
                revision,
                recipe: "r".into(),
                land: 4004,
                world: "w".into(),
            }),
        };
        let tool = |format, revision| ToolLand {
            format,
            revision,
            pinned: None,
        };
        let set = built(Some((1, 4)));
        assert_eq!(rebuild_offer(Some(&set), Some(&tool(1, 5)), None), Some(5));
        assert_eq!(rebuild_offer(Some(&set), Some(&tool(1, 4)), None), None);
        assert_eq!(rebuild_offer(Some(&set), Some(&tool(1, 3)), None), None);
        assert_eq!(rebuild_offer(Some(&set), Some(&tool(2, 9)), None), None);
        assert_eq!(
            rebuild_offer(Some(&built(None)), Some(&tool(1, 5)), None),
            None
        );
        assert_eq!(rebuild_offer(None, Some(&tool(1, 5)), None), None);
        assert_eq!(rebuild_offer(Some(&set), None, None), None);
        // Later puts that revision off; the next one asks again.
        assert_eq!(rebuild_offer(Some(&set), Some(&tool(1, 5)), Some(5)), None);
        assert_eq!(
            rebuild_offer(Some(&set), Some(&tool(1, 6)), Some(5)),
            Some(6)
        );
    }

    /// A Dereth release whose notes name a later land revision of the converter's format, or a
    /// later format, makes a newer land than the converter here; the same or older, or notes
    /// without the line, do not.
    #[test]
    fn a_dereth_release_naming_a_later_land_is_a_newer_land_than_the_converters() {
        let notes = |line: &str| {
            format!("## Highlights\n\n- Faster.\n\n**Full changes:** https://x\n\n{line}\n")
        };
        assert_eq!(
            release_land(&notes("New Dereth land revision 5 (land format 1).")),
            Some((1, 5))
        );
        let tool = ToolLand {
            format: 1,
            revision: 4,
            pinned: None,
        };
        let newer = |line: &str| newer_land(&tool, &notes(line));
        assert_eq!(
            newer("New Dereth land revision 5 (land format 1)."),
            Some(5)
        );
        assert_eq!(
            newer("New Dereth land revision 1 (land format 2)."),
            Some(1)
        );
        assert_eq!(newer("New Dereth land revision 4 (land format 1)."), None);
        assert_eq!(newer("New Dereth land revision 3 (land format 1)."), None);
        assert_eq!(newer("New Dereth land revision 9 (land format 0)."), None);
        assert_eq!(newer("Nothing about the land."), None);
        assert_eq!(
            newer("New Dereth land revision five (land format 1)."),
            None
        );
    }

    /// Every file the tool reads is looked for in its own game's files, and each one missing is
    /// named with its game and where to get it: the high-resolution textures as well.
    #[test]
    fn each_land_input_a_games_files_lack_is_named_with_where_it_comes_from() {
        let dir = std::env::temp_dir().join(format!("newdereth-inputs-{}", std::process::id()));
        let (dats, ac2) = (dir.join("ac1"), dir.join("ac2"));
        for i in INPUTS {
            let at = if i.ac2 { &ac2 } else { &dats };
            std::fs::create_dir_all(at).unwrap();
            std::fs::write(at.join(i.name), b"x").unwrap();
        }
        assert!(missing_inputs(&dats, &ac2).is_empty());
        std::fs::remove_file(dereth_dat::ModernDat::HighRes.in_dir(&dats)).unwrap();
        std::fs::remove_file(ac2.join(INPUTS[7].name)).unwrap();
        assert_eq!(
            missing_inputs(&dats, &ac2),
            [
                "Your Asheron's Call data files have no client_highres.dat, the high-resolution \
                 textures. Download them again in the Library, or add a folder that has it.",
                "Your Asheron's Call 2 data files have no highres.dat, the high-resolution \
                 textures. Download them again in the Library, or add a folder that has it."
            ]
        );
        // Each game's files are looked for in its own folder only.
        assert_eq!(missing_inputs(&ac2, &dats).len(), 8);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_build_is_asked_for_the_world_both_games_files_and_its_folder() {
        let args = build_args(
            Path::new("w/world.toml"),
            Path::new("ac1"),
            Path::new("ac2"),
            Path::new("out"),
        );
        assert_eq!(
            args,
            [
                "newdereth-world",
                "--reports",
                "off",
                "--world",
                "w/world.toml",
                "--dats",
                "ac1",
                "--ac2-dats",
                "ac2",
                "--out",
                "out"
            ]
            .map(OsString::from)
        );
    }

    #[test]
    fn each_known_step_has_plain_words_and_an_unknown_one_still_reads() {
        assert_eq!(step_words("inputs"), "Reading the files");
        assert_eq!(step_words("verifying"), "Checking");
        assert_eq!(step_words("dungeons 3 of 472"), "Dungeons");
        assert_eq!(step_words("lighting"), "Building");
        assert_eq!(STEPS.len(), 13);
        assert_eq!(step_words(""), "Building");
    }

    #[test]
    fn the_stats_name_the_content_and_its_generation() {
        let stats = "sky: AC1's (--sky ac1)\n\
            overlay content 5A4620CB00 is generation 4 (generations.tsv): iterations 1..=4 over the cell file\n\
            overlay containers:\n";
        assert_eq!(content_of_stats(stats), Some(("5a4620cb00".into(), 4)));
        assert_eq!(content_of_stats("overlay content abc is new\n"), None);
        assert_eq!(content_of_stats("nothing here\n"), None);
    }

    /// A build refused for the world's pinning another land is said plainly: the world's land
    /// generation, what to do, and no digest or flag.
    #[test]
    fn a_refused_land_is_said_as_what_to_do() {
        let r = LandRefusal::of("refused land 6 47ced4bf5 -").expect("a refusal");
        assert_eq!(
            r,
            LandRefusal {
                world: 6,
                converter: Some("47ced4bf5".into()),
                this: None
            }
        );
        assert_eq!(
            r.words(),
            "The New Dereth world on this computer is at land generation 6, made with a different converter (dereth 47ced4bf5) than this launcher's. Update the New Dereth world to a newer land generation, or build with the converter the world names."
        );
        let newer = LandRefusal::of("refused land 6 - 10").unwrap();
        assert_eq!(
            newer.words(),
            "This launcher builds New Dereth's land generation 10, newer than the New Dereth world on this computer, which is at generation 6. Update the New Dereth world to generation 10, or build with the converter the world names."
        );
        assert!(LandRefusal::of("refused land 10 - 6")
            .unwrap()
            .words()
            .contains("Update the launcher"));
        for other in [
            "converter abc",
            "refused land x - -",
            "refused land 6 - - more",
            "step land",
        ] {
            assert_eq!(LandRefusal::of(other), None, "{other}");
        }
    }

    #[test]
    fn the_converter_says_its_version_first() {
        assert_eq!(
            converter_of("converter 0123456789abcdef").as_deref(),
            Some("0123456789abcdef")
        );
        assert_eq!(converter_of("step inputs"), None);
        assert_eq!(converter_of("converter "), None);
    }

    #[test]
    fn a_world_pins_its_land_by_its_content_and_its_files() {
        let world = "lineage = []\n[land]\ncontent_sha256 = \"5A4620CB00\"\n\
            cell_overlay_sha256 = \"CE11AB\"\nledger = \"land/g.tsv\"\n";
        let p = pins(world);
        assert_eq!(
            p.get("content_sha256").map(String::as_str),
            Some("5a4620cb00")
        );
        assert_eq!(
            p.get("cell_overlay_sha256").map(String::as_str),
            Some("ce11ab")
        );
        assert_eq!(p.len(), 2, "the ledger is no pin");
        assert!(pins("lineage = []\n").is_empty());
        assert!(pins("not toml [").is_empty());
    }

    #[test]
    fn a_set_is_the_worlds_land_only_while_every_pin_is_its() {
        let files = LAND_FILES
            .iter()
            .map(|(_, key)| ((*key).to_owned(), format!("{key}-hash")))
            .collect();
        let built = Built {
            overlay: PathBuf::from("set/overlay"),
            content: "aa".into(),
            generation: 4,
            files,
            converter: "0123456789abcdef".into(),
            pinned: String::new(),
            steps: 13,
            land: None,
        };
        let world = |content: &str, cell: &str| {
            format!(
                "[land]\ncontent_sha256 = '{content}'\ncell_overlay_sha256 = '{cell}'\n\
                 portal_overlay_sha256 = 'portal_overlay_sha256-hash'\n\
                 places_sha256 = 'places_sha256-hash'\nrules_sha256 = 'rules_sha256-hash'\n"
            )
        };
        assert!(built.is_land_of(&world("AA", "cell_overlay_sha256-hash")));
        assert!(
            !built.is_land_of(&world("bb", "cell_overlay_sha256-hash")),
            "other content"
        );
        assert!(
            !built.is_land_of(&world("aa", "other")),
            "another cell file"
        );
        assert!(
            built.is_land_of("[land]\ncontent_sha256 = 'aa'\n"),
            "the pins it names"
        );
        assert!(!built.is_land_of("lineage = []\n"), "no land pinned");
        let unhashed = Built {
            files: std::collections::BTreeMap::new(),
            ..built
        };
        assert!(!unhashed.is_land_of(&world("aa", "cell_overlay_sha256-hash")));
    }

    /// A world of format 2 asks for a land by format and recipe: a set of that format made from
    /// that recipe serves it, whatever converter made it; a newer revision of the launcher's
    /// converter asks for it to be built again, as does another format or recipe.
    #[test]
    fn a_set_serves_a_format_2_world_of_its_format_and_recipe_and_a_newer_converter_rebuilds_it() {
        let dir =
            std::env::temp_dir().join(format!("dereth-newdereth-format-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let world = dir.join("world.toml");
        std::fs::write(
            &world,
            "format_version = 2\nkey = 'w'\n[land]\nland_format = 1\nrecipes = 'r.tsv'\nconverter_args = ['--sky', 'ac2']\n",
        )
        .expect("writes");
        let asked = dereth_pack::land::read(&world)
            .expect("reads")
            .expect("a land");
        let built = Built {
            overlay: dir.join("overlay"),
            content: "aa".into(),
            generation: 1001,
            files: std::collections::BTreeMap::new(),
            converter: String::new(),
            pinned: "c0".into(),
            steps: 13,
            land: Some(Land {
                format: 1,
                revision: 1,
                recipe: asked.recipe_hex(),
                land: 1001,
                world: "w land 1001".into(),
            }),
        };
        let tool = |revision| ToolLand {
            format: 1,
            revision,
            pinned: Some("c0".into()),
        };
        assert!(built.serves(&world));
        assert!(!built.wants_building(&world, Some(&tool(1))));
        assert!(!built.wants_building(&world, None));
        assert!(
            built.wants_building(&world, Some(&tool(2))),
            "a later revision of the converter"
        );
        let other_format = Built {
            land: built.land.clone().map(|l| Land { format: 2, ..l }),
            ..built.clone()
        };
        assert!(!other_format.serves(&world) && other_format.wants_building(&world, None));
        let exact = Built {
            land: None,
            ..built.clone()
        };
        assert!(
            !exact.serves(&world),
            "a set built for exact pins says no land"
        );
        std::fs::write(
            &world,
            "format_version = 2\nkey = 'w'\n[land]\nland_format = 1\nrecipes = 'r.tsv'\nconverter_args = ['--sky', 'ac1']\n",
        )
        .expect("writes");
        assert!(!built.serves(&world), "another recipe");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A format 2 world's land, built by a converter of revision 1 pinned to make `pinned`.
    fn built_at_revision_1(dir: &Path, pinned: &str) -> (PathBuf, Built) {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).expect("a folder");
        let world = dir.join("world.toml");
        std::fs::write(
            &world,
            "format_version = 2\nkey = 'w'\n[land]\nland_format = 1\nrecipes = 'r.tsv'\n",
        )
        .expect("writes");
        let asked = dereth_pack::land::read(&world)
            .expect("reads")
            .expect("a land");
        let built = Built {
            overlay: dir.join("overlay"),
            content: "aa".into(),
            generation: 1001,
            files: std::collections::BTreeMap::new(),
            converter: "0123456789abcdef".into(),
            pinned: pinned.into(),
            steps: 13,
            land: Some(Land {
                format: 1,
                revision: 1,
                recipe: asked.recipe_hex(),
                land: 1001,
                world: "w land 1001 aaaaaaaaaaaaaaaa".into(),
            }),
        };
        (world, built)
    }

    /// The launcher's converter, of land format 1, at `revision`, pinned to make `pinned`.
    fn tool(revision: u32, pinned: Option<&str>) -> ToolLand {
        ToolLand {
            format: 1,
            revision,
            pinned: pinned.map(str::to_owned),
        }
    }

    /// A converter of the set's revision pinned to make other content (re-pinned, its revision
    /// left) makes other land than the set holds: the set is built again here, so a server's land
    /// this converter makes is seeded from it, not sent whole.
    #[test]
    fn a_converter_of_the_same_revision_making_other_content_builds_the_land_again() {
        let dir =
            std::env::temp_dir().join(format!("dereth-newdereth-repin-{}", std::process::id()));
        let (world, built) = built_at_revision_1(&dir, "c0");
        let repinned = built.wants_building(&world, Some(&tool(1, Some("D1"))));
        let unpinned = Built {
            pinned: String::new(),
            ..built.clone()
        };
        let said_none = unpinned.wants_building(&world, Some(&tool(1, Some("c0"))));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(repinned, "the same revision, other content: built again");
        assert!(
            said_none,
            "a set whose converter said no pin can't be told to be this converter's: built again"
        );
    }

    /// A converter that makes the content the set holds, or can't tell, leaves it: a server whose
    /// land is other content than this converter makes sends it whole, as building can't make it.
    #[test]
    fn a_converter_making_the_content_the_set_holds_leaves_it_and_one_that_cant_make_new_content_too(
    ) {
        let dir =
            std::env::temp_dir().join(format!("dereth-newdereth-same-{}", std::process::id()));
        let (world, built) = built_at_revision_1(&dir, "c0");
        let same = built.wants_building(&world, Some(&tool(1, Some("C0"))));
        let no_pin = built.wants_building(&world, Some(&tool(1, None)));
        let older = built.wants_building(
            &world,
            Some(&ToolLand {
                revision: 0,
                ..tool(1, Some("d1"))
            }),
        );
        let other_format = built.wants_building(
            &world,
            Some(&ToolLand {
                format: 2,
                ..tool(1, Some("d1"))
            }),
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!same, "the same pin, whatever its case: the content held");
        assert!(
            !no_pin,
            "a converter that says no pin: judged by its revision"
        );
        assert!(!older, "an earlier revision: left as it is");
        assert!(!other_format, "another land format: left as it is");
    }

    /// A later revision builds the land again whatever its pin, as before pins were said.
    #[test]
    fn a_converter_of_a_later_revision_builds_the_land_again_whatever_its_pin() {
        let dir =
            std::env::temp_dir().join(format!("dereth-newdereth-later-{}", std::process::id()));
        let (world, built) = built_at_revision_1(&dir, "c0");
        let same_pin = built.wants_building(&world, Some(&tool(2, Some("c0"))));
        let no_pin = built.wants_building(&world, Some(&tool(2, None)));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(same_pin && no_pin);
    }

    /// The converter says its pin beside its land format and revision; the launcher reads both from
    /// what it says with `--version`, and a converter that says no pin still says its land.
    #[test]
    fn a_converter_says_the_content_it_is_pinned_to_make_beside_its_land() {
        assert_eq!(
            pinned_of("pinned content C316DE16"),
            Some("c316de16".into())
        );
        for other in [
            "pinned content ",
            "pinned content c3 16",
            "pinned content xyz",
            "land format 1 revision 4",
        ] {
            assert_eq!(pinned_of(other), None, "{other}");
        }
        assert_eq!(
            ToolLand::read("converter 0123\nland format 1 revision 4\npinned content AB12\n"),
            Some(tool(4, Some("ab12")))
        );
        assert_eq!(
            ToolLand::read("converter 0123\nland format 1 revision 4\n"),
            Some(tool(4, None))
        );
        assert_eq!(
            ToolLand::read("converter 0123\npinned content ab12\n"),
            None
        );
    }

    #[test]
    fn a_converter_says_its_land_format_and_a_refusal_for_another_names_the_side_to_update() {
        assert_eq!(land_of("land format 1 revision 7"), Some((1, 7)));
        assert_eq!(land_of("land format 1"), None);
        assert_eq!(land_of("converter abc"), None);
        let r = FormatRefusal::of("refused format 3 2").expect("reads");
        assert_eq!(
            r,
            FormatRefusal {
                world: 3,
                converter: 2
            }
        );
        assert!(r.words().contains("Update Dereth"));
        let r = FormatRefusal::of("refused format 1 2").expect("reads");
        assert!(r.words().contains("once New Dereth has a newer release"));
        assert_eq!(FormatRefusal::of("refused land 4 - -"), None);
        assert_eq!(
            content_of_stats("overlay content ABC is land 1001 (land format 1)\n"),
            Some(("abc".into(), 1001))
        );
    }

    #[test]
    fn the_folder_a_build_wrote_is_found_again_in_the_sets_place() {
        let staging = Path::new("lib/.newdereth-building");
        let set = Path::new("lib/newdereth");
        assert_eq!(
            placed(&staging.join("overlay"), staging, set),
            Some(set.join("overlay"))
        );
        assert_eq!(placed(staging, staging, set), Some(set.to_path_buf()));
        assert_eq!(placed(Path::new("elsewhere/overlay"), staging, set), None);
    }

    #[test]
    fn a_data_set_is_known_by_its_marker_beside_its_data_files() {
        let dir = std::env::temp_dir().join(format!("dereth-newdereth-set-{}", std::process::id()));
        let overlay = dir.join("overlay");
        std::fs::create_dir_all(&overlay).expect("a folder");
        let before = is_data_set(&overlay);
        std::fs::write(dir.join(MARKER), "{}").expect("writes");
        let after = is_data_set(&overlay);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!before && after);
    }

    #[test]
    fn the_stats_are_found_beside_the_data_files_or_in_them() {
        let dir = std::env::temp_dir().join(format!("dereth-newdereth-{}", std::process::id()));
        let overlay = dir.join("overlay");
        std::fs::create_dir_all(&overlay).expect("a folder");
        let none = stats_file(&overlay, &dir);
        std::fs::write(dir.join(STATS), "beside").expect("writes");
        let beside = stats_file(&overlay, &dir);
        std::fs::write(overlay.join(STATS), "in").expect("writes");
        let inside = stats_file(&overlay, &dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(none, None);
        assert_eq!(beside, Some(dir.join(STATS)));
        assert_eq!(inside, Some(overlay.join(STATS)));
    }
}
