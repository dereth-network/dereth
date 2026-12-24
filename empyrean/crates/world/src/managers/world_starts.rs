//! Not ACE (V570, V596): the creation table a world with its own starting areas serves its
//! clients, the tables its own table rows make, and the AC1 dungeons a world places things in
//! that its land took off.
//!
//! A world with its own starting areas (its points of interest `Start: <area>`) lists them in the
//! creation table its clients see, one starter area each at its point, so the area a player picks
//! is one the server starts them at: by its name where the world starts characters from its
//! points, and at the table's own location where it starts them from the table. Its data overlay
//! holds the table its land was built with; the world's own is made here, from that table (with
//! the world's own creation rows applied, below) and the world's points, when the server starts
//! ([`CharGen::with_world_starts`], the one writer of it, which `lyceum publish` writes too), and laid over the overlay in a folder of the host's own ([`SERVED`]) as
//! the overlay's next iteration, which the server then reads and patches into its clients: a
//! client that holds the overlay is sent the table alone. A world whose overlay already holds the
//! table it would make serves the overlay as it is.
//!
//! A converted land takes AC1's dungeons off with the rest of AC1's cells, and a world built over
//! it brings back the ones it uses (its `add-dungeon` edits), which only a world builder's publish
//! writes into an overlay. So the server lays them itself, in the same folder ([`dungeon_records`]):
//! every AC1 dungeon block in which the world places something, whose cells the land no longer
//! holds and the base files do, the block's cells and its landblock information as the base files
//! have them. A client that holds the land is sent those cells with the table, and nothing else.
//!
//! Not ACE (V596): a world whose packs change the game's tables carries its rows in its pack, and
//! only a world builder's publish writes the tables they make into an overlay. So the server makes
//! them, in the same folder, each the land's own table with the world's rows applied over it in the
//! order its layers write them, as a world builder compiles it:
//! - the skill table (`[[skill]]` rows, [`served_skills`], `dereth_assets::skill_rows`), the
//!   experience table (`[[experience]]` and `[[level]]` rows, [`served_xp`],
//!   `dereth_assets::xp_rows`) and the spell table (`[[spell]]` rows, [`served_spells`],
//!   `dereth_assets::spell_rows`), which the server plays by too (a world's rules' level cap,
//!   `max_level`, still caps the curve when it is lower);
//! - the creature types' names (`[[creature-type]]` rows, [`served_creature_types`],
//!   `dereth_assets::creature_type_rows`), which only the client reads;
//! - the contracts (`[[contract]]` rows, which the Journal shows a quest by, [`served_contracts`],
//!   `dereth_assets::contract_rows`), so a character's tracker for one of the world's own
//!   contracts is sent;
//! - the creation table (`[[starter-area]]`, `[[heritage]]`, `[[heritage-skill]]` and
//!   `[[heritage-template]]` rows, [`served_creation`], `dereth_assets::creation_rows`, naming
//!   skills by the served skill table), with the world's own starting areas laid over it; the
//!   server makes characters by it too.
//!
//! A client that holds the land is sent the tables with the rest.
//!
//! The world keeps where it lays them ([`ServedLayer`]), and a world builder's reload of the
//! overlay (`reload-dat-overlay`) lays them again over the overlay read then ([`reopen_served`]),
//! through the same [`served_overlay`] as start, in a folder of its own beside the one start wrote.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_assets::world::LandblockInfo;
use dereth_assets::Decode as _;
use dereth_dat::overlay::OverlayDir;

use dereth_assets::contract_rows::{ContractRow, CONTRACT_TABLE as CONTRACTS};
use dereth_assets::creation_rows::CreationRow;
use dereth_assets::creature_type_rows::{CreatureTypeRow, CREATURE_TYPES};
use dereth_assets::region::Region;
use dereth_assets::skill_rows::{SkillRow, SKILL_TABLE as SKILLS};
use dereth_assets::spell_rows::{SpellRow, SPELL_TABLE as SPELLS};
use dereth_assets::tables::{CharGen, ContractTable, EnumMapper, SkillTable, SpellTable, XpTable};
use dereth_assets::world::CellLandblock;
use dereth_assets::xp_rows::{XpRow, XP_TABLE as XP};
use dereth_dat::locate::ModernDat;
use dereth_dat::revise::{lay_over_folder, Laid};
use dereth_dat::DatFile;
use dereth_primitives::{CellId, DataId, Frame, Position, Quat, Vec3};
use empyrean_content::WorldDatabase;
use empyrean_entity::enums::PositionType;

/// The creation table's record.
pub const CREATION_TABLE: DataId = DataId(0x0E00_0002);

/// The folder, beside the server's configuration file, a host serves its world's creation table
/// from, laid over the world's data overlay.
pub const SERVED: &str = "served-overlay";

/// The world's points of interest, each with where its weenie sends a character: its starting
/// areas among them.
#[must_use]
pub fn world_points(content: &dyn WorldDatabase) -> Vec<(String, Position)> {
    content.cache_all_points_of_interest();
    content
        .get_points_of_interest_cache()
        .into_iter()
        .filter_map(|(_, poi)| {
            let poi = poi?;
            let weenie = content.get_cached_weenie(poi.weenie_class_id)?;
            let at = weenie.get_position(PositionType::Destination)?;
            let (o, r) = (at.pos(), at.rotation());
            Some((
                poi.name.clone(),
                Position {
                    cell: CellId(at.cell()),
                    frame: Frame {
                        origin: Vec3::new(o.x, o.y, o.z),
                        rotation: Quat {
                            w: r.w,
                            x: r.x,
                            y: r.y,
                            z: r.z,
                        },
                    },
                },
            ))
        })
        .collect()
}

/// The creation table the world serves over `table`, its files', encoded: one starter area for each
/// of its starting areas among `points`. `None` when it has none, or `table` already is it.
#[must_use]
pub fn served_table(table: &CharGen, points: &[(String, Position)]) -> Option<Vec<u8>> {
    let made = table.with_world_starts(points)?;
    (made != *table).then(|| made.encode())
}

/// Lay the creation table `payload` over the data overlay `overlay` (whose base files are `bases`)
/// into `served`, numbered after what `served` held before, else after `overlay`.
///
/// # Errors
/// The overlay's, and a folder that won't be written.
pub fn lay(
    bases: &[(ModernDat, DatFile)],
    overlay: &Path,
    payload: Vec<u8>,
    served: &Path,
) -> Result<(), String> {
    lay_over_folder(
        bases,
        overlay,
        &[Laid {
            target: ModernDat::Portal,
            id: CREATION_TABLE,
            payload,
        }],
        served,
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// The skill table the world serves over `table`, its land's, encoded: every one of `rows`'
/// `[[skill]]` rows, the world's own, applied over it in the order its layers write them, as a
/// world builder compiles them (`dereth_assets::skill_rows`). `None` when the world has none, or
/// `table` already is what they make.
///
/// # Errors
/// A row that doesn't read or doesn't apply, said with the file that writes it.
pub fn served_skills(
    table: &SkillTable,
    rows: &[empyrean_content::world_tables::TableRows],
) -> Result<Option<Vec<u8>>, String> {
    let made = made_skills(table, rows)?;
    Ok((made != *table).then(|| made.encode()))
}

/// The skill table `rows`' `[[skill]]` rows make over `table` ([`served_skills`]); `table` itself
/// when they have none.
///
/// # Errors
/// As [`served_skills`].
fn made_skills(
    table: &SkillTable,
    rows: &[empyrean_content::world_tables::TableRows],
) -> Result<SkillTable, String> {
    let mut skills = Vec::new();
    for r in rows {
        skills.extend(SkillRow::read_file(&r.rows).map_err(|e| format!("{}: {e}", r.item()))?);
    }
    let mut made = table.clone();
    if !skills.is_empty() {
        made.apply_skill_rows(&skills)?;
    }
    Ok(made)
}

/// The creation table the world serves over `table`, its land's, encoded: every one of `rows'`
/// `[[starter-area]]`, `[[heritage]]`, `[[heritage-skill]]` and `[[heritage-template]]` rows, the
/// world's own, applied over it as a world builder compiles them (`dereth_assets::creation_rows`;
/// the skills they name by `skills`' names, the places on the ground `ground` gives), then the
/// world's own starting areas among `points` laid over that, as [`served_table`] does. `None` when
/// the table is the land's.
///
/// # Errors
/// A row that doesn't read or doesn't apply, said with the file that writes it.
pub fn served_creation(
    table: &CharGen,
    rows: &[empyrean_content::world_tables::TableRows],
    skills: Option<&SkillTable>,
    ground: &dyn Fn(u32, f32, f32) -> Option<f32>,
    points: &[(String, Position)],
) -> Result<Option<Vec<u8>>, String> {
    let mut all = Vec::new();
    let mut files = Vec::new();
    for r in rows {
        let file = CreationRow::read_file(&r.rows).map_err(|e| format!("{}: {e}", r.item()))?;
        files.extend(std::iter::repeat_n(r.item(), file.len()));
        all.extend(file);
    }
    let mut made = table.clone();
    if !all.is_empty() {
        let skill = |name: &str| skills.and_then(|t| t.skill_named(name));
        made.apply_creation_rows(&all, &skill, ground)
            .map_err(|(n, e)| format!("{}: {e}", files[n]))?;
        // The second sets are no part of the table, but a world with a wrong one doesn't start.
        table
            .second_skills(&all, &skill)
            .map_err(|(n, e)| format!("{}: {e}", files[n]))?;
    }
    let made = made.with_world_starts(points).unwrap_or(made);
    Ok((made != *table).then(|| made.encode()))
}

/// The experience table the world serves over `table`, its land's, encoded: every one of `rows'`
/// `[[experience]]` and `[[level]]` rows, the world's own, applied as a world builder compiles them
/// (`dereth_assets::xp_rows`): the highest level first, then each list and level in the order its
/// layers write them. `None` when the world has none, or `table` already is what they make.
///
/// # Errors
/// A row that doesn't read, a level past the highest, or a curve that doesn't stand.
pub fn served_xp(
    table: &XpTable,
    rows: &[empyrean_content::world_tables::TableRows],
) -> Result<Option<Vec<u8>>, String> {
    let mut xp = Vec::new();
    for r in rows {
        xp.extend(XpRow::read_file(&r.rows).map_err(|e| format!("{}: {e}", r.item()))?);
    }
    if xp.is_empty() {
        return Ok(None);
    }
    let mut made = table.clone();
    made.apply_xp_rows(&xp)?;
    Ok((made != *table).then(|| made.encode()))
}

/// The spell table the world serves over `table`, its land's, encoded: every one of `rows'`
/// `[[spell]]` rows, the world's own, applied over it in the order its layers write them, as a world
/// builder compiles them (`dereth_assets::spell_rows`). `None` when the world has none, or `table`
/// already is what they make.
///
/// # Errors
/// A row that doesn't read or doesn't apply, said with the file that writes it.
pub fn served_spells(
    table: &SpellTable,
    rows: &[empyrean_content::world_tables::TableRows],
) -> Result<Option<Vec<u8>>, String> {
    let mut made = table.clone();
    let mut any = false;
    for r in rows {
        let spells = SpellRow::read_file(&r.rows).map_err(|e| format!("{}: {e}", r.item()))?;
        any |= !spells.is_empty();
        made.apply_spell_rows(&spells)
            .map_err(|e| format!("{}: {e}", r.item()))?;
    }
    Ok((any && made != *table).then(|| made.encode()))
}

/// The creature types' names the world serves over `names`, its land's, encoded: every one of
/// `rows'` `[[creature-type]]` rows, the world's own, applied over them in the order its layers
/// write them, as a world builder compiles them (`dereth_assets::creature_type_rows`). Only the
/// client reads the names. `None` when the world has none, or `names` already are what they make.
///
/// # Errors
/// A row that doesn't read or doesn't apply, said with the file that writes it.
pub fn served_creature_types(
    names: &EnumMapper,
    rows: &[empyrean_content::world_tables::TableRows],
) -> Result<Option<Vec<u8>>, String> {
    let mut all = Vec::new();
    for r in rows {
        let file = CreatureTypeRow::read_file(&r.rows).map_err(|e| format!("{}: {e}", r.item()))?;
        for row in &file {
            names
                .creature_type_of_row(row)
                .map_err(|e| format!("{}: {e}", r.item()))?;
        }
        all.extend(file);
    }
    if all.is_empty() {
        return Ok(None);
    }
    let mut made = names.clone();
    made.apply_creature_type_rows(&all)?;
    Ok((made != *names).then(|| made.encode()))
}

/// The contract table the world serves over `table`, its files', encoded: each of `rows`, the
/// world's own contract rows, applied over it in order, a place's height `"ground"` from `ground`
/// (the cell, x and y). `None` when the world has no rows, or `table` already is what they make.
///
/// # Errors
/// A row that doesn't read or doesn't apply, said with the file that writes it.
pub fn served_contracts(
    table: &ContractTable,
    rows: &[empyrean_content::world_tables::TableRows],
    ground: &dyn Fn(u32, f32, f32) -> Option<f32>,
) -> Result<Option<Vec<u8>>, String> {
    if rows.is_empty() {
        return Ok(None);
    }
    let mut made = table.clone();
    for r in rows {
        ContractRow::read_file(&r.rows)
            .and_then(|rows| made.apply_all(&rows, ground))
            .map_err(|e| format!("{}: {e}", r.item()))?;
    }
    Ok((made != *table).then(|| made.encode()))
}

/// The ground's height under landblock meters `x`, `y` of outdoor cell `cell`, on the land the
/// files `cell_file` and `portal_file` hold; `None` indoors, or where they have no such landblock.
fn ground_in(cell_file: &DatFile, portal_file: &DatFile, cell: u32, x: f32, y: f32) -> Option<f32> {
    if cell & 0xFFFF >= 0x0100 {
        return None;
    }
    let id = DataId((cell & 0xFFFF_0000) | 0xFFFF);
    let land = CellLandblock::decode_payload(id, &cell_file.read(id).ok()?).ok()?;
    let region_id = DataId(0x1300_0000);
    let region = Region::decode_payload(region_id, &portal_file.read(region_id).ok()?).ok()?;
    let landblock = u16::try_from(cell >> 16).ok()?;
    Some(dereth_terrain::land::mesh::ground_height(
        &land, &region, landblock, x, y,
    ))
}

/// The cells the world's placements stand in, by landblock.
#[must_use]
pub fn placed_cells(content: &dyn WorldDatabase) -> BTreeMap<u16, BTreeSet<u32>> {
    let mut out: BTreeMap<u16, BTreeSet<u32>> = BTreeMap::new();
    for landblock in 0..=u16::MAX {
        for i in content.get_cached_instances_by_landblock(landblock).iter() {
            out.entry(landblock).or_default().insert(i.obj_cell_id);
        }
    }
    out
}

/// The records that bring back each AC1 dungeon block in which a placement of `placed` stands in a
/// cell that the cell file as served (`served`, the land over the base files) doesn't hold and the
/// base cell file (`base`) does: the block's landblock information and every cell it counts, as the
/// base has them. Answers the records, and the blocks they bring back.
#[must_use]
pub fn dungeon_records(
    placed: &BTreeMap<u16, BTreeSet<u32>>,
    served: &DatFile,
    base: &DatFile,
) -> (Vec<Laid>, Vec<u16>) {
    let mut laid = Vec::new();
    let mut blocks = Vec::new();
    for (&landblock, cells) in placed {
        let gone = cells.iter().any(|&c| {
            let low = c & 0xFFFF;
            (0x0100..0xFFFE).contains(&low)
                && served.read(DataId(c)).is_err()
                && base.read(DataId(c)).is_ok()
        });
        if !gone {
            continue;
        }
        let info_id = DataId((u32::from(landblock) << 16) | 0xFFFE);
        let Ok(info_bytes) = base.read(info_id) else {
            continue;
        };
        let Ok(info) = LandblockInfo::decode_payload(info_id, &info_bytes) else {
            continue;
        };
        laid.push(Laid {
            target: ModernDat::Cell,
            id: info_id,
            payload: info_bytes.to_vec(),
        });
        for k in 0..info.num_cells {
            let id = DataId((u32::from(landblock) << 16) | (0x0100 + k));
            if let Ok(bytes) = base.read(id) {
                laid.push(Laid {
                    target: ModernDat::Cell,
                    id,
                    payload: bytes.to_vec(),
                });
            }
        }
        blocks.push(landblock);
    }
    (laid, blocks)
}

/// Where the server is to read its world's data overlay from, given the world it serves: the
/// overlay `overlay` with what the world serves over it laid in `served`, when there is any (each
/// table its own table rows or starting areas make another than the overlay's, the creation table
/// over `table` and the contract table over `contracts`; the AC1 dungeons its placements stand in
/// that the land took off, [`dungeon_records`]); `None` to read `overlay` as it is. Answers the
/// folder and the dungeon blocks brought back.
///
/// # Errors
/// As [`lay`], an overlay that won't open, and table rows that don't apply.
pub fn served_overlay(
    table: Option<&CharGen>,
    contracts: Option<&ContractTable>,
    content: &dyn WorldDatabase,
    bases: impl FnOnce() -> Result<Vec<(ModernDat, DatFile)>, String>,
    overlay: &Path,
    served: &Path,
) -> Result<Option<(PathBuf, Vec<u16>)>, String> {
    let bases = bases()?;
    let mut laid = Vec::new();
    // Each base file with the land over it, as the server reads it.
    let land = |kind: ModernDat| -> Result<Option<DatFile>, String> {
        let Some((_, base)) = bases.iter().find(|(t, _)| *t == kind) else {
            return Ok(None);
        };
        let layer = OverlayDir::new(overlay)
            .and_then(|d| d.layer_over(kind, base, None))
            .map_err(|e| format!("{}: {e}", overlay.display()))?;
        Ok(Some(layer.map_or_else(
            || base.base(),
            |l| base.layered(Arc::new(l)),
        )))
    };
    let rows = content.get_world_table_rows();
    // The skill table the world's rows make, which the creation table's rows name skills by.
    let mut skills = None;
    // The skill, experience and spell tables and the creature types' names as the land holds
    // them, read from the files themselves (the server's own skill table has the retired weapon
    // skills added).
    if let (false, Some(portal)) = (rows.is_empty(), land(ModernDat::Portal)?) {
        let id = DataId(SKILLS);
        if let Some(table) = portal
            .read(id)
            .ok()
            .and_then(|b| SkillTable::decode_payload(id, &b).ok())
        {
            let made = made_skills(&table, &rows)?;
            if made != table {
                laid.push(Laid {
                    target: ModernDat::Portal,
                    id,
                    payload: made.encode(),
                });
            }
            skills = Some(made);
        }
        let id = DataId(XP);
        if let Some(table) = portal
            .read(id)
            .ok()
            .and_then(|b| XpTable::decode_payload(id, &b).ok())
        {
            if let Some(payload) = served_xp(&table, &rows)? {
                laid.push(Laid {
                    target: ModernDat::Portal,
                    id,
                    payload,
                });
            }
        }
        let id = DataId(SPELLS);
        if let Some(table) = portal
            .read(id)
            .ok()
            .and_then(|b| SpellTable::decode_payload(id, &b).ok())
        {
            if let Some(payload) = served_spells(&table, &rows)? {
                laid.push(Laid {
                    target: ModernDat::Portal,
                    id,
                    payload,
                });
            }
        }
        let id = DataId(CREATURE_TYPES);
        if let Some(names) = portal
            .read(id)
            .ok()
            .and_then(|b| EnumMapper::decode_payload(id, &b).ok())
        {
            if let Some(payload) = served_creature_types(&names, &rows)? {
                laid.push(Laid {
                    target: ModernDat::Portal,
                    id,
                    payload,
                });
            }
        }
    }
    let (cell, portal) = if rows.is_empty() {
        (None, None)
    } else {
        (land(ModernDat::Cell)?, land(ModernDat::Portal)?)
    };
    let ground = |c: u32, x: f32, y: f32| ground_in(cell.as_ref()?, portal.as_ref()?, c, x, y);
    if let Some(table) = table {
        let points = world_points(content);
        if let Some(payload) = served_creation(table, &rows, skills.as_ref(), &ground, &points)? {
            laid.push(Laid {
                target: ModernDat::Portal,
                id: CREATION_TABLE,
                payload,
            });
        }
    }
    if let (Some(table), false) = (contracts, rows.is_empty()) {
        if let Some(payload) = served_contracts(table, &rows, &ground)? {
            laid.push(Laid {
                target: ModernDat::Portal,
                id: DataId(CONTRACTS),
                payload,
            });
        }
    }
    let mut blocks = Vec::new();
    if let Some((_, base)) = bases.iter().find(|(t, _)| *t == ModernDat::Cell) {
        let served_cell = land(ModernDat::Cell)?.unwrap_or_else(|| base.base());
        let (records, brought) = dungeon_records(&placed_cells(content), &served_cell, base);
        laid.extend(records);
        blocks = brought;
    }
    if laid.is_empty() {
        return Ok(None);
    }
    lay_over_folder(&bases, overlay, &laid, served).map_err(|e| e.to_string())?;
    Ok(Some((served.to_path_buf(), blocks)))
}

/// Not ACE (V570): where the host lays the world's own layer, and the overlay it lies over now: what
/// a reload of the overlay lays it again from ([`reopen_served`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedLayer {
    /// The folder start lays the layer in ([`SERVED`], beside the configuration); a reload lays it
    /// in a folder beside it numbered by the reload, since the world's files still read this one.
    pub folder: PathBuf,
    /// The data overlay the layer lies over now: the configured one, then each one reloaded.
    pub overlay: PathBuf,
    /// How many times the overlay has been read again.
    pub reloads: u32,
}

impl ServedLayer {
    /// The layer start lays in `folder` over `overlay`.
    #[must_use]
    pub fn new(folder: PathBuf, overlay: PathBuf) -> Self {
        Self {
            folder,
            overlay,
            reloads: 0,
        }
    }

    /// The folder the `n`th reload lays the layer in: start's, numbered.
    #[must_use]
    pub fn reload_folder(&self, n: u32) -> PathBuf {
        let name = self
            .folder
            .file_name()
            .map_or_else(|| SERVED.into(), |n| n.to_string_lossy().into_owned());
        self.folder.with_file_name(format!("{name}-{n}"))
    }
}

/// The world's files (`dats`) opened again over the data overlay `overlay`, with the world's own
/// layer laid over it as start lays it ([`served_overlay`], from the overlay's creation table, the
/// world's points and placements, `content`, and the files' base files) in the next of `served`'s
/// folders; `served` then lies over `overlay`. Files with no base files to lay against (a test's
/// in-memory set) read `overlay` as it is.
///
/// # Errors
/// The files cannot be opened again over `overlay` or over the layer, or the layer won't lay;
/// `served` is then as it was.
pub fn reopen_served(
    dats: &empyrean_dat::DatManager,
    content: &dyn WorldDatabase,
    overlay: &Path,
    served: &mut ServedLayer,
) -> Result<Arc<empyrean_dat::DatManager>, String> {
    let over = dats.reopen(Some(overlay))?;
    let bases = over.cell_dat().source().base_files();
    if bases.is_empty() {
        return Ok(over);
    }
    let n = served.reloads + 1;
    let folder = served.reload_folder(n);
    let laid = served_overlay(
        over.portal_dat().try_char_gen().map(|t| &**t),
        over.portal_dat().try_contract_table().map(|t| &**t),
        content,
        || Ok(bases),
        overlay,
        &folder,
    )?;
    let dats = match laid {
        Some((dir, blocks)) => {
            let dats = over.reopen(Some(&dir))?;
            let named: Vec<String> = blocks.iter().map(|b| format!("{b:04X}")).collect();
            log::info!(
                "The world's own layer is laid again over {}, served from {}{}",
                overlay.display(),
                dir.display(),
                if named.is_empty() {
                    String::new()
                } else {
                    format!("; the AC1 dungeons served again: {}", named.join(", "))
                }
            );
            dats
        }
        None => over,
    };
    served.overlay = overlay.to_path_buf();
    served.reloads = n;
    // The layer of the reload before last is read by nothing now, unless a landblock built from
    // it still stands: left, then, for the next reload to clear.
    if n >= 2 {
        let _ = std::fs::remove_dir_all(served.reload_folder(n - 2));
    }
    Ok(dats)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (Not ACE, V570: the world's own layer the server lays over its land)
    use super::*;
    use dereth_dat::container::{CELL_DATFILE, LOCAL_DATFILE, PORTAL_DATFILE};
    use dereth_dat::overlay::OverlayWriter;
    use dereth_dat::write::DatWriter;
    use dereth_dat::ITERATION_LIST;

    const WORLD: &str = "a world over a land";
    const DUNGEON: u16 = 0x018F;

    fn info(landblock: u16, cells: u32) -> Vec<u8> {
        LandblockInfo {
            id: DataId((u32::from(landblock) << 16) | 0xFFFE),
            num_cells: cells,
            objects: Vec::new(),
            pack_mask: 0,
            buildings: Vec::new(),
            restrictions: None,
        }
        .encode()
    }

    fn cell(n: u32) -> DataId {
        DataId((u32::from(DUNGEON) << 16) | (0x0100 + n))
    }

    /// Base files holding an AC1 dungeon of three rooms under 0x018F, and a land laid over them
    /// that takes its rooms off and holds a room of its own elsewhere.
    fn land(dir: &Path) -> (Vec<(ModernDat, DatFile)>, PathBuf) {
        let base = dir.join("base");
        std::fs::create_dir_all(&base).unwrap();
        let make =
            |name: &str, block: u32, set: u32, subset: u32, records: &[(DataId, Vec<u8>)]| {
                let mut w =
                    DatWriter::create(&base.join(name), block, set, subset, 0x400 + block * 64)
                        .unwrap();
                let all: Vec<u32> = (1..=10).collect();
                w.save(
                    ITERATION_LIST,
                    &dereth_dat::iteration::encode(&all),
                    1,
                    0,
                    1,
                )
                .unwrap();
                for (id, bytes) in records {
                    w.save(*id, bytes, 1, 5, 1).unwrap();
                }
            };
        make(ModernDat::Portal.file_name(), 0x400, PORTAL_DATFILE, 0, &[]);
        make(
            ModernDat::Cell.file_name(),
            0x100,
            CELL_DATFILE,
            1,
            &[
                (DataId(0x018F_FFFE), info(DUNGEON, 3)),
                (cell(0), b"room zero".to_vec()),
                (cell(1), b"room one".to_vec()),
                (cell(2), b"room two".to_vec()),
                (DataId(0xA9B4_0100), b"a room the land keeps".to_vec()),
            ],
        );
        make(ModernDat::Local.file_name(), 0x400, LOCAL_DATFILE, 1, &[]);
        let bases: Vec<(ModernDat, DatFile)> = [ModernDat::Portal, ModernDat::Cell]
            .into_iter()
            .map(|t| (t, DatFile::open(&base.join(t.file_name())).unwrap()))
            .collect();
        let overlay = dir.join("land");
        let od = OverlayDir::new(&overlay).unwrap();
        let cell_base = &bases[1].1;
        let rev = dereth_dat::decompose::revision_over(cell_base);
        let mut w = OverlayWriter::open_or_create(
            &od.container(ModernDat::Cell),
            cell_base,
            ModernDat::Cell.file_name(),
            WORLD,
            0,
        )
        .unwrap();
        for n in 0..3 {
            w.tombstone(cell(n), 0, rev).unwrap();
        }
        w.put(DataId(0x018F_FFFE), &info(DUNGEON, 0), 1, rev, 0)
            .unwrap();
        w.add_iteration(rev, 0).unwrap();
        w.flush(0).unwrap();
        (bases, overlay)
    }

    fn served_over(bases: &[(ModernDat, DatFile)], overlay: &Path) -> DatFile {
        let base = &bases[1].1;
        let l = OverlayDir::new(overlay)
            .unwrap()
            .layer_over(ModernDat::Cell, base, None)
            .unwrap()
            .unwrap();
        base.layered(Arc::new(l))
    }

    /// A placement in a room of an AC1 dungeon the land took off brings the whole dungeon back, as
    /// the base files have it, and served over the land the rooms read again: in the next revision
    /// alone, so a client holding the land is sent those records and nothing else.
    #[test]
    fn a_dungeon_the_world_places_things_in_comes_back_from_the_base_files() {
        let dir = dereth_dat::testing::ScratchDir::new("served-dungeon").unwrap();
        let (bases, overlay) = land(dir.path());
        let served = served_over(&bases, &overlay);
        assert!(served.read(cell(1)).is_err(), "the land took it off");
        let placed = BTreeMap::from([(DUNGEON, BTreeSet::from([cell(1).raw()]))]);
        let (laid, blocks) = dungeon_records(&placed, &served, &bases[1].1);
        assert_eq!(blocks, [DUNGEON]);
        let ids: Vec<u32> = laid.iter().map(|l| l.id.raw()).collect();
        assert_eq!(
            ids,
            [0x018F_FFFE, cell(0).raw(), cell(1).raw(), cell(2).raw()]
        );
        let out = dir.path().join("served");
        lay_over_folder(&bases, &overlay, &laid, &out).unwrap();
        let after = served_over(&bases, &out);
        assert_eq!(after.read(cell(2)).unwrap(), b"room two");
        let read = LandblockInfo::decode_payload(
            DataId(0x018F_FFFE),
            &after.read(DataId(0x018F_FFFE)).unwrap(),
        )
        .unwrap();
        assert_eq!(read.num_cells, 3);
        // What a client holding the land is sent: the records of the revisions the land lacks.
        let land_revs: BTreeSet<u32> = served_over(&bases, &overlay)
            .layer()
            .unwrap()
            .iterations()
            .iter()
            .copied()
            .collect();
        let layer = after.layer().unwrap();
        let sent: BTreeSet<u32> = layer
            .records()
            .filter(|(_, e)| !land_revs.contains(&e.iteration))
            .map(|(id, _)| id.raw())
            .collect();
        assert_eq!(sent, ids.into_iter().collect());
    }

    /// Placements outdoors, or in rooms the land holds, bring nothing back.
    #[test]
    fn placements_the_land_holds_bring_no_dungeon_back() {
        let dir = dereth_dat::testing::ScratchDir::new("served-no-dungeon").unwrap();
        let (bases, overlay) = land(dir.path());
        let served = served_over(&bases, &overlay);
        let placed = BTreeMap::from([
            (DUNGEON, BTreeSet::from([0x018F_0001])),
            (0xA9B4, BTreeSet::from([0xA9B4_0100, 0xA9B4_0012])),
        ]);
        let (laid, blocks) = dungeon_records(&placed, &served, &bases[1].1);
        assert!(laid.is_empty() && blocks.is_empty());
    }
}
