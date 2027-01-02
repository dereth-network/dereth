//! ACE's world, as it goes into the pack, beside the ACE-World release it started from.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use empyrean_common::world_release::{self, WorldLine, PATCHES, SIXTEEN_PY};
use empyrean_content::import::check::{self, TableDiff};
use empyrean_content::import::{self, Allow, Imported};
use empyrean_content::models::world::LandblockInstance;
use empyrean_content::pack::{Pack, TableId};
use empyrean_content::records::WeenieIndex;
use empyrean_content::PackContent;
use empyrean_entity::enums::WeenieType;
use empyrean_entity::position::Position;
use empyrean_world::entity::position_extensions::get_map_coord_str;

use crate::fetch::{self, Version};
use crate::steps::{Download, Steps};

/// A world read into its pack.
pub struct World {
    pub content: PackContent,
    pub imported: Imported,
    /// The ACE-World release it says it is.
    pub release: Option<Release>,
    /// Where a house has no spot its guests are put out to, by the house's weenie.
    pub without_boot_spot: BTreeMap<u32, String>,
}

/// One of ACE-World's releases.
pub struct Release {
    line: &'static WorldLine,
    /// As the world has it: a tag such as `v0.9.296`, or what its operator put there.
    pub says: String,
}

impl Release {
    pub fn name(&self) -> String {
        let world = if self.line.id == SIXTEEN_PY.id {
            "ACE-World-16PY"
        } else {
            "ACE-World"
        };
        format!("{world} {}", self.says)
    }
}

/// The records of a world that aren't its release's.
pub struct Changes {
    pub count: u64,
    /// Each of them, a line each.
    pub listed: String,
    /// The houses of the release itself that have no boot spot.
    pub without_boot_spot: BTreeMap<u32, String>,
}

/// What may be in a world's dump and isn't ACE's. It is reported, and no reason to stop.
const ALLOW: Allow = Allow {
    skipped_statements: true,
    unknown_tables: true,
    unknown_columns: true,
};

/// Opens `file`, telling `at` how far it is read.
pub fn open<'a>(file: &Path, at: Download<'a>) -> Result<impl Read + 'a, String> {
    let why = |e: std::io::Error| format!("{}: {e}", file.display());
    let inner = File::open(file).map_err(why)?;
    let total = inner.metadata().map_err(why)?.len();
    at.at(0, Some(total));
    Ok(Counted {
        inner,
        done: 0,
        total,
        at,
    })
}

struct Counted<'a> {
    inner: File,
    done: u64,
    total: u64,
    at: Download<'a>,
}

impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.done += n as u64;
        self.at.at(self.done.min(self.total), Some(self.total));
        Ok(n)
    }
}

/// Whether `file` ends as a dump program ends one it finished.
pub fn is_whole(file: &Path) -> Result<bool, String> {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut f = File::open(file)?;
        let len = f.metadata()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(256)))?;
        let mut end = Vec::new();
        f.read_to_end(&mut end)?;
        Ok(end)
    };
    let end = read().map_err(|e| format!("{}: {e}", file.display()))?;
    let mark = b"-- Dump completed";
    Ok(end
        .windows(mark.len())
        .any(|w| w.eq_ignore_ascii_case(mark)))
}

/// Reads the world of `dump` into a new pack at `pack`.
pub fn read(dump: &Path, pack: &Path, steps: &Steps) -> Result<World, String> {
    let why = |e: &dyn std::fmt::Display| format!("{}: {e}", dump.display());
    let (bytes, imported) =
        import::import(open(dump, steps.reading("reading-world"))?).map_err(|e| why(&e))?;
    imported.verify(ALLOW).map_err(|e| why(&e))?;
    import::write_pack_and_report(&bytes, &imported, pack, None).map_err(|e| why(&e))?;
    drop(bytes);
    let content = PackContent::open(pack).map_err(|e| why(&e))?;
    let release = content.get_version().and_then(|v| {
        let said = |s: Option<String>| s.filter(|s| !s.trim().is_empty());
        let of = |line, says| Release { line, says };
        said(v.patch_version)
            .map(|s| of(&PATCHES, s))
            .or_else(|| said(v.base_version).map(|s| of(&SIXTEEN_PY, s)))
    });
    Ok(World {
        without_boot_spot: without_boot_spot(content.base().pack())?,
        content,
        imported,
        release,
    })
}

/// Where untouched releases come from.
pub struct Releases<'a> {
    /// The folder they are kept in, when it isn't the usual one.
    pub folder: Option<&'a Path>,
    /// None may be downloaded.
    pub offline: bool,
}

/// What of `world`, whose pack is at `pack`, isn't as its release has it; or why that can't be said.
pub fn changes(
    world: &World,
    pack: &Path,
    from: &Releases<'_>,
    steps: &Steps,
) -> Result<Changes, String> {
    let release = (world.release.as_ref()).ok_or("it doesn't say which ACE-World it is")?;
    let tag = world_release::parse_tag(&release.says)
        .ok_or_else(|| format!("{:?} is no release of ACE-World", release.says))?;
    let dump = untouched(release.line, tag, from, steps)?;
    let why = |e: &dyn std::fmt::Display| e.to_string();
    let (bytes, _) =
        import::import(open(&dump, steps.reading("reading-release"))?).map_err(|e| why(&e))?;
    steps.begin("comparing");
    let old = Pack::from_bytes(bytes).map_err(|e| why(&e))?;
    let new = Pack::open(pack).map_err(|e| why(&e))?;
    let mut diffs = check::diff(&old, &new).map_err(|e| why(&e))?;
    // One is made from the weenies, and the other says which release it is.
    diffs.retain(|d| ![TableId::WEENIE_INDEX.0, TableId::VERSION.0].contains(&d.id));
    let count = |d: &TableDiff| d.added.len() + d.changed.len() + d.removed.len();
    Ok(Changes {
        without_boot_spot: without_boot_spot(&old)?,
        count: diffs.iter().map(count).sum::<usize>() as u64,
        listed: if diffs.is_empty() {
            String::new()
        } else {
            check::render(&diffs, &old, &new)
        },
    })
}

/// The dump of a release as it was published: the one that is here, or a download.
fn untouched(
    world: &'static WorldLine,
    tag: String,
    from: &Releases<'_>,
    steps: &Steps,
) -> Result<PathBuf, String> {
    let here = match from.folder {
        Some(folder) => Some(folder.join(world.sql_name(&tag))).filter(|p| p.is_file()),
        None => world.cached_sql(&tag),
    };
    if let Some(here) = here {
        return Ok(here);
    }
    if from.offline {
        return Err(format!("ACE-World {tag} isn't on this computer"));
    }
    let name = format!("ACE-World {tag}");
    let download = steps.download(&name);
    let asked = fetch::Options {
        world,
        version: Version::Tag(tag),
        dir: from.folder.map(Path::to_owned),
        pack: None,
    };
    let got = fetch::fetch_telling(&asked, &mut |done, total| download.at(done, total));
    got.map_err(|e| format!("{name} couldn't be downloaded: {e}"))
}

/// Each kind of house that is placed without a spot its guests are put out to, and where it is.
fn without_boot_spot(pack: &Pack) -> Result<BTreeMap<u32, String>, String> {
    let why = |e: &dyn std::fmt::Display| e.to_string();
    let mut of_type = BTreeMap::new();
    for class in pack.keys(TableId::WEENIE_INDEX) {
        let weenie = pack.get::<WeenieIndex>(TableId::WEENIE_INDEX, class);
        if let Some(weenie) = weenie.map_err(|e| why(&e))? {
            let class = u32::try_from(class).map_err(|e| why(&e))?;
            of_type.insert(class, weenie.r#type.cast_unsigned());
        }
    }
    let mut spots = BTreeSet::new();
    let mut houses = Vec::new();
    let mut with_land = BTreeSet::new();
    for block in pack.keys(TableId::LANDBLOCK_INSTANCE) {
        let here = pack.get::<Vec<LandblockInstance>>(TableId::LANDBLOCK_INSTANCE, block);
        for i in here.map_err(|e| why(&e))?.unwrap_or_default() {
            if (1..=0x40).contains(&(i.obj_cell_id & 0xFFFF)) {
                with_land.insert(i.obj_cell_id >> 16);
            }
            match of_type.get(&i.weenie_class_id) {
                Some(t) if *t == WeenieType::BootSpot.0 => {
                    spots.insert(i.guid);
                }
                Some(t) if *t == WeenieType::House.0 => houses.push(i),
                _ => {}
            }
        }
    }
    let has_spot = |i: &LandblockInstance| {
        let mut linked = i.landblock_instance_link.iter();
        linked.any(|l| spots.contains(&l.child_guid))
    };
    // A house can be of several parts, such as its rooms below. One spot does for all of them.
    let with: BTreeSet<u32> = (houses.iter().filter(|i| has_spot(i)))
        .map(|i| i.weenie_class_id)
        .collect();
    let mut found = BTreeMap::new();
    for i in houses {
        if !with.contains(&i.weenie_class_id) {
            found
                .entry(i.weenie_class_id)
                .or_insert_with(|| at(&i, &with_land));
        }
    }
    Ok(found)
}

/// Where `i` is, as a player would say it, or its cell where there are no coordinates: in a dungeon,
/// which is a block with nothing on its land.
fn at(i: &LandblockInstance, with_land: &BTreeSet<u32>) -> String {
    let (x, y, z) = (i.origin_x, i.origin_y, i.origin_z);
    let block = i.obj_cell_id >> 16;
    let cell = if with_land.contains(&block) {
        block << 16 | 1
    } else {
        i.obj_cell_id
    };
    let at = Position::from_components(cell, x, y, z, 0.0, 0.0, 0.0, 1.0, false);
    get_map_coord_str(&at).unwrap_or_else(|| format!("0x{:08X}", i.obj_cell_id))
}
