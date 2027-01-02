//! `empyrean-import world`: a world of layers (a `world.toml`, its base and its patches) checked
//! layer by layer, and built at any layer into Empyrean's pack and ACE's world SQL.
//!
//! ```text
//! empyrean-import world check --world <world.toml> [--json] [--dumps <folder>] [--dats <folder>]... [--captures <folder>] [--land <folder> [--report <file>]]
//! empyrean-import world build --world <world.toml> [--layer <id>] --out <world.pack> [--sql <folder>] [--dumps <folder>] [--dats <folder>]... [--captures <folder>]
//! empyrean-import world build --world <world.toml> --layer <id> --rows <folder> [--unchanged <folder>] --out <world.pack> [--sql <folder>]
//! empyrean-import world build --world <world.toml> [--layer <id>] --each <new folder> [--dumps <folder>] [--dats <folder>]... [--captures <folder>]
//! empyrean-import world build --world <world.toml> --layer <id> --stage <new folder> --world-key <name> --dats <folder>... --captures <folder> [--previous <served overlay>] [--shard <shard backup>] [--dumps <folder>]
//! empyrean-import world release --world <world.toml> --version <x.y.z>|next --out <folder> [--previous <manifest.json>] [--builder <commit>] [--dumps <folder>] [--dats <folder>]... [--captures <folder>]
//! empyrean-import world plan --world <world.toml> [--previous <manifest.json>]
//! empyrean-import world diff --world <world.toml> --against <world.toml> [--dumps <folder>]
//! empyrean-import world cutover --world <world.toml> --layer <id> --shard <shard database>
//! empyrean-import world cutover --pack <world.pack> --shard <shard database>
//! empyrean-import world host <month> --out <folder> | --list
//! empyrean-import world number --world <world.toml> [--dats <folder>]... [--captures <folder>]
//! ```
//!
//! `--rows` names a folder with every row of the world as it is at the layer
//! ([`empyrean_world_db::month`]), folded and changed by another program (the world editor): they are
//! taken as they are, the layers' own rows neither read nor checked. What they name that the month
//! doesn't have is listed beside the pack; with `--unchanged`, the same month's rows as they were
//! before the change, a name missing only now refuses the build ([`names`]).
//!
//! `--dumps` names the folder a checkpoint's pinned dump is read from; without it, the folder
//! `EMPYREAN_WORLD_DUMPS` names, else the per-user cache `empyrean-import fetch` fills.
//!
//! `--dats` names a folder of data files (`*.dat`, in it or the folders below it), and may be
//! given more than once. Each file is known by its header and its iteration, and serves every
//! layer that names that iteration (`portal_iteration` in a `patch.toml`, or in the world file's
//! `[land]` for the base); of two of one iteration, the one holding more records. A player's
//! partial cell file serves too: what it lacks says nothing, and what it holds is whole. Without
//! `--dats`, closure and rooms aren't checked.
//!
//! A layer whose month is restored (its `restore.toml`: the base pair's files with records of the
//! month's captures laid over them, [`dereth_pack::lineage::Restore`]) names captures by their ids
//! in the archive's list; one it names that the list doesn't offer, or of another data file than
//! its table, is an error of the layer. Its closure is checked on its month's files: the base
//! pair's among `--dats` with its restore over them, built from the captures in the folder
//! `--captures` names, each in a folder of its id as the launcher keeps it ([`restores`]). Without
//! either, the layer's closure isn't checked, and the check says why.
//!
//! `--land` names the land a world of source format 2 is served on (the converter's overlay
//! folder, whose portal overlay says what land it is): the check fails unless it is a land of
//! the format the world names, made from the world's recipe, whatever converter made it. With
//! `--dats` (the AC1 files the land lies over), it also checks the world on that land:
//! - every layer that names no data files of its own is checked for closure against the AC1
//!   files with the land's overlay over them, and the world's own layer laid over that as the
//!   server lays it (the tables its rows make, and the AC1 dungeons it places things in that the
//!   land took off);
//! - every place the world at its newest layer sends a player (each portal's destination, each
//!   emote's teleport) is tried as the server puts a player there ([`standing`]): one where a
//!   person can't be placed, stands buried in a floor, is slid or lifted out of something, or is
//!   in no room is an error (a warning when nothing places what sends a player there), said with
//!   the nearest place found where a person stands; one left in the air, or standing against a
//!   ledge chest to head high, is a warning.
//!
//! `--report` (with `--land` and `--dats`) also writes into the file every place tried, those where
//! a person stands too, as one JSON document ([`standing::report`]): each with its verdict, the
//! nearest place a person stands where it isn't one, and every row that sends a player there with
//! the layer, pack, file and line it is written in. What the check prints is the same.
//!
//! `check` folds every layer and lists, layer by layer, what the fold found (conflicts, stale
//! removals, changes that change nothing, edits a later layer hides), the references to nothing
//! the layer makes, its loot (the swap from the source's loot to ACE's is all three of its parts
//! at once, and is reported where it happens) and, with `--dats`, the records it names that its
//! data files lack (a room is there when its landblock's info claims it and the
//! files hold it) and the rooms it names
//! that its files give another shape or place than the files below did: a placed portal's
//! destination outside its room now is an error, and every such room is reported by landblock. It
//! fails on any error. What a snapshot brings, the base's or a checkpoint's, is its source's:
//! warnings, said once. A layer that changes nothing has the world below it. A layer whose data
//! files aren't among those given isn't checked for closure, and says so. What a patch's data files
//! find is a warning until its `patch.toml` says `status = "written"`, and its error after.
//!
//! `check --json` says the same, one line of JSON for each thing found (`layer`, `severity`:
//! `error`, `warning` or `report`, `text` as the plain check says it, and `item`, `file` and `line`
//! when it is known), then one of the counts (`layers`, `quiet`, `errors`): what a world editor
//! reads to list them.
//!
//! `--each` produces a pack for every layer up through the one requested in a single fold.
//! It includes drafts. A layer with the same rows can still introduce a migration.
//!
//! `build` folds the world up to `--layer` (the last, when left out), checks the layers up to it as
//! `check` does and refuses on any error, numbers it by rule and writes its pack, the same bytes
//! for the same rows. A world whose era's calendar starts at its launch carries when it starts in
//! its pack ([`calendar_of`]), so a server serving it needs no `[era] launched_at`. A world whose
//! packs change the game's tables (rows in their `records/` of the kinds
//! `dereth_assets::table_rows::SERVED` lists) carries those table rows in its pack
//! ([`table_rows_of`]), and the server lays the tables they make over its own and serves them;
//! `check` refuses rows that don't read. `--sql` also writes `world.sql` and `empyrean.sql` into
//! the folder ([`crate::world_sql`]). Loaded into an empty database, in that order, they are the
//! world; `empyrean-import --sql <an empty file> --patches world.sql --patches empyrean.sql` builds
//! the same pack from them, but for what isn't a row of its database (its keys, calendar and table
//! rows).
//!
//! `release` makes a release of the world: the packs of its written layers and a manifest of every
//! layer, numbered by the version rule ([`release`]). `plan` says, without folding anything, the
//! version the next release after `--previous` takes and why, and each layer's digest
//! ([`digest`]).
//!
//! `cutover` checks a server's shard database before the server is pointed at the world's layer:
//! it refuses when a saved house, or a house permission, is under a guid the world's newest
//! checkpoint up to the layer re-keys ([`cutover`]). With `--pack` it checks against a built pack,
//! as the server starting on it does, and also refuses when the pack doesn't have somebody's house.
//! The file is only read.
//!
//! `host` makes a folder a server hosts one month from, with everything the month needs found or
//! fetched, and moves such a folder on to a later month ([`host`]).
//!
//! `number` gives the textures, models, looks and rooms the world brings of its own their ids, in its
//! `world.lock` ([`own`]). `check` and `build` lay them over the files of each month they are in, and
//! `check` refuses one that has no id.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use empyrean_common::calendar::WorldCalendar;
use empyrean_common::era::{EraExt as _, EraId};
use empyrean_common::world_keys::WorldKeys;
use empyrean_content::pack::Pack;
use empyrean_content::world_migrations::LayerMigrations;
use empyrean_content::world_tables::TableRows;
use empyrean_content::WorldContent;
use empyrean_world_db::closure::Dats;
use empyrean_world_db::compare::dataset_of;
use empyrean_world_db::files::default_stamp;
use empyrean_world_db::layers::{Folding, Severity};

/// The world at layer `layer` (its id; the last when `None`), numbered by rule.
///
/// # Errors
/// A world that doesn't read, a layer it doesn't have, and every error `world check` finds in the
/// layers up to it.
pub fn content(
    world: &Path,
    layer: Option<&str>,
    dumps: Option<&Path>,
    dats: &[PathBuf],
    captures: Option<&Path>,
) -> Result<WorldContent, String> {
    let f = empyrean_world_db::world::open_through(world, dumps, layer)?;
    checked(prepare(f, world, dats, captures)?)
}

/// The world at `layer` (the last when `None`) as a server has it when it lays the world's own layer
/// over a land ([`ServedLand`]): its content, with the rows of the game's tables.
///
/// # Errors
/// As [`content`].
fn served_content(
    world: &Path,
    layer: Option<&str>,
    dumps: Option<&Path>,
) -> Result<empyrean_content::MemContent, String> {
    let content = content(world, layer, dumps, &[], None)?;
    let rows = table_rows_of(world, layer).unwrap_or_default();
    Ok(rows.into_iter().fold(
        empyrean_content::MemContent::from_content(content),
        empyrean_content::MemContent::table_rows,
    ))
}

fn checked(f: Folding) -> Result<WorldContent, String> {
    let n = f.len() - 1;
    let mut c = f.checked_content_at(n)?;
    empyrean_world_db::number(&mut c);
    Ok(c)
}

/// The world's layers, read, with the data files in `dats` (none: closure isn't checked).
///
/// # Errors
/// A world that doesn't read, and a folder of data files that doesn't.
pub fn open(world: &Path, dumps: Option<&Path>, dats: &[PathBuf]) -> Result<Folding, String> {
    open_with(world, dumps, dats, None)
}

/// [`open`], each restored layer's restore checked against the archive's list and built from
/// `dats` and the captures in `captures` ([`restores`]).
///
/// # Errors
/// As [`open`].
pub fn open_with(
    world: &Path,
    dumps: Option<&Path>,
    dats: &[PathBuf],
    captures: Option<&Path>,
) -> Result<Folding, String> {
    prepare(
        empyrean_world_db::world::open(world, dumps)?,
        world,
        dats,
        captures,
    )
}

fn prepare(
    f: Folding,
    world: &Path,
    dats: &[PathBuf],
    captures: Option<&Path>,
) -> Result<Folding, String> {
    let given = if dats.is_empty() {
        None
    } else {
        Some(Dats::scan(dats)?)
    };
    let f = with_restores(f, world, given.as_ref(), captures)?;
    Ok(match given {
        Some(d) => f.with_dats(d),
        None => f,
    })
}

/// `f` with what is made of each of its layers' restores from `dats` and the captures in
/// `captures`, with what the world `world` brings of its own over them.
fn with_restores(
    mut f: Folding,
    world: &Path,
    dats: Option<&Dats>,
    captures: Option<&Path>,
) -> Result<Folding, String> {
    let brings = own::over_months(world, None)?;
    own::restore_files(&mut f, &brings);
    let restores = f.restores();
    if restores.is_empty() {
        return Ok(f);
    }
    let scratch = restores::Scratch::fresh();
    let built = restores::build(
        &restores,
        &dereth_datfetch::Catalogue::built_in(),
        dats,
        captures,
        &scratch.0,
        &brings,
    );
    // The folder goes when the layers checked on it do.
    Ok(f.with_restored(built, std::sync::Arc::new(scratch)))
}

/// The world's pack with no keys, no calendar, no table rows and no migrations.
#[cfg(test)]
pub fn pack_of(c: &WorldContent) -> Result<Vec<u8>, String> {
    pack_keyed(c, None, None, &[], &[])
}

/// The world's pack, its dataset id from its rows, carrying `keys`, the keys its newest checkpoint
/// gives its dump's placements (none when it re-keys none), `calendar`, when its calendar starts
/// ([`calendar_of`]), `table_rows`, its own table rows ([`table_rows_of`]), and `migrations`, what
/// becomes of characters' things its layers remove or rename
/// ([`empyrean_world_db::world::migrations_at`]).
///
/// # Errors
/// Content the pack refuses.
pub fn pack_keyed(
    c: &WorldContent,
    keys: Option<&WorldKeys>,
    calendar: Option<&WorldCalendar>,
    table_rows: &[TableRows],
    migrations: &[LayerMigrations],
) -> Result<Vec<u8>, String> {
    let files = empyrean_world_db::write(c, default_stamp())?;
    pack_of_id(
        c,
        dataset_of(&files),
        keys,
        calendar,
        table_rows,
        migrations,
    )
}

/// [`pack_keyed`], its rows known by the id `dataset`.
fn pack_of_id(
    c: &WorldContent,
    dataset: [u8; 16],
    keys: Option<&WorldKeys>,
    calendar: Option<&WorldCalendar>,
    table_rows: &[TableRows],
    migrations: &[LayerMigrations],
) -> Result<Vec<u8>, String> {
    c.to_pack_keyed(dataset, keys, calendar, table_rows, migrations)
        .map(|(bytes, _)| bytes)
        .map_err(|e| e.to_string())
}

/// Not ACE (V596): the world's own table rows up to layer `layer` (its id; the last when `None`):
/// the rows of the game's tables in its packs' records files (`records/*.toml`) of the kinds a
/// server lays ([`dereth_assets::table_rows::SERVED`]), each file that writes any, in the order
/// its layers, their packs and the files' names put them. A server lays the tables they make over
/// its own and serves them, as a world builder compiles them.
///
/// # Errors
/// A world that doesn't read, a layer it doesn't have, a records file that doesn't, a row that
/// doesn't read, and two files of one layer that set one field of one item otherwise.
pub fn table_rows_of(world: &Path, layer: Option<&str>) -> Result<Vec<TableRows>, String> {
    use dereth_assets::table_rows::{row_fields, served_rows};
    use dereth_pack::lineage::Lineage;
    let lineage = Lineage::read_world_file::<empyrean_world_db::world::Ac1World>(
        &dereth_pack::store::DiskStore,
        world,
    )
    .map_err(|e| e.to_string())?;
    let n = match layer {
        None => lineage.layers.len().saturating_sub(1),
        Some(id) => lineage
            .layers
            .iter()
            .position(|l| l.id == id)
            .ok_or_else(|| format!("{}: no layer {id}", world.display()))?,
    };
    let mut out = Vec::new();
    for l in lineage.layers.iter().take(n + 1) {
        // Each field of each item the layer's packs set, with the file that sets it.
        let mut set: std::collections::BTreeMap<(String, String), (String, String)> =
            std::collections::BTreeMap::new();
        for pack in &l.packs {
            let dir = pack.join("records");
            let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
                Ok(d) => d
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
                    .collect(),
                Err(_) => Vec::new(),
            };
            files.sort();
            for path in files {
                let name = path
                    .strip_prefix(&l.world)
                    .unwrap_or(&path)
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                let Some(rows) = served_rows(&text).map_err(|e| format!("{name}: {e}"))? else {
                    continue;
                };
                for (kind, list) in &rows {
                    for row in list
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|r| r.as_table())
                    {
                        let (item, fields) = row_fields(kind, row);
                        for (field, value) in fields {
                            let at = (item.clone(), field.clone());
                            match set.get(&at) {
                                Some((was, by)) if *was != value && by.as_str() != name => {
                                    return Err(format!(
                                        "{}: {by} and {name} set {item} {field} otherwise",
                                        l.id
                                    ));
                                }
                                _ => {
                                    set.insert(at, (value, name.clone()));
                                }
                            }
                        }
                    }
                }
                out.push(TableRows {
                    layer: l.id.clone(),
                    file: name,
                    rows: toml::to_string(&rows).map_err(|e| e.to_string())?,
                });
            }
        }
    }
    Ok(out)
}

/// The SHA-256 of a world's table rows, which names them in its release's manifest; `None` for a
/// world without them.
#[must_use]
pub fn table_rows_digest(rows: &[TableRows]) -> Option<String> {
    (!rows.is_empty()).then(|| sha256_hex(&serde_json::to_vec(rows).expect("table rows serialize")))
}

/// The SHA-256 of what becomes of a world's characters' things, which names it in its release's
/// manifest; `None` for a world whose layers say nothing of it.
#[must_use]
pub fn migrations_digest(migrations: &[LayerMigrations]) -> Option<String> {
    (!migrations.is_empty())
        .then(|| sha256_hex(&serde_json::to_vec(migrations).expect("migrations serialize")))
}

/// The SHA-256 of `bytes`, as lowercase hex.
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest as _, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// When the world `world` (its `world.toml`) starts its calendar, for a layer played in `era`:
/// what its world file says ([`WorldCalendar::of_world_file`]: its `[calendar] starts_at`, else
/// the first moment of the month its base opens) when `era`'s calendar starts at the world's
/// launch; `None` for another era, or a world file that names no start.
///
/// # Errors
/// A world file that doesn't read, or a start that is not a moment in UTC.
pub fn calendar_of(world: &Path, era: EraId) -> Result<Option<WorldCalendar>, String> {
    if !era.rules().calendar.needs_launch() {
        return Ok(None);
    }
    let base =
        dereth_pack::lineage::Lineage::read_world_file::<empyrean_world_db::world::Ac1World>(
            &dereth_pack::store::DiskStore,
            world,
        )
        .map_err(|e| e.to_string())?
        .base_file;
    let text = std::fs::read_to_string(&base).map_err(|e| format!("{}: {e}", base.display()))?;
    WorldCalendar::of_world_file(&text).map_err(|e| format!("{}: {e}", world.display()))
}

/// One thing the check says of a layer: how bad, the item it is of and where it is written, when
/// known, and what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub layer: String,
    pub severity: &'static str,
    pub item: Option<String>,
    pub at: Option<dereth_pack::Loc>,
    pub text: String,
}

impl Said {
    /// As one line of JSON: `layer`, `severity`, `text`, and `item`, `file` and `line` when known.
    #[must_use]
    pub fn json(&self) -> String {
        let mut o = serde_json::json!({
            "layer": self.layer,
            "severity": self.severity,
            "text": self.text,
        });
        if let Some(i) = &self.item {
            o["item"] = i.clone().into();
        }
        if let Some(at) = &self.at {
            o["file"] = at.file.display().to_string().into();
            o["line"] = at.line.into();
        }
        o.to_string()
    }
}

/// The item a line of the check begins with (`<item>: ...`), when it begins with one.
fn item_said(text: &str) -> Option<String> {
    let (head, _) = text.split_once(": ")?;
    empyrean_world_db::layers::item_form(head)
}

/// The item a fold's finding is of.
fn item_found(x: &dereth_pack::fold::Finding) -> Option<String> {
    use dereth_pack::fold::Finding as F;
    match x {
        F::Conflict(c) => empyrean_world_db::layers::item_form(&c.what).or_else(|| {
            c.what
                .rsplit_once(' ')
                .and_then(|(i, _)| empyrean_world_db::layers::item_form(i))
        }),
        F::Drift(d) => Some(d.item.clone()),
        F::SetTwice { item, .. }
        | F::StaleRemoval { item, .. }
        | F::GoneAlready { item, .. }
        | F::StaleAck { item, .. }
        | F::NoOp { item, .. }
        | F::Shadowed { item, .. } => Some(item.clone()),
    }
}

/// Everything the check says, layer by layer; how many layers there are, how many have nothing to
/// say, and how many errors there were.
#[must_use]
pub fn check_said(f: Folding) -> (Vec<Said>, usize, usize, usize) {
    let layers = f.len();
    let mut out = Vec::new();
    let mut errors = 0;
    let mut quiet = 0;
    for l in &f.check() {
        let before = out.len();
        let said = |severity: &'static str, item, at, text: String| Said {
            layer: l.id.clone(),
            severity,
            item,
            at,
            text,
        };
        for x in &l.findings {
            let severity = match x.severity() {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Report => "report",
            };
            if x.severity() == Severity::Error {
                errors += 1;
            }
            out.push(said(
                severity,
                item_found(x),
                x.at().cloned(),
                x.to_string(),
            ));
        }
        errors += l.problems.len();
        for p in &l.problems {
            out.push(said("error", item_said(p), None, p.clone()));
        }
        for p in &l.inherited {
            out.push(said(
                "warning",
                item_said(p),
                None,
                format!("{p} (its source's own)"),
            ));
        }
        for w in &l.warnings {
            out.push(said("warning", item_said(w), None, w.clone()));
        }
        for r in &l.reports {
            out.push(said("report", item_said(r), None, r.clone()));
        }
        if out.len() == before {
            quiet += 1;
        }
    }
    (out, layers, quiet, errors)
}

/// Each layer's errors, warnings and reports, as lines; and how many errors there were.
#[must_use]
pub fn check_lines(f: Folding) -> (Vec<String>, usize) {
    let (said, layers, quiet, errors) = check_said(f);
    let mut lines = Vec::new();
    let mut layer: Option<&str> = None;
    for s in &said {
        if layer != Some(s.layer.as_str()) {
            lines.push(format!("{}:", s.layer));
            layer = Some(&s.layer);
        }
        lines.push(format!("  {}: {}", s.severity, s.text));
    }
    lines.push(format!(
        "{layers} layers, {quiet} with nothing to say; {errors} errors"
    ));
    (lines, errors)
}

fn run_check(args: &[String]) -> Result<bool, String> {
    let mut world: Option<PathBuf> = None;
    let mut dumps: Option<PathBuf> = None;
    let mut dats: Vec<PathBuf> = Vec::new();
    let mut land: Option<PathBuf> = None;
    let mut captures: Option<PathBuf> = None;
    let mut report: Option<PathBuf> = None;
    let mut json = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--world" => world = Some(value()?.into()),
            "--dumps" => dumps = Some(value()?.into()),
            "--dats" => dats.push(value()?.into()),
            "--land" => land = Some(PathBuf::from(value()?)),
            "--captures" => captures = Some(PathBuf::from(value()?)),
            "--report" => report = Some(PathBuf::from(value()?)),
            "--json" => json = true,
            _ => return Err(USAGE.into()),
        }
    }
    let world = world.ok_or(USAGE)?;
    if report.is_some() && (land.is_none() || dats.is_empty()) {
        return Err(
            "--report lists the places the world sends a player as tried on its land: it needs --land and --dats"
                .into(),
        );
    }
    // The land a world of format 2 is served on: of the format it names, from its recipe.
    if let Some(dir) = &land {
        let asked = dereth_pack::land::read(&world)?
            .filter(dereth_pack::land::WorldLand::by_format)
            .ok_or("--land is for a world of source format 2, which names its land by format")?;
        let built = dereth_pack::land::BuiltLand::read(dir)?
            .ok_or_else(|| format!("{} says no land it is (no land record)", dir.display()))?;
        if let Some(why) = built.mismatch(&asked) {
            println!(
                "land: error: {} can't serve this world: {why}",
                dir.display()
            );
            return Ok(false);
        }
        if !json {
            println!(
                "land: {} is land {} (format {}, converter revision {}, recipe generation {})",
                dir.display(),
                built.land,
                built.format,
                built.revision,
                built.recipe_generation
            );
        }
    }
    let mut f = empyrean_world_db::world::open(&world, dumps.as_deref())?;
    // The world at its newest layer, and the land as the server serves it to it: its own layer
    // laid over the land (over the AC1 files it lies over, so only with them given).
    let served = match &land {
        Some(dir) if !dats.is_empty() => {
            let files = land_files(&dats, dir)?;
            let c = served_content(&world, None, dumps.as_deref())?;
            let laid = ServedLand::lay(&c, &files, dir)?;
            Some((files, c, laid))
        }
        _ => None,
    };
    let land_dir = served
        .as_ref()
        .map(|(_, _, laid)| laid.dir.as_path())
        .or(land.as_deref());
    let given = if dats.is_empty() {
        None
    } else {
        let mut d = Dats::scan(&dats)?;
        if let Some(dir) = land_dir {
            d = d.with_land(dir);
        }
        if !json {
            println!("{}", d.summary());
        }
        Some(d)
    };
    f = with_restores(f, &world, given.as_ref(), captures.as_deref())?;
    if let Some(d) = given {
        f = f.with_dats(d);
    }
    // The places the world at its newest layer sends a player, each tried on the land as it is
    // served.
    let standing = match (&served, land_dir) {
        (Some((files, c, _)), Some(dir)) => Some(standing::check(c.content(), files, Some(dir))?),
        _ => None,
    };
    if let (Some(path), Some(s)) = (&report, &standing) {
        write_report(path, &world, dumps.as_deref(), s)?;
    }
    // The world's own table rows read, and apply nowhere twice otherwise.
    let contracts = table_rows_of(&world, None).err();
    let standing_errors =
        standing.as_ref().map_or(0, |s| s.errors.len()) + usize::from(contracts.is_some());
    if json {
        // One line of JSON for each thing said, then one of the counts.
        let (mut said, layers, quiet, errors) = check_said(f);
        if let Some(s) = &standing {
            said.extend(standing_said(s));
        }
        if let Some(e) = &contracts {
            said.push(Said {
                layer: String::new(),
                severity: "error",
                item: None,
                at: None,
                text: format!("contracts: {e}"),
            });
        }
        for s in &said {
            println!("{}", s.json());
        }
        let errors = errors + standing_errors;
        println!(
            "{}",
            serde_json::json!({ "layers": layers, "quiet": quiet, "errors": errors })
        );
        return Ok(errors == 0);
    }
    let (lines, errors) = check_lines(f);
    for l in &lines {
        println!("{l}");
    }
    if let Some(s) = &standing {
        println!(
            "standing: {} places the world sends a player tried, {} where a person stands",
            s.tried, s.stands
        );
        for e in &s.errors {
            println!("  error: {e}");
        }
        for w in &s.warnings {
            println!("  warning: {w}");
        }
    }
    if let Some(e) = &contracts {
        println!("contracts: error: {e}");
    }
    Ok(errors + standing_errors == 0)
}

/// The land a world is checked on as the server serves the world on it: the world's own layer (the
/// tables its rows make, and the AC1 dungeons it places things in that the land took off) laid over
/// the land as the server lays it at start ([`served_overlay`]), in a folder of its own that goes
/// when this does; the land itself when the world lays nothing over it.
///
/// [`served_overlay`]: empyrean_world::managers::world_starts::served_overlay
struct ServedLand {
    /// The land as served.
    dir: PathBuf,
    /// The folder made for it, if one was.
    made: Option<PathBuf>,
}

impl ServedLand {
    /// The land in `land`, over the AC1 files in `files`, as the server serves the world `c` on it.
    ///
    /// # Errors
    /// Files that don't open, or a layer that won't lay.
    fn lay(c: &empyrean_content::MemContent, files: &Path, land: &Path) -> Result<Self, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let open = || {
            empyrean_dat::RealDats::open_era(files, dereth_primitives::ContainerEra::Modern)
                .map_err(|e| format!("{}: {e}", files.display()))
        };
        let over =
            empyrean_dat::DatManager::initialize(std::sync::Arc::new(open()?.with_overlay(land)?))
                .map_err(|e| format!("{}: {e:?}", land.display()))?;
        let made = std::env::temp_dir().join(format!(
            "empyrean-check-land-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&made);
        std::fs::create_dir_all(&made).map_err(|e| format!("{}: {e}", made.display()))?;
        let mut out = Self {
            dir: land.to_path_buf(),
            made: Some(made.clone()),
        };
        let bases = open()?.base_files();
        let laid = empyrean_world::managers::world_starts::served_overlay(
            over.portal_dat().try_char_gen().map(|t| &**t),
            over.portal_dat().try_contract_table().map(|t| &**t),
            c,
            || Ok(bases),
            land,
            &made.join("served"),
        )?;
        if let Some((dir, _)) = laid {
            out.dir = dir;
        }
        Ok(out)
    }
}

impl Drop for ServedLand {
    fn drop(&mut self) {
        if let Some(made) = &self.made {
            let _ = std::fs::remove_dir_all(made);
        }
    }
}

/// The folder among `dats` (and the folders below them) whose AC1 files the land in `land` was
/// made over.
fn land_files(dats: &[PathBuf], land: &Path) -> Result<PathBuf, String> {
    fn under(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let holds = |f: dereth_dat::ModernDat| dir.join(f.file_name()).is_file();
        if holds(dereth_dat::ModernDat::Portal) && holds(dereth_dat::ModernDat::Cell) {
            out.push(dir.to_path_buf());
        }
        if depth == 0 {
            return;
        }
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        let mut dirs: Vec<PathBuf> = read
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for d in dirs {
            under(&d, depth - 1, out);
        }
    }
    let mut found = Vec::new();
    for d in dats {
        under(d, 4, &mut found);
    }
    let overlay = dereth_dat::overlay::OverlayDir::new(land).map_err(|e| e.to_string())?;
    for dir in found {
        let Ok(store) = dereth_dat::RetailDatStore::open_dir(&dir) else {
            continue;
        };
        if store.with_overlay(&overlay, None).is_ok() {
            return Ok(dir);
        }
    }
    Err(format!(
        "{}: no AC1 files among --dats that the land lies over",
        land.display()
    ))
}

/// Where each row that sends a player to a place `s` tried is written, by how and its class: the
/// row that set the field holding the place (a portal's destination, a weenie's emotes) in the
/// world `world` names, at its newest layer.
///
/// # Errors
/// A world that doesn't read.
pub fn rows_written(
    world: &Path,
    dumps: Option<&Path>,
    s: &standing::Said,
) -> Result<std::collections::BTreeMap<(standing::Kind, u32), standing::Written>, String> {
    use dereth_pack::fold::Origin;
    use empyrean_entity::enums::PositionType;
    use empyrean_world_db::names::{self, Kind as Names};
    let f = empyrean_world_db::world::open(world, dumps)?;
    let ids = f.ids.clone();
    let folded = f.resolved_at(ids.len().saturating_sub(1))?;
    let destination = |name: &str| {
        name.strip_prefix("position.").is_some_and(|k| {
            names::of(Names::Position).value(k).ok() == Some(i64::from(PositionType::Destination.0))
        })
    };
    let mut out = std::collections::BTreeMap::new();
    for r in s.each.iter().flat_map(|t| &t.destination.senders) {
        let Some(e) = folded.get(&format!("weenie {}", r.class)) else {
            continue;
        };
        let field = match r.kind {
            standing::Kind::Portal => e
                .fields
                .iter()
                .find(|(name, _)| destination(name))
                .map(|(_, f)| f),
            standing::Kind::Teleport => e.fields.get("emote"),
        };
        let Some(field) = field else {
            continue;
        };
        let (pack, at) = match &field.origin {
            Origin::Pack(row) => (Some(row.pack.clone()), Some(row.at.clone())),
            Origin::Snapshot => (None, None),
        };
        out.insert(
            (r.kind, r.class),
            standing::Written {
                layer: ids.get(field.layer).cloned().unwrap_or_default(),
                pack,
                at,
            },
        );
    }
    Ok(out)
}

/// The standing check's report ([`standing::report`]) written to `path`, each row with where it is
/// written ([`rows_written`]).
///
/// # Errors
/// A world that doesn't read, or a file that can't be written.
pub fn write_report(
    path: &Path,
    world: &Path,
    dumps: Option<&Path>,
    s: &standing::Said,
) -> Result<(), String> {
    let written = rows_written(world, dumps, s)?;
    let r = standing::report(s, &|r| written.get(&(r.kind, r.class)).cloned());
    let text = serde_json::to_string_pretty(&r).map_err(|e| e.to_string())? + "\n";
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The standing check's lines, as the check's own are said.
fn standing_said(s: &standing::Said) -> Vec<Said> {
    let one = |severity: &'static str, text: &String| Said {
        layer: "standing".into(),
        severity,
        item: None,
        at: None,
        text: text.clone(),
    };
    s.errors
        .iter()
        .map(|e| one("error", e))
        .chain(s.warnings.iter().map(|w| one("warning", w)))
        .collect()
}

/// The pack of the world at layer `at`, whose rows `c` holds, known by the id `dataset` or by one
/// made from all of them.
fn pack_at(
    world: &Path,
    at: &str,
    c: &WorldContent,
    dataset: Option<[u8; 16]>,
) -> Result<Pack, String> {
    let keys = cutover::keys_at(world, at)?.and_then(|(_, k)| k);
    let calendar = calendar_of(world, c.era)?;
    let table_rows = table_rows_of(world, Some(at))?;
    let migrations = empyrean_world_db::world::migrations_at(world, at)?;
    let (keys, calendar) = (keys.as_ref(), calendar.as_ref());
    let bytes = match dataset {
        Some(id) => pack_of_id(c, id, keys, calendar, &table_rows, &migrations)?,
        None => pack_keyed(c, keys, calendar, &table_rows, &migrations)?,
    };
    Pack::from_bytes(bytes).map_err(|e| e.to_string())
}

fn run_build(args: &[String]) -> Result<bool, String> {
    let mut world: Option<PathBuf> = None;
    let mut layer: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let (mut folder, mut key, mut previous, mut shard) = (None, None, None, None);
    let mut each = None;
    let mut rows: Option<PathBuf> = None;
    let mut unchanged: Option<PathBuf> = None;
    let mut sql: Option<PathBuf> = None;
    let mut dumps: Option<PathBuf> = None;
    let mut dats: Vec<PathBuf> = Vec::new();
    let mut captures: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--world" => world = Some(value()?.into()),
            "--dats" => dats.push(value()?.into()),
            "--captures" => captures = Some(value()?.into()),
            "--layer" => layer = Some(value()?),
            "--out" => out = Some(value()?.into()),
            "--stage" => folder = Some(value()?.into()),
            "--each" => each = Some(value()?.into()),
            "--rows" => rows = Some(value()?.into()),
            "--unchanged" => unchanged = Some(value()?.into()),
            "--world-key" => key = Some(value()?),
            "--previous" => previous = Some(value()?.into()),
            "--shard" => shard = Some(value()?.into()),
            "--sql" => sql = Some(value()?.into()),
            "--dumps" => dumps = Some(value()?.into()),
            _ => return Err(USAGE.into()),
        }
    }
    let world = world.ok_or(USAGE)?;
    if unchanged.is_some() && rows.is_none() {
        return Err("--unchanged needs --rows".into());
    }
    if let Some(destination) = each {
        if out.is_some()
            || sql.is_some()
            || folder.is_some()
            || key.is_some()
            || previous.is_some()
            || shard.is_some()
            || rows.is_some()
        {
            return Err(
                "--each cannot be combined with --out, --sql, --rows or staging options".into(),
            );
        }
        let folding =
            empyrean_world_db::world::open_through(&world, dumps.as_deref(), layer.as_deref())?;
        return series::build(
            &world,
            prepare(folding, &world, &dats, captures.as_deref())?,
            destination,
        );
    }
    let mut missing = None;
    let (c, stage) = if let Some(rows) = rows {
        let (Some(id), Some(_), None) = (layer.as_deref(), &out, folder) else {
            return Err("--rows needs --layer and --out".into());
        };
        let c = names::month(&world, id, &rows)?;
        let before = unchanged
            .as_ref()
            .map(|rows| || names::month(&world, id, rows));
        match names::Missing::of(&c, before) {
            Ok(m) => missing = Some(m),
            Err(names::Stop::NewNames(said)) => {
                eprintln!("{said}");
                return Ok(false);
            }
            Err(names::Stop::Lacks(why, _) | names::Stop::Why(why)) => return Err(why),
        }
        (c, None)
    } else if let Some(dir) = folder {
        let (Some(id), Some(key), Some(captures)) = (layer.as_deref(), key, captures.as_deref())
        else {
            return Err("--stage needs --layer, --world-key, --dats and --captures".into());
        };
        if out.is_some() || sql.is_some() || dats.is_empty() {
            return Err("--stage needs --dats and cannot be combined with --out or --sql".into());
        }
        let stage = stage::Stage::new(dir, key, previous, shard, own::over_months(&world, None)?)?;
        let c = stage.content(&world, id, dumps.as_deref(), &dats, captures)?;
        (c, Some(stage))
    } else {
        if key.is_some() || previous.is_some() || shard.is_some() {
            return Err("--world-key, --previous and --shard require --stage".into());
        }
        if out.is_none() {
            return Err(USAGE.into());
        }
        (
            content(
                &world,
                layer.as_deref(),
                dumps.as_deref(),
                &dats,
                captures.as_deref(),
            )?,
            None,
        )
    };
    let at = match layer {
        Some(l) => l,
        None => open(&world, None, &[])?
            .ids
            .last()
            .cloned()
            .ok_or_else(|| format!("{}: no layers", world.display()))?,
    };
    let p = pack_at(&world, &at, &c, None)?;
    let out = if let Some(stage) = stage {
        stage.publish(p.bytes())?
    } else {
        let out = out.ok_or(USAGE)?;
        std::fs::write(&out, p.bytes()).map_err(|e| format!("{}: {e}", out.display()))?;
        out
    };
    let hash: String = p
        .header()
        .content_hash
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!("{}: content hash {hash}", out.display());
    if let Some(missing) = missing {
        let at = out.with_extension(names::LIST);
        let said = |e: std::io::Error| format!("{}: {e}", at.display());
        if let Some(list) = missing.list(&c) {
            std::fs::write(&at, list).map_err(said)?;
            println!("{}", missing.said(&c, &at));
        } else if at.exists() {
            // Of a build before this one.
            std::fs::remove_file(&at).map_err(said)?;
        }
    }
    if let Some(dir) = sql {
        let s = crate::world_sql::write(&c)?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for (name, text) in [("world.sql", &s.world), ("empyrean.sql", &s.empyrean)] {
            let path = dir.join(name);
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            println!("{}", path.display());
        }
    }
    Ok(true)
}

const USAGE: &str = "usage: empyrean-import world check --world <world.toml> [--json] [--dumps <folder>] [--dats <folder>]... [--captures <folder>] [--land <folder> [--report <file>]]\n       empyrean-import world build --world <world.toml> [--layer <id>] --out <world.pack> [--sql <folder>] [--dumps <folder>] [--dats <folder>]... [--captures <folder>]\n       empyrean-import world build --world <world.toml> --layer <id> --rows <folder> [--unchanged <folder>] --out <world.pack> [--sql <folder>]\n       empyrean-import world build --world <world.toml> [--layer <id>] --each <new folder> [--dumps <folder>] [--dats <folder>]... [--captures <folder>]\n       empyrean-import world build --world <world.toml> --layer <id> --stage <new folder> --world-key <name> --dats <folder>... --captures <folder> [--previous <served overlay>] [--shard <shard backup>] [--dumps <folder>]\n       empyrean-import world release --world <world.toml> --version <x.y.z>|next --out <folder> [--previous <manifest.json>] [--builder <commit>] [--dumps <folder>] [--dats <folder>]... [--captures <folder>]\n       empyrean-import world plan --world <world.toml> [--previous <manifest.json>]\n       empyrean-import world diff --world <world.toml> --against <world.toml> [--dumps <folder>]\n       empyrean-import world known --world <world.toml> --out <folder> [--layer <id>] [--dumps <folder>]\n       empyrean-import world cutover --world <world.toml> --layer <id> --shard <shard database>\n       empyrean-import world cutover --pack <world.pack> --shard <shard database>\n       empyrean-import world host <month> --out <folder> | --list\n       empyrean-import world number --world <world.toml> [--dats <folder>]... [--captures <folder>]";

/// `empyrean-import world ...`.
pub fn run(args: &[String]) -> ExitCode {
    let result = match args.first().map(String::as_str) {
        Some("check") => run_check(&args[1..]),
        Some("build") => run_build(&args[1..]),
        Some("release") => release::run(&args[1..]),
        Some("plan") => release::run_plan(&args[1..]),
        Some("diff") => diff::run(&args[1..]),
        Some("known") => known::run(&args[1..]),
        Some("cutover") => cutover::run(&args[1..]),
        Some("host") => host::run(&args[1..]),
        Some("number") => own::run_number(&args[1..]),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("empyrean-import world: {e}");
            ExitCode::from(2)
        }
    }
}

mod borrow;
pub mod cutover;
pub mod diff;
pub mod digest;
pub(crate) mod host;
pub mod known;
mod names;
mod own;
pub mod release;
pub mod restores;
mod series;
pub(crate) mod stage;
pub mod standing;

#[cfg(test)]
mod tests;
