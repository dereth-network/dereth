//! A pack: a folder of text and pictures, read.
//!
//! ```text
//! mypack/
//!   pack.toml                    name, version, game, authors, license, description
//!   art/*.png                    pictures for new textures
//!   records/*.toml               new records: render surfaces, surface textures, surfaces; the
//!                                game's tables, changed field by field ([`crate::tables`])
//!   edits/landblocks/XXYY.toml   operations on one landblock: statics and terrain vertices
//!   edits/scenery/XXXYYY.toml    the kinds of one tile of the world's scenery layer
//!   server/sql/**/*.sql          ACE's SQL, with {{kind:symbol}} where an id goes
//! ```
//!
//! Only `pack.toml` is required. Every file is read in sorted order, so a pack reads the same on
//! every machine. A record or an operation that does not read stops the read with its file and
//! line.
//!
//! Any row of `records/` or `edits/` may say where it came from with `prov`, an inline table:
//! `prov = { from = "dat", record = 0x0200040B }`, or `from` `capture`, `derived` or `authored`
//! with what each names (`dereth_pack::provenance`). A row that says nothing a person wrote. It
//! changes nothing a build makes; [`Pack::provenance`] answers it for a row.
//!
//! **New records** (`records/*.toml`) each carry `name` (a symbol: a new id, numbered per world)
//! or `replace` (an id the base holds, written over):
//!
//! ```toml
//! [[render-surface]]
//! name = "stripes"
//! picture = "art/stripes.png"   # a PNG, its sides powers of two
//! format = "a8r8g8b8"           # or "r8g8b8"
//! category = 4                  # the header's category, as the world's textures carry
//!
//! [[surface-texture]]
//! name = "stripes"
//! levels = ["stripes"]          # render surfaces, largest first: symbols or ids
//!
//! [[surface]]
//! name = "stripes"
//! type = 2                      # the surface type bits; 2 or 4 lay a texture
//! texture = "stripes"           # a surface texture: a symbol or an id
//! translucency = 0.0
//! luminosity = 0.0
//! diffuse = 1.0
//! ```
//!
//! **Operations** (`edits/landblocks/XXYY.toml`, one file per landblock):
//!
//! ```toml
//! [[static]]                     # place a model
//! name = "stone-1"               # optional: a symbol another operation can move it by
//! model = 0x0200040B             # a GfxObj or a Setup
//! at = [186.0, 30.0, "ground"]   # landblock meters; z a height, or "ground"
//! heading = 90.0                 # degrees clockwise from north (or rotation = [w, x, y, z])
//!
//! [[move-static]]                # a base static by its index in the base record, or a symbol
//! index = 2                      # or: static = "stone-1"
//! at = [190.0, 30.0, "ground"]
//!
//! [[remove-static]]
//! index = 3
//! model = 0x02000BCD             # optional: what the base holds there, checked
//!
//! [[replace-cell]]               # one of the landblock's own cells reshaped: another piece in
//! cell = 0x0105                  # its place, keeping its number, its statics and its ways
//! environment = 0x0D000105
//! piece = 2
//! surfaces = [0x080000A1, 0x080000A2]
//! at = [12.0, -40.0, 0.0]        # landblock meters
//! rotation = [1.0, 0.0, 0.0, 0.0]
//! portals = ["keep", ""]         # per portal of the piece: "keep" (the way the cell had there),
//!                                # "" (shut, free to build on), "outside", "<new cell>:<portal>"
//!
//! [[remove-cell]]                # one of the landblock's own cells taken away, its statics with
//! cell = 0x017D                  # it; it keeps its number, closed far under the landblock
//!
//! [dungeon]                      # the landblock's dungeon: what it is called, and the look its
//! name = "Drudge Warren"         # pieces are drawn in (a dungeon whose look it shares, by its
//! look = 0x019E                  # landblock)
//!
//! [[move-cell-static]]           # a static standing in an indoor cell (a building's room or a
//! cell = 0x0105                  # dungeon's), by the cell's number or a pack cell's symbol,
//! index = 2                      # and its place among the cell's own statics
//! at = [61.5, 40.2, 94.0]        # landblock meters (the height is a height here, not "ground")
//! heading = 90.0
//!
//! [[remove-cell-static]]
//! cell = 0x0105
//! index = 3
//! model = 0x02000BCD             # optional: what the cell holds there, checked
//!
//! [[add-cell-static]]            # a static added to one of the world's own cells, after the
//! cell = 0x0105                  # statics it holds
//! model = 0x0200040B
//! at = [61.5, 40.2, 94.0]        # landblock meters
//! heading = 90.0
//!
//! [[add-building]]               # a copy of a retail building, its rooms with it
//! name = "cottage-1"             # its symbol: its rooms are cells cottage-1-room-000 and on
//! model = 0x01002228             # a set (a mansion's four) lists its models, and a template each
//! template = "3B9C/3"            # the retail copy: its landblock and its place in its buildings
//! at = [100.0, 60.0, 82.0]       # its origin, landblock meters; z a height or "ground"
//! heading = 90.0
//! furnished = "bare"             # or another copy's furniture, "3DC7/1"; left out, the template's
//! house = "cottage-1-house"      # optional, a house players can buy: its rooms and its land
//!                                # cell belong to this spawn of the landblock (a set lists one
//!                                # for each building)
//! from = "files"                 # optional: the templates are the player's own files', not the
//!                                # world's imported one (whose land holds none of AC1's buildings)
//!
//! [[add-dungeon]]                # a copy of a retail dungeon: every cell of its landblock, in
//! name = "villa-1-basement"      # the same place; its cells are villa-1-basement-room-000 on
//! template = 0x0398              # the retail dungeon's landblock
//! house = "villa-1-basement-house"  # optional: its cells belong to this spawn of the landblock
//!
//! [[vertex]]                     # one vertex, or every vertex of the rectangle at..=to
//! at = [4, 3]
//! to = [5, 4]
//! height = 80                    # the height table's index, 0 to 255
//! terrain = 1                    # 0 to 31
//! scene = 0                      # 0 to 31
//! road = 0                       # 0 to 3
//! ```
//!
//! **Scenery** (`edits/scenery/XXXYYY.toml`, one file per tile of the world's scenery layer, the
//! tile's two numbers in three hex digits each; `docs/formats/50-scenery-layer.md`):
//!
//! ```toml
//! [[point]]                      # one point of the tile's lattice, or every point of at..=to
//! at = [4, 3]                    # 0 to the tile's squares a side less one
//! to = [5, 4]
//! kind = "Grassland 2"           # a kind of the layer, by its name; "none" grows nothing there
//! ```

use std::path::{Path, PathBuf};

use dereth_land_edits::land::PackEdits;
use serde::Deserialize;

use dereth_pack::provenance::{Provenance, Rows};

use dereth_artwork::borrow::Borrow;
use dereth_artwork::records::{self, parse_toml};
use dereth_assets::table_rows::SERVED;

pub use dereth_artwork::records::{Located, NewRecord, PixelFormat, RecordRef, Target};
pub use dereth_land_edits::rows::{
    landblock_of_file, parse_scenery, scenery_file_name, tile_of_file, AddBuilding, AddCell,
    AddCellStatic, AddDungeon, AddStatic, CellRef, CellStatic, DungeonInfo, Furnished, Height,
    LandblockEdits, Link, MoveBuilding, MoveCellStatic, MoveStatic, Place, PointEdit, RemoveCell,
    RemoveCellStatic, RemoveStatic, ReplaceCell, Rotation, SceneryEdits, VertexEdit, Which,
    NO_KIND,
};

use crate::error::{Error, Loc};

/// What each of `packs` changes of the land, in their order.
#[must_use]
pub fn land_of(packs: &[Pack]) -> Vec<PackEdits<'_>> {
    packs
        .iter()
        .map(|p| PackEdits {
            name: &p.name,
            landblocks: &p.edits,
            scenery: &p.scenery,
        })
        .collect()
}

/// A pack, read.
#[derive(Clone, Debug)]
pub struct Pack {
    /// The pack's folder.
    pub dir: PathBuf,
    pub name: String,
    pub version: String,
    pub authors: Vec<String>,
    pub license: Option<String>,
    pub description: Option<String>,
    /// The new records, in file order.
    pub records: Vec<Located<NewRecord>>,
    /// What it borrows from other months of the game ([`dereth_artwork::borrow`]): the files the
    /// world is compiled over hold the records already.
    pub borrows: Vec<Located<Borrow>>,
    /// The operations, one entry per landblock file, ascending by landblock.
    pub edits: Vec<LandblockEdits>,
    /// The tiles of the world's scenery layer it changes, one file a tile, in tile order.
    pub scenery: Vec<SceneryEdits>,
    /// The SQL files, in path order.
    pub sql: Vec<SqlFile>,
    /// The new records' rows that say where they came from (a landblock's are its edits').
    pub provenance: Rows,
    /// The AC2 dungeon kits it asks for (`[[ac2-kit]]`), made from the player's AC2 install when
    /// the world is built ([`crate::ac2_kit`]).
    pub ac2_kits: Vec<Located<crate::ac2_kit::Kit>>,
    /// The rows that change the game's own tables, in file order ([`crate::tables`]).
    pub tables: Vec<Located<crate::tables::TableRow>>,
}

impl Pack {
    /// Where the row at `at`, a record or an edit of this pack, came from: a person, unless the
    /// row says otherwise.
    #[must_use]
    pub fn provenance(&self, at: &Loc) -> &Provenance {
        let edits = self.edits.iter().find(|e| e.file == at.file);
        edits.map_or_else(|| self.provenance.of(at), |e| e.provenance.of(at))
    }
}

/// One SQL file, and what is read of its text, read once and kept with it: a file whose text
/// changes is a new one.
#[derive(Clone, Debug)]
pub struct SqlFile {
    /// Its path under `server/sql`.
    pub rel: PathBuf,
    pub path: PathBuf,
    pub text: String,
    instances: std::cell::OnceCell<Vec<crate::sql_ids::Instance>>,
    setups: std::cell::OnceCell<Vec<(String, u32)>>,
    deleted: std::cell::OnceCell<Vec<String>>,
}

impl SqlFile {
    /// The file at `path`, `rel` under `server/sql`, holding `text`.
    #[must_use]
    pub fn new(rel: PathBuf, path: PathBuf, text: String) -> Self {
        Self {
            rel,
            path,
            text,
            instances: std::cell::OnceCell::new(),
            setups: std::cell::OnceCell::new(),
            deleted: std::cell::OnceCell::new(),
        }
    }

    /// The instances its text places ([`crate::sql_ids::instances`]).
    #[must_use]
    pub fn instances(&self) -> &[crate::sql_ids::Instance] {
        self.instances
            .get_or_init(|| crate::sql_ids::instances(&self.text))
    }

    /// The setups its text gives weenies ([`crate::sql_ids::weenie_setups`]).
    #[must_use]
    pub fn weenie_setups(&self) -> &[(String, u32)] {
        self.setups
            .get_or_init(|| crate::sql_ids::weenie_setups(&self.text))
    }

    /// The instances its text takes away ([`crate::sql_ids::deleted_instances`]).
    #[must_use]
    pub fn deleted_instances(&self) -> &[String] {
        self.deleted
            .get_or_init(|| crate::sql_ids::deleted_instances(&self.text))
    }
}

/// A records file with all it says read.
type RecordsFile = records::RecordsFile<Everything>;

enum Everything {}

impl records::OtherRows for Everything {
    type Ac2Kit = Ac2KitRow;
    type Skill = crate::tables::SkillRow;
    type Experience = crate::tables::ExperienceRow;
    type Level = crate::tables::LevelRow;
    type Spell = crate::tables::SpellRow;
    type StarterArea = crate::tables::StarterAreaRow;
    type Heritage = crate::tables::HeritageRow;
    type HeritageSkill = crate::tables::HeritageSkillRow;
    type HeritageTemplate = crate::tables::HeritageTemplateRow;
    type CreatureType = crate::tables::CreatureTypeRow;
    type Contract = crate::tables::ContractRow;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ac2KitRow {
    kit: String,
}

fn read_text(path: &Path) -> Result<String, Error> {
    std::fs::read_to_string(path).map_err(|e| Error::io(path, e))
}

/// The files directly in `dir` whose extension is `ext`, sorted by name; none when `dir` is not
/// there.
fn files_in(dir: &Path, ext: &str) -> Result<Vec<PathBuf>, Error> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))? {
        let p = e.map_err(|e| Error::io(dir, e))?.path();
        if p.is_file()
            && p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case(ext))
        {
            out.push(p);
        }
    }
    out.sort();
    Ok(out)
}

/// Every `.sql` file under `dir`, by its path under it compared component by component.
fn sql_files(dir: &Path) -> Result<Vec<(PathBuf, PathBuf)>, Error> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out: Vec<(Vec<String>, PathBuf, PathBuf)> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| Error::io(&d, e))? {
            let p = e.map_err(|e| Error::io(&d, e))?.path();
            if p.is_dir() {
                stack.push(p);
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("sql"))
            {
                let rel = p.strip_prefix(dir).unwrap_or(&p).to_path_buf();
                let key = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                out.push((key, rel, p));
            }
        }
    }
    out.sort();
    Ok(out.into_iter().map(|(_, rel, p)| (rel, p)).collect())
}

/// The tables' rows of a records file, in the file's order, each with where it starts.
fn table_rows_of(file: &RecordsFile) -> Vec<(usize, crate::tables::TableRow)> {
    use crate::tables::TableRow;
    let mut table_rows: Vec<(usize, TableRow)> = Vec::new();
    macro_rules! table {
        ($field:ident, $variant:ident) => {
            for row in &file.$field {
                table_rows.push((row.span().start, TableRow::$variant(row.get_ref().clone())));
            }
        };
    }
    table!(skill, Skill);
    table!(experience, Experience);
    table!(level, Level);
    table!(spell, Spell);
    table!(starter_area, StarterArea);
    table!(heritage, Heritage);
    table!(heritage_skill, HeritageSkill);
    table!(heritage_template, HeritageTemplate);
    table!(creature_type, CreatureType);
    table!(contract, Contract);
    table_rows.sort_by_key(|(start, _)| *start);
    table_rows
}

/// The kinds of row of a pack's own clothing a records file may hold ([`crate::clothing`]).
pub const CLOTHING_KINDS: [&str; 3] = ["palette", "palette-set", "clothing"];

/// The rows of the game's tables in `text`, records file `path`, which holds those and rows of
/// the pack's clothing ([`clothing_rows`]) and nothing else: what the world builder's tabs write.
///
/// # Errors
/// Text that isn't a records file, or one holding any other row.
pub fn table_rows(path: &Path, text: &str) -> Result<Vec<Located<crate::tables::TableRow>>, Error> {
    let all: toml::Table =
        toml::from_str(text).map_err(|e| Error::source(&Loc::new(path, 0), e.to_string()))?;
    if let Some(k) = all
        .keys()
        .find(|k| !SERVED.contains(&k.as_str()) && !CLOTHING_KINDS.contains(&k.as_str()))
    {
        return Err(Error::source(
            &Loc::new(path, 0),
            format!("[[{k}]] is not a row of the game's tables or of clothing: the tabs write a file of their rows only"),
        ));
    }
    let file: RecordsFile = parse_toml(path, text)?;
    Ok(table_rows_of(&file)
        .into_iter()
        .map(|(start, item)| Located {
            at: Loc::at(path, text, start),
            item,
        })
        .collect())
}

/// The palettes, palette sets and clothing tables in `text`, records file `path` of pack `pack`, in
/// the file's order.
///
/// # Errors
/// Text that isn't a records file, or a row that can't be read.
pub fn clothing_rows(
    pack: &str,
    path: &Path,
    text: &str,
) -> Result<Vec<Located<NewRecord>>, Error> {
    let file: RecordsFile = parse_toml(path, text)?;
    let mut out = records::read_clothing(&file.rows(), pack, (path, text), &mut Rows::default())?;
    out.sort_by_key(|(start, _)| *start);
    Ok(out.into_iter().map(|(_, r)| r).collect())
}

fn read_records(
    pack: &Pack,
    path: &Path,
    rows: &mut Rows,
    kits: &mut Vec<Located<crate::ac2_kit::Kit>>,
    (tables, borrows): (
        &mut Vec<Located<crate::tables::TableRow>>,
        &mut Vec<Located<Borrow>>,
    ),
) -> Result<Vec<Located<NewRecord>>, Error> {
    let text = read_text(path)?;
    let file: RecordsFile = parse_toml(path, &text)?;
    let loc = |start: usize| Loc::at(path, &text, start);
    for row in &file.borrowed {
        let at = loc(row.span().start);
        rows.note(&at, row.get_ref().prov.as_ref());
        let item = row.get_ref().read(&at, &pack.name)?;
        borrows.push(Located { at, item });
    }
    for (start, item) in table_rows_of(&file) {
        let at = loc(start);
        rows.note(&at, item.prov());
        tables.push(Located { at, item });
    }
    for row in &file.ac2_kit {
        let at = loc(row.span().start);
        let name = &row.get_ref().kit;
        let item = crate::ac2_kit::Kit::parse(name).ok_or_else(|| {
            Error::source(
                &at,
                format!(
                    "{name:?} is not an AC2 kit; the kits are basic, fancy, tomb, mine and castle"
                ),
            )
        })?;
        kits.push(Located { at, item });
    }
    let mut out = records::read(
        &file.rows(),
        &pack.name,
        (&pack.dir, &dereth_artwork::make::DiskResources),
        (path, &text),
        rows,
    )?;
    out.sort_by_key(|(start, _)| *start);
    Ok(out.into_iter().map(|(_, r)| r).collect())
}

fn read_edits(pack: &Pack, path: &Path) -> Result<LandblockEdits, Error> {
    let text = read_text(path)?;
    parse_edits(pack, path, &text)
}

/// One landblock's operations, read from `text`, the file `path` of `pack`.
///
/// # Errors
/// A file name that names no landblock, or an operation the format does not allow.
pub fn parse_edits(pack: &Pack, path: &Path, text: &str) -> Result<LandblockEdits, Error> {
    dereth_land_edits::rows::parse_edits(&pack.name, path, text)
}

/// The pack in `dir` whose `pack.toml` says `text`, with nothing in it: what one is that has still
/// to be written.
///
/// # Errors
/// A text that says no pack.
pub fn headed(dir: &Path, text: &str) -> Result<Pack, Error> {
    let meta_path = dir.join("pack.toml");
    let meta = dereth_pack::pack::PackHeader::parse::<crate::dialect::Ac1>(&meta_path, text)?;
    Ok(Pack {
        dir: dir.to_path_buf(),
        name: meta.name,
        version: meta.version,
        authors: meta.authors,
        license: meta.license,
        description: meta.description,
        records: Vec::new(),
        borrows: Vec::new(),
        edits: Vec::new(),
        scenery: Vec::new(),
        sql: Vec::new(),
        provenance: Rows::default(),
        ac2_kits: Vec::new(),
        tables: Vec::new(),
    })
}

/// Read the pack in `dir`.
///
/// # Errors
/// A file that does not read, or a record or operation the format does not allow.
pub fn read_pack(dir: &Path) -> Result<Pack, Error> {
    let text = read_text(&dir.join("pack.toml"))?;
    let mut pack = headed(dir, &text)?;
    for path in files_in(&dir.join("records"), "toml")? {
        let mut rows = Rows::default();
        let mut kits = Vec::new();
        let (mut tables, mut borrows) = (Vec::new(), Vec::new());
        let others = (&mut tables, &mut borrows);
        let records = read_records(&pack, &path, &mut rows, &mut kits, others)?;
        pack.borrows.extend(borrows);
        pack.ac2_kits.extend(kits);
        pack.tables.extend(tables);
        pack.provenance.extend(rows);
        pack.records.extend(records);
    }
    for path in files_in(&dir.join("edits").join("landblocks"), "toml")? {
        let edits = read_edits(&pack, &path)?;
        if let Some(other) = pack.edits.iter().find(|e| e.landblock == edits.landblock) {
            return Err(Error::source(
                &Loc::new(&path, 0),
                format!(
                    "landblock {:04X} has a second file, {}",
                    edits.landblock,
                    other.file.display()
                ),
            ));
        }
        pack.edits.push(edits);
    }
    pack.edits.sort_by_key(|e| e.landblock);
    for path in files_in(&dir.join("edits").join("scenery"), "toml")? {
        let text = read_text(&path)?;
        pack.scenery.push(parse_scenery(&path, &text)?);
    }
    pack.scenery.sort_by_key(|e| e.tile);
    for (rel, path) in sql_files(&dir.join("server").join("sql"))? {
        let text = read_text(&path)?;
        pack.sql.push(SqlFile::new(rel, path, text));
    }
    Ok(pack)
}
