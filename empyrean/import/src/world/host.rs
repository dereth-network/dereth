//! `world host`: one month of a world made ready to host, in a folder of its own.
//!
//! ```text
//! empyrean-import world host --list [--world <world.toml>]
//! empyrean-import world host <month> --end-of-retail [--world <world.toml>] [--dats <folder>]... [--keep <folder>]
//! empyrean-import world host <month> --out <folder> [--world <world.toml>] [--name <world name>]
//!             [--listen <address>[:<port>]] [--dats <folder>]... [--captures <folder>]...
//!             [--dumps <folder>] [--keep <folder>] [--offline]
//!             [--rows <folder> [--unchanged <folder>]] [--artwork <folder>] [--serves <layer>|none] [--json] [--progress]
//! ```
//!
//! `<month>` is a year and month (`2003-06`), a layer's id or a patch's name ([`months`]). The world
//! is the `world.toml` of the working directory unless `--world` names another.
//!
//! The month's base pair, captures and world databases are looked for on this computer and fetched
//! when they aren't here ([`files`]); what can't be had is said, all of it, before anything is
//! fetched or built. The month is then built in the folder with the configuration its server starts
//! on and a README of how to start it and join ([`folder`]).
//!
//! `--rows` names a folder with every row of the month, as another program (the world editor) folded
//! and changed them ([`empyrean_world_db::month`]): the month is hosted with these, and the world's
//! own rows are neither read nor checked. That takes seconds where they take minutes, and a month
//! made again in its folder keeps its data files. What the rows name that the month doesn't have is
//! listed in its folder; with `--unchanged`, the same month's rows as they were before the change, a
//! name missing only now refuses it ([`super::names`]). `--json` has the last line say how its server is
//! started and joined, for a program; `--progress` has a line of JSON say each step on the way
//! ([`crate::steps`]).
//!
//! The textures, models, looks and land the world brings of its own are laid over the month's data
//! files ([`super::own`]), so Dereth clients are sent them; a retail client is sent them over the last
//! retail files alone, and no data file of another month.
//! `--artwork` names a folder with packs of them that aren't saved yet, each in place of the world's
//! own pack of that name ([`dereth_artwork::own`]).
//!
//! Every client draws its interface from the end-of-retail data files, whatever the month.
//! `--end-of-retail` only says, as a line of JSON, whether this computer has them or the month is built
//! over them and so brings them: a program that is to start a client asks that before the month is
//! downloaded and built. Nothing is written.
//!
//! `--serves` is for a folder another program keeps a world in, as the launcher does: the layer that
//! world serves, or `none` while it has served nothing. The month is hosted there by the same rules
//! as in a folder of this command's own.
//!
//! A world on a land of its own is played on that land, laid over the end-of-retail files: it is built
//! before, by the launcher's Library, and is looked for beside the data files. Such a month's server
//! reads it where it is.
//!
//! Hosting a month in a folder that already hosts one moves the world on to it. The new month's data
//! files are written as a revision of those the folder served, so a returning player's client is
//! sent what changed; a month over another base pair starts afresh, under a key of its own. Once a
//! server has made characters there, they are backed up first and checked against the new world as
//! its server will check them, and for owned houses it doesn't have ([`super::cutover`]). An earlier
//! month is refused, since nothing undoes what a later one did to a character. Whatever fails, the folder still serves the month it did.

use std::hash::{BuildHasher as _, Hasher as _};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use dereth_dat::ModernDat;
use dereth_datfetch::files::Net;
use dereth_datfetch::{disk, Catalogue};
use dereth_primitives::ContainerEra;
use empyrean_common::backups;
use empyrean_store::upgrade::{self, UpgradePolicy};
use empyrean_world_db::closure::Dats;

use dereth_artwork::own::Own;

use super::borrow;
use super::names::{self, Missing, Stop};
use super::own;
use super::stage::Stage;
use crate::steps::{self, Steps};
use files::{Need, Places};
use folder::{Hosted, Joining, Record, Setting, BACKUPS, CONFIG, MONTHS, README, RECORD};
use months::{Month, Pair};

mod files;
pub(crate) mod folder;
mod months;
#[cfg(test)]
mod tests;

const USAGE: &str = "usage: empyrean-import world host --list [--world <world.toml>]\n       empyrean-import world host <month> --end-of-retail [--world <world.toml>] [--dats <folder>]... [--keep <folder>]\n       empyrean-import world host <month> --out <folder> [--world <world.toml>] [--name <world name>] [--listen <address>[:<port>]] [--dats <folder>]... [--captures <folder>]... [--dumps <folder>] [--keep <folder>] [--offline] [--rows <folder> [--unchanged <folder>]] [--artwork <folder>] [--serves <layer>|none] [--json] [--progress]";

/// The end-of-retail set's id in the archive's list: the Dereth client draws its interface from
/// these files whatever the month.
const END_OF_RETAIL: &str = "end-of-retail";

/// The set of February 2005: the Dereth client draws its classic interface from these files on a
/// month drawn from the later ones.
const INFILTRATION: &str = "infiltration";

/// What to host, and where.
#[derive(Debug, Clone, Default)]
struct Options {
    world: PathBuf,
    month: String,
    out: PathBuf,
    /// The world's name, when the person gives one.
    name: Option<String>,
    /// Where the server listens, when the person says.
    listen: Option<SocketAddr>,
    /// Every row of the month, when another program folded and changed them.
    rows: Option<PathBuf>,
    /// The same rows before a person changed them.
    unchanged: Option<PathBuf>,
    /// The world's own artwork that isn't saved yet.
    artwork: Option<PathBuf>,
    /// What the world another program keeps in the folder serves: a layer, or [`folder::NOTHING`].
    serves: Option<String>,
    /// A program asks: the last line says how to start and join it, as JSON, or how much a download
    /// of what is missing brings.
    json: bool,
    /// A program asks: a line of JSON says each step.
    progress: bool,
}

/// `world host ...`.
pub(super) fn run(args: &[String]) -> Result<bool, String> {
    let mut places = Places::here(&|name| std::env::var_os(name))?;
    match asked(args, &mut places)? {
        Asked::List(world) => {
            for m in months::read(&world)? {
                println!("{}", m.line());
            }
        }
        Asked::EndOfRetail { world, month } => {
            let has = has_end_of_retail(&world, &month, &places, &Catalogue::built_in())?;
            println!("{}", serde_json::json!({ "end_of_retail": has }));
        }
        Asked::Host(o) => {
            let steps = if o.progress {
                Steps::to(|line| println!("{line}"))
            } else {
                Steps::default()
            };
            let net = files::Https::new();
            match host(&o, &places, &Catalogue::built_in(), &net, &steps) {
                Ok(said) => println!("{said}"),
                Err(Stop::NewNames(said)) => {
                    eprintln!("{said}");
                    return Ok(false);
                }
                Err(Stop::Lacks(said, bytes)) => {
                    if let Some(bytes) = bytes.filter(|_| o.json) {
                        println!("{}", serde_json::json!({ "missing": { "bytes": bytes } }));
                    }
                    return Err(said);
                }
                Err(Stop::Why(why)) => return Err(disk::plainly(&why, &o.out)),
            }
        }
    }
    Ok(true)
}

/// What the command line asks.
#[derive(Debug)]
enum Asked {
    /// Name every month of a world.
    List(PathBuf),
    /// Say whether a client has the files of its interface for a month.
    EndOfRetail {
        world: PathBuf,
        month: String,
    },
    Host(Box<Options>),
}

/// Read the command line; the folders it names are looked in before those of `places`.
fn asked(args: &[String], places: &mut Places) -> Result<Asked, String> {
    let mut o = Options {
        world: PathBuf::from("world.toml"),
        ..Options::default()
    };
    // The configuration and the README name folders, so they are known from anywhere.
    let absolute = |named: String| std::path::absolute(&named).map_err(|e| format!("{named}: {e}"));
    let (mut month, mut out, mut list, mut end_of_retail) = (None, None, false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--world" => o.world = value()?.into(),
            "--out" => out = Some(absolute(value()?)?),
            "--name" => o.name = Some(value()?),
            "--listen" => o.listen = Some(folder::listen(&value()?)?),
            "--rows" => o.rows = Some(value()?.into()),
            "--unchanged" => o.unchanged = Some(value()?.into()),
            "--artwork" => o.artwork = Some(value()?.into()),
            "--dats" => places.dats.push(absolute(value()?)?),
            "--captures" => places.captures.push(value()?.into()),
            "--dumps" => places.dumps = Some(value()?.into()),
            "--keep" => places.fetched = absolute(value()?)?,
            "--offline" => places.offline = true,
            "--serves" => o.serves = Some(value()?),
            "--json" => o.json = true,
            "--progress" => o.progress = true,
            "--list" => list = true,
            "--end-of-retail" => end_of_retail = true,
            _ if a.starts_with('-') || month.is_some() => return Err(USAGE.into()),
            _ => month = Some(a.clone()),
        }
    }
    if list {
        return Ok(Asked::List(o.world));
    }
    if let Some(month) = month.take_if(|_| end_of_retail) {
        return Ok(Asked::EndOfRetail {
            world: o.world,
            month,
        });
    }
    let (Some(month), Some(out)) = (month, out) else {
        return Err(USAGE.into());
    };
    if o.unchanged.is_some() && o.rows.is_none() {
        return Err("--unchanged needs --rows".into());
    }
    o.month = month;
    o.out = out;
    Ok(Asked::Host(Box::new(o)))
}

/// Host the month `o` names in its folder, each step told to `steps`; what to do next, for the
/// person.
fn host(
    o: &Options,
    places: &Places,
    catalogue: &Catalogue,
    net: &dyn Net,
    steps: &Steps,
) -> Result<String, Stop> {
    let months = months::read(&o.world)?;
    let month = months::find(&months, &o.month)?;
    if let Some(moved) = months::moved(&o.world)? {
        eprintln!("{moved}");
    }
    // Looked at before it is held, so that nothing is written in a folder of something else.
    let serves = o.serves.as_deref();
    folder::read(&o.out, serves)?;
    let _held = folder::hold(&o.out)?;
    let hosted = folder::read(&o.out, serves)?;
    if let Some(h) = &hosted {
        may_move(&months, month, h, &o.out)?;
    }
    // Rows that are given have what the world databases say in them already.
    let without = o.rows.as_ref().map(|_| Month {
        pins: Vec::new(),
        ..month.clone()
    });
    let month = without.as_ref().unwrap_or(month);
    // That is nothing a file could be got for.
    if month.pair.is_none() {
        return Err(files::unsaid(month).into());
    }
    let own = own::of(&o.world, o.artwork.as_deref())?;
    let own = if month.land.is_some() {
        if !own.is_empty(&month.id) {
            println!("The world's own textures, models, looks and land are in the files that Lyceum built. Build it again after a change to them.");
        }
        Own::default()
    } else {
        own.check(&month.id).map_err(|e| e.to_string())?;
        own
    };
    let month = &(month.clone()).borrowing(borrow::files(&own, &month.id));
    let needs = files::look(month, places, catalogue).map_err(|lacks| {
        let said = lacks.said.join("\n  ");
        let said = format!("{} can't be hosted yet:\n  {said}", month.id);
        Stop::Lacks(said, lacks.bytes)
    })?;
    println!("{} ({}), {}", month.title, month.id, month.date);
    if let Need::Here(dir) = &needs.pair {
        println!("Base data files: {}", dir.display());
    }
    if let Some(dir) = &needs.land {
        println!("The world's own land: {}", dir.display());
    }
    let files = needs.get(month, places, net, steps)?;
    let pair = month.pair.ok_or("no base pair")?;
    let base = files::pair_files(&files.pair, pair)
        .ok_or_else(|| format!("{}: the base data files are gone", files.pair.display()))?;
    // The language file a later pair comes with, for a month that has its own pictures.
    let language = ModernDat::Local.in_dir(&files.pair);
    let mut base = base.to_vec();
    base.extend(language.is_file().then_some(language));
    base.extend(files.sets.clone());

    let made = Made::new(&o.out, month, hosted.as_ref())?;
    if !made.fresh {
        steps.begin(steps::BACKING_UP);
    }
    let backup = made.back_up(hosted.as_ref())?;
    println!("Building the month's world ...");
    steps.begin(steps::BUILDING);
    // Files made for the same month by the same recipe, without the same pictures, are the same.
    let has_own = !own.is_empty(&month.id);
    let recipe = month.built_by(
        &|sha256| files.captures.contains_key(sha256),
        own.digest(&month.id).as_deref(),
    );
    let again = |h: &&Hosted| {
        let same = |r: &Record| r.layer == month.id && r.recipe == recipe;
        o.rows.is_some() && h.record.as_ref().is_some_and(same)
    };
    // A month over the pair the folder already serves follows on from its files, so a returning
    // player is sent what changed. Another pair is another world to the client.
    let follows = hosted
        .as_ref()
        .filter(|h| h.pair().is_some_and(|had| pair.serves(had)) && (!made.fresh || again(h)));
    let key = follows
        .and_then(|h| h.record.as_ref())
        .map(|r| r.world_key.clone())
        .filter(|k| !k.is_empty())
        .unwrap_or_else(new_key);
    let stage = Stage::new(
        made.month.clone(),
        key.clone(),
        // A land of the world's own isn't one of this folder's files: nothing is made over it.
        follows
            .and_then(|h| h.overlay.clone())
            .filter(|_| month.land.is_none()),
        backup.clone(),
        own,
    )?;
    let capture = |id: &str| files.captures.get(id).cloned();
    let mut dats = Dats::of_files(&base)?;
    // The month's own rows are checked on the land as its server serves it: with what the world lays
    // over it, such as the dungeons it brings. Rows that are given aren't checked.
    let laid = match (&files.land, &o.rows) {
        (Some(land), None) => {
            let c = super::served_content(&o.world, Some(&month.id), places.dumps.as_deref())?;
            Some(super::ServedLand::lay(&c, &files.pair, land)?)
        }
        _ => None,
    };
    if let Some(laid) = &laid {
        dats = dats.with_land(&laid.dir);
    }
    let (content, features, id) = if let Some(rows) = &o.rows {
        let built = follows.filter(again).and_then(|h| h.overlay.clone());
        let from = (built.as_deref(), catalogue, &dats);
        let (c, f, id) = stage.given(&o.world, &month.id, rows, from, &capture)?;
        (c, f, Some(id))
    } else {
        let dumps = places.dumps.as_deref();
        let (c, f) = stage.month(&o.world, &month.id, dumps, catalogue, dats, &capture)?;
        (c, f, None)
    };
    let missing = if o.rows.is_some() {
        let unchanged = o.unchanged.as_ref();
        let before = unchanged.map(|rows| || names::month(&o.world, &month.id, rows));
        Some(Missing::of(&content, before)?)
    } else {
        None
    };
    let list = missing.as_ref().and_then(|m| m.list(&content));
    if let Some(list) = &list {
        stage.write(names::LIST, list)?;
    }
    let pack = super::pack_at(&o.world, &month.id, &content, id)?;
    let record = Record {
        layer: month.id.clone(),
        title: month.title.clone(),
        world_key: key,
        portal: pair.portal,
        cell: pair.cell,
        recipe,
        systems: features.iter().map(|(s, on)| (s.to_owned(), on)).collect(),
    };
    let record_text = serde_json::to_string_pretty(&record).map_err(|e| e.to_string())? + "\n";
    stage.write(RECORD, &record_text)?;
    if backup.is_some() {
        steps.begin(steps::CHECKING);
    }
    stage.publish(pack.bytes())?;
    if let Some(missing) = missing.filter(|_| list.is_some()) {
        println!("{}", missing.said(&content, &made.month.join(names::LIST)));
    }

    // Named from the server's folder when it is the month's own, and where it is when it isn't.
    let overlay = match &files.land {
        Some(land) => Some(land.display().to_string()),
        None => (made.month.join(super::stage::OVERLAY).is_dir())
            .then(|| format!("{MONTHS}/{}/{}", made.name, super::stage::OVERLAY)),
    };
    let retail = overlay.is_some() && month.has_last_files(catalogue);
    let text = folder::configure(
        hosted.as_ref(),
        &Setting {
            month,
            era: content.era,
            folder: &made.name,
            overlay: overlay.as_deref(),
            retail,
            pair: &files.pair,
            name: o.name.as_deref(),
            listen: o.listen,
        },
    )?;
    folder::replace(&o.out, CONFIG, &text)?;
    made.keep(hosted.as_ref());
    let config = folder::parse(&text)?;
    let network = &config.server.network;
    let join = Joining {
        at: folder::address(network)?,
        era: content.era,
        own: has_own,
        retail,
        features,
        modern: set_folder(places, catalogue, END_OF_RETAIL, pair, &files.pair),
        classic: if content.era.container_era() == ContainerEra::Classic {
            Some(files.pair.clone())
        } else {
            set_folder(places, catalogue, INFILTRATION, pair, &files.pair)
        },
    };
    let name = &config.server.world_name;
    // Another program's world is started and joined its own way.
    if serves.is_none() {
        let readme = folder::readme(&o.out, month, &files.pair, name, &join);
        folder::replace(&o.out, README, &readme)?;
    }
    if o.json {
        return Ok(join.json(&o.out).to_string());
    }
    let moved = match (&hosted, &backup) {
        (Some(h), Some(b)) => {
            let was = h.record.as_ref().map_or("", |r| r.layer.as_str());
            let what = if was == month.id {
                "Made again".to_owned()
            } else {
                format!("Moved on from {was}")
            };
            format!(
                "\n{what}. The characters as they were are in {}.",
                b.display()
            )
        }
        _ => String::new(),
    };
    Ok(format!(
        "{name} is ready in {}.{moved}\n\nStart the server:\n  {}\n\nJoin it at {} with the Dereth launcher (Worlds, Add world), or as {} says.",
        o.out.display(),
        folder::server_command(&o.out),
        join.address(),
        o.out.join(README).display(),
    ))
}

/// Whether a client has the end-of-retail files for the month `asked` of the world `world`, as
/// [`host`] finds once it is made: they are on this computer, or the month is built over them.
fn has_end_of_retail(
    world: &Path,
    asked: &str,
    places: &Places,
    catalogue: &Catalogue,
) -> Result<bool, String> {
    let months = months::read(world)?;
    let month = months::find(&months, asked)?;
    let pair = month.pair.ok_or_else(|| files::unsaid(month))?;
    // Where the month's own pair will be doesn't matter here.
    let found = set_folder(places, catalogue, END_OF_RETAIL, pair, Path::new(""));
    Ok(found.is_some())
}

/// Whether the folder `out`, hosting `h`, may host `month`.
fn may_move(months: &[Month], month: &Month, h: &Hosted, out: &Path) -> Result<(), String> {
    if folder::running(out) {
        return Err(format!(
            "The server of {} is running. Type exit in its window, then run this again.",
            out.display()
        ));
    }
    let (Some(_), Some(was)) = (&h.shard, &h.record) else {
        return Ok(());
    };
    let from = months::place(months, &was.layer).ok_or_else(|| {
        format!(
            "{} hosts {}, which this world doesn't have, and it has characters. Name another folder with --out.",
            out.display(),
            was.layer
        )
    })?;
    if months::place(months, &month.id) < Some(from) {
        return Err(format!(
            "{} has characters who have reached {}, and they can't go back to {}. Host it in another folder.",
            out.display(),
            was.layer,
            month.id
        ));
    }
    Ok(())
}

/// The folder of the archive's set `id`, when its files are on this computer: `dir`, the folder of
/// the month's base pair `pair`, for a month over them.
fn set_folder(
    places: &Places,
    catalogue: &Catalogue,
    id: &str,
    pair: Pair,
    dir: &Path,
) -> Option<PathBuf> {
    let wanted = files::pair_of(catalogue.set(id)?)?;
    if wanted.serves(pair) {
        return Some(dir.to_path_buf());
    }
    places.pair(wanted)
}

/// A key no other hosted world has: a player's client keeps each world's data files by its key, so
/// two worlds of one key at one address would leave it with the wrong ones.
fn new_key() -> String {
    // The standard library seeds each of these from the system's random numbers.
    let random = std::collections::hash_map::RandomState::new();
    format!("month-{:016x}", random.build_hasher().finish())
}

/// Remove the files SQLite leaves beside a database it only read: a log with nothing in it, and
/// the log's index.
fn alone(database: &Path) {
    let beside = |suffix: &str| {
        let mut path = database.as_os_str().to_owned();
        path.push(suffix);
        PathBuf::from(path)
    };
    let log = beside("-wal");
    if std::fs::metadata(&log).is_ok_and(|m| m.len() > 0) {
        return;
    }
    let _ = std::fs::remove_file(log);
    let _ = std::fs::remove_file(beside("-shm"));
}

/// The new month's place in the folder, and what a build that fails takes away again.
struct Made {
    out: PathBuf,
    /// Its folder's name under [`MONTHS`]: its layer's, numbered when that is taken.
    name: String,
    month: PathBuf,
    /// Whether the folder has no characters yet, so nothing there is carried on.
    fresh: bool,
    /// Whether it hosted nothing before.
    new: bool,
    layer: String,
    /// Set once the folder serves the month.
    kept: std::cell::Cell<bool>,
    backup: std::cell::OnceCell<PathBuf>,
}

impl Made {
    fn new(out: &Path, month: &Month, hosted: Option<&Hosted>) -> Result<Self, String> {
        let months = out.join(MONTHS);
        let name = std::iter::once(month.id.clone())
            .chain((2..).map(|n| format!("{}-{n}", month.id)))
            .find(|n| !months.join(n).exists())
            .ok_or("no name is left for the month's folder")?;
        Ok(Self {
            out: out.to_path_buf(),
            month: months.join(&name),
            name,
            fresh: hosted.is_none_or(|h| h.shard.is_none()),
            new: hosted.is_none(),
            layer: month.id.clone(),
            kept: false.into(),
            backup: std::cell::OnceCell::new(),
        })
    }

    /// Copy the characters aside, when there are any: the copy the new world is checked against.
    fn back_up(&self, hosted: Option<&Hosted>) -> Result<Option<PathBuf>, String> {
        let Some(shard) = hosted.and_then(|h| h.shard.as_ref()) else {
            return Ok(None);
        };
        let dir = self.out.join(BACKUPS);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        // An older copy goes only once this move is made ([`Made::keep`]).
        let policy = UpgradePolicy {
            backup_dir: Some(dir),
            keep_backups: usize::MAX,
        };
        let copy = upgrade::snapshot(shard, &format!("before-{}", self.layer), &policy)?;
        Ok(Some(self.backup.get_or_init(|| copy).clone()))
    }

    /// The folder serves the month: keep it and the one before it, which its server may go back to
    /// with the backup, and the newest backups.
    fn keep(&self, hosted: Option<&Hosted>) {
        self.kept.set(true);
        if let Some(copy) = self.backup.get() {
            alone(copy);
        }
        let before = hosted.map(|h| h.month.as_path());
        let months = std::fs::read_dir(self.out.join(MONTHS));
        for old in months.into_iter().flatten().flatten().map(|e| e.path()) {
            if old != self.month && Some(old.as_path()) != before {
                let _ = std::fs::remove_dir_all(old);
            }
        }
        if let Some(shard) = hosted.and_then(|h| h.shard.as_ref()) {
            let dir = self.out.join(BACKUPS);
            backups::prune(shard, Some(&dir), backups::KEEP_BACKUPS);
        }
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        if self.kept.get() {
            return;
        }
        let _ = std::fs::remove_dir_all(&self.month);
        if let Some(copy) = self.backup.get() {
            alone(copy);
            let _ = std::fs::remove_file(copy);
            // Only when this made it: a folder with anything in it stays.
            let _ = std::fs::remove_dir(self.out.join(BACKUPS));
        }
        if self.new {
            let _ = std::fs::remove_dir(self.out.join(MONTHS));
            let _ = std::fs::remove_dir(&self.out);
        }
    }
}
