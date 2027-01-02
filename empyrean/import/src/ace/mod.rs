//! `empyrean-import ace`: an ACE server moved to Empyrean.
//!
//! ```text
//! empyrean-import ace --auth <dump.sql> --shard <dump.sql> --world <dump.sql> [--config <Config.js>]
//!             --check | --out <new folder> [--yes] [--report <file>] [--name <world name>]
//!             [--listen <address>[:<port>]] [--dats <folder>] [--releases <folder>] [--offline]
//!             [--json] [--progress]
//! ```
//!
//! The three dumps are those of ACE's databases, by `mysqldump` or `mariadb-dump`; one file may hold
//! them all. Without them, `--config` says where the databases are, and they are dumped from there.
//! ACE's databases are only ever read.
//!
//! `--check` makes nothing and says what would move: how much of it, what the operator changed in the
//! world and the settings, what stays behind, and what somebody would lose. `--out` makes a folder a
//! server starts from: `empyrean.toml`, `world.pack`, `auth.db`, `shard.db`, `world.sql` (the world's
//! dump, which the in-game content commands and a later release build on) and the report. It appears
//! once it is whole. What somebody would lose stops it, unless `--yes` says to go on.
//!
//! `--json` ends with the report as one line of JSON, also when something needs a yes: `counts`,
//! `world`, `settings`, `stays_behind`, `needs`, `warnings`,
//! `loose_ends`, `port`, and `folder`, which is null
//! while nothing is made. `--progress` says each step as a line of JSON ([`crate::steps`]).
//!
//! The exit status is 0 when it is done, 1 when something needs a yes first, and 2 for an error.

mod config;
mod dump;
mod report;
mod settings;
mod world;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dereth_dat::locate::{holds_classic_dats, holds_modern_dats};
use empyrean_common::master_configuration::MasterConfiguration;
use empyrean_common::toml_config;
use empyrean_content::import::players::moved::{Moved, RenamedCharacter, Setting};
use empyrean_content::import::players::{tables, Players, Reader, Why};
use empyrean_content::import::world_rows::WORLD_TABLES;
use empyrean_store::saved_placements;
use serde_json::json;

use crate::steps::Steps;
use crate::world::host::folder;
use crate::world::restores::Scratch;
use config::AceConfig;
use dump::Dumps;
use report::{many, Counts, Need, Report, Table};

const USAGE: &str = "usage: empyrean-import ace --auth <dump.sql> --shard <dump.sql> --world <dump.sql> [--config <Config.js>] --check [--report <file>]\n       empyrean-import ace --auth <dump.sql> --shard <dump.sql> --world <dump.sql> [--config <Config.js>] --out <new folder> [--yes] [--name <world name>] [--listen <address>[:<port>]] [--dats <folder>]\n       both: [--releases <folder>] [--offline] [--json] [--progress]";

/// The files of a folder made.
const PACK: &str = "world.pack";
const AUTH: &str = "auth.db";
const SHARD: &str = "shard.db";
const WORLD_SQL: &str = "world.sql";
const CONFIG: &str = "empyrean.toml";
const REPORT: &str = "moved-from-ace.txt";

#[derive(Debug, Default)]
struct Options {
    auth: Option<PathBuf>,
    shard: Option<PathBuf>,
    world: Option<PathBuf>,
    config: Option<PathBuf>,
    /// Where to make the server's folder; none for a check.
    out: Option<PathBuf>,
    yes: bool,
    report: Option<PathBuf>,
    name: Option<String>,
    listen: Option<SocketAddr>,
    dats: Option<PathBuf>,
    releases: Option<PathBuf>,
    offline: bool,
    json: bool,
    progress: bool,
}

pub fn run(args: &[String]) -> ExitCode {
    let done = asked(args).and_then(|o| {
        let steps = if o.progress {
            Steps::to(|line| println!("{line}"))
        } else {
            Steps::default()
        };
        move_server(&o, &steps)
    });
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("empyrean-import ace: {e}");
            ExitCode::from(2)
        }
    }
}

fn asked(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut check = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        let absolute =
            |named: String| std::path::absolute(&named).map_err(|e| format!("{named}: {e}"));
        match a.as_str() {
            "--auth" => o.auth = Some(value()?.into()),
            "--shard" => o.shard = Some(value()?.into()),
            "--world" => o.world = Some(value()?.into()),
            "--config" => o.config = Some(value()?.into()),
            "--out" => o.out = Some(absolute(value()?)?),
            "--report" => o.report = Some(value()?.into()),
            "--name" => o.name = Some(value()?),
            "--listen" => o.listen = Some(folder::listen(&value()?)?),
            "--dats" => o.dats = Some(absolute(value()?)?),
            "--releases" => o.releases = Some(value()?.into()),
            "--check" => check = true,
            "--yes" => o.yes = true,
            "--offline" => o.offline = true,
            "--json" => o.json = true,
            "--progress" => o.progress = true,
            _ => return Err(format!("{a}?\n{USAGE}")),
        }
    }
    if check == o.out.is_some() {
        return Err(format!("give one of --check and --out\n{USAGE}"));
    }
    let given = [&o.auth, &o.shard, &o.world].map(Option::is_some);
    if given.contains(&false) && (o.config.is_none() || given.contains(&true)) {
        return Err(format!(
            "give all three dumps, or --config alone to have them made\n{USAGE}"
        ));
    }
    Ok(o)
}

/// Checks the server, or moves it; false when something needs a yes first.
fn move_server(o: &Options, steps: &Steps) -> Result<bool, String> {
    let ace = o.config.as_deref().map(AceConfig::read).transpose()?;
    let work = match &o.out {
        Some(out) => beside(out)?,
        None => Scratch::fresh(),
    };
    let dir = &work.0;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut running = false;
    let dumps = match (&o.auth, &o.shard, &o.world, &ace) {
        (Some(auth), Some(shard), Some(world), _) => Dumps {
            auth: auth.clone(),
            shard: shard.clone(),
            world: world.clone(),
        },
        (_, _, _, Some(ace)) => {
            let into = dir.join("dumps");
            std::fs::create_dir(&into).map_err(|e| format!("{}: {e}", into.display()))?;
            let at = &ace.settings.config.server.network;
            running = u16::try_from(at.port).is_ok_and(|p| dump::is_running(&at.host, p));
            dump::dump(&ace.databases, &ace.folder, &into, steps)?
        }
        _ => return Err(USAGE.to_owned()),
    };
    // Only what the server starts from is in here.
    let ready = dir.join("ready");
    std::fs::create_dir(&ready).map_err(|e| format!("{}: {e}", ready.display()))?;

    let mut report = look(o, ace.as_ref(), &dumps, &ready, steps)?;
    if running {
        report.warnings.insert(
            0,
            "ACE seems to be running still: what its players did in the last minutes may not be in \
             its databases yet"
                .to_owned(),
        );
    }
    report.warnings.extend(no_dats(o, ace.as_ref()));
    let text = report.text();
    if let Some(file) = &o.report {
        std::fs::write(file, &text).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    print!("{}", report.summary());
    if report.summary() != text {
        match (&o.report, &o.out) {
            (Some(file), _) => {
                println!("\nEach change to the world is listed in {}", file.display())
            }
            (None, None) => println!("\n--report <file> writes this with each change to the world"),
            (None, Some(_)) => {}
        }
    }
    let Some(out) = &o.out else {
        if o.json {
            println!("{}", report.json(None));
        }
        return Ok(true);
    };
    if !report.needs.is_empty() && !o.yes {
        if o.json {
            println!("{}", report.json(None));
        }
        eprintln!(
            "\nNothing was made: {} first. Run it again with --yes to go on all the same.",
            many(
                report.needs.len() as u64,
                "thing needs your yes",
                "things need your yes"
            )
        );
        return Ok(false);
    }

    steps.begin("writing");
    let config = configure(o, ace.as_ref());
    let write = |name: &str, text: &str| {
        let file = ready.join(name);
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))
    };
    write(CONFIG, &config)?;
    write(REPORT, &text)?;
    let world_sql = ready.join(WORLD_SQL);
    std::fs::copy(&dumps.world, &world_sql).map_err(|e| format!("{}: {e}", world_sql.display()))?;
    crate::world::stage::publish(&ready, out)?;
    println!("\n{} is ready. Start the server with", out.display());
    println!(
        "  empyrean-server --config \"{}\"",
        out.join(CONFIG).display()
    );
    println!("Leave ACE off from now on: what its players do there doesn't come along.");
    if o.json {
        println!("{}", report.json(Some(out)));
    }
    Ok(true)
}

/// A folder to work in beside `out`, which may exist if it is empty.
fn beside(out: &Path) -> Result<Scratch, String> {
    let why = |e: std::io::Error| format!("{}: {e}", out.display());
    if out.try_exists().map_err(why)? {
        let mut inside = std::fs::read_dir(out).map_err(why)?;
        if inside.next().is_some() {
            return Err(format!(
                "{} isn't empty. Name a new folder: a move never changes a server that is there",
                out.display()
            ));
        }
    }
    let parent = out.parent().ok_or("--out needs a folder's name")?;
    let dir = parent.join(format!(".empyrean-ace-{}", std::process::id()));
    if dir.exists() {
        return Err(format!("{} is in the way", dir.display()));
    }
    Ok(Scratch(dir))
}

/// What to do about the game's data files when they aren't where the server will look for them.
fn no_dats(o: &Options, ace: Option<&AceConfig>) -> Option<String> {
    let there = |d: &Path| holds_modern_dats(d) || holds_classic_dats(d);
    let said = ace.map(|a| Path::new(&a.settings.config.server.dat_files_directory));
    let Some(dats) = o.dats.as_deref().or(said) else {
        let what = "Name the folder of the game's data files with --dats: the server doesn't start without them";
        return Some(what.to_owned());
    };
    (!there(dats)).then(|| {
        format!(
            "The game's data files aren't in {}. Name their folder with --dats: the server doesn't start without them",
            dats.display()
        )
    })
}

/// The server's configuration: ACE's own where there is one.
fn configure(o: &Options, ace: Option<&AceConfig>) -> String {
    let mut c: MasterConfiguration = ace.map(|a| a.settings.config.clone()).unwrap_or_default();
    let s = &mut c.server;
    if let Some(name) = &o.name {
        s.world_name.clone_from(name);
    }
    if let Some(at) = o.listen {
        s.network.host = at.ip().to_string();
        s.network.port = at.port().into();
    }
    if let Some(dats) = &o.dats {
        s.dat_files_directory = dats.display().to_string();
    }
    if let Ok(port) = u16::try_from(s.network.port) {
        s.status_address = folder::status_address(port);
    }
    s.world_pack_path = format!("./{PACK}");
    s.world_base_sql = format!("./{WORLD_SQL}");
    s.world_overlay_path = "./overlay.sqlite".to_owned();
    c.database.shard_db_path = format!("./{SHARD}");
    c.database.auth_db_path = format!("./{AUTH}");
    let mut note = format!("Made by `empyrean-import ace`. {REPORT} says what moved.");
    if let Some(dropped) = ace.map(|a| &a.settings.dropped).filter(|d| !d.is_empty()) {
        note.push_str("\nSettings of ACE's Config.js that Empyrean doesn't have:");
        for d in dropped {
            note.push_str(&format!("\n  {}: {}", d.key, d.why));
        }
    }
    toml_config::to_toml_string_with_note(&c, Some(&note))
}

/// Reads everything into `ready` and says what was found. The names that clash have their new ones
/// by then, and the settings at a default are out of the shard.
fn look(
    o: &Options,
    ace: Option<&AceConfig>,
    dumps: &Dumps,
    ready: &Path,
    steps: &Steps,
) -> Result<Report, String> {
    let plain = |e: &dyn std::fmt::Display| e.to_string();
    let (auth, shard, pack) = (ready.join(AUTH), ready.join(SHARD), ready.join(PACK));
    let mut reader = Reader::create(&auth, &shard).map_err(|e| plain(&e))?;
    let mut files = vec![(&dumps.auth, "reading-accounts")];
    if dumps.shard != dumps.auth {
        files.push((&dumps.shard, "reading-characters"));
    }
    for (file, step) in files {
        let from = world::open(file, steps.reading(step))?;
        reader
            .read(&file.display().to_string(), from)
            .map_err(|e| plain(&e))?;
    }
    steps.begin("sorting-characters");
    let players = reader.finish().map_err(|e| plain(&e))?;
    let world = world::read(&dumps.world, &pack, steps)?;
    let from = world::Releases {
        folder: o.releases.as_deref(),
        offline: o.offline,
    };
    let changes = world::changes(&world, &pack, &from, steps);

    steps.begin("checking");
    let mut moved = Moved::open(&auth, &shard).map_err(|e| plain(&e))?;
    let totals = moved.totals().map_err(|e| plain(&e))?;
    let renamed = moved.rename(&players.same_names).map_err(|e| plain(&e))?;
    let settings = settings::sort(moved.settings().map_err(|e| plain(&e))?);
    moved.forget(&settings.defaults).map_err(|e| plain(&e))?;

    let mut r = Report {
        world_name: ace.map(|a| a.settings.config.server.world_name.clone()),
        port: ace.map(|a| a.settings.config.server.network.port),
        counts: Counts {
            accounts: totals.accounts,
            characters: totals.characters,
            items: totals.items,
            houses: totals.houses,
            allegiances: totals.allegiances,
            deleted_characters: totals.deleted_characters,
        },
        ..Report::default()
    };
    r.world.release = world.release.as_ref().map(world::Release::name);
    // ACE-World has such houses of its own, which are no news to the operator.
    let mut published = BTreeMap::new();
    match changes {
        Ok(c) => {
            r.world.changes = Some(c.count);
            r.changes = c.listed;
            published = c.without_boot_spot;
        }
        Err(why) => r.world.changes_unknown = Some(why),
    }
    let said = |c: settings::Chosen| report::Setting {
        name: c.name,
        value: value(&c.value),
        default: value(&c.default),
    };
    r.settings = settings.changed.into_iter().map(said).collect();
    r.new_defaults = settings.other_default.into_iter().map(said).collect();

    if let Some(folder) = ace.map(|a| &a.mods) {
        r.stays_behind.mods = mods(folder);
        if r.stays_behind.mods.is_none() {
            r.stays_behind.mods_sought = Some(folder.display().to_string());
        }
    }
    stays_behind(&mut r, &players, &world.imported);
    for (name, value) in &settings.unknown {
        let line = format!("The setting {name} = {value}, which Empyrean doesn't have");
        r.stays_behind.other.push(line);
    }

    if players.before_october_2021 || ace.and_then(AceConfig::is_up_to_date) == Some(false) {
        r.needs.push(old_ace());
    } else if ace.is_none() {
        r.warnings.push(
            "Without ACE's Config.js there is no telling how old the ACE was. If it wasn't the \
             newest, see section 7.1 of SETUP.md first"
                .to_owned(),
        );
    }
    for dump in &players.without_end {
        r.needs.push(cut_short(dump));
    }
    if !world::is_whole(&dumps.world)? {
        r.needs.push(cut_short(&dumps.world.display().to_string()));
    }
    names_that_change(&mut r, &players, renamed);
    let alone = moved.without_account().map_err(|e| plain(&e))?;
    if !alone.is_empty() {
        r.needs.push(Need::new(
            "no-account",
            format!(
                "{} whose account isn't in the accounts' dump: {}",
                many(alone.len() as u64, "character", "characters"),
                some(alone.iter().map(|(_, name)| name.clone()))
            ),
            "They move, but nobody can log in to them. Are the two dumps of the same server?"
                .to_owned(),
        ));
    }
    drop(moved);

    let saved = saved_placements::read(&shard).map_err(|e| plain(&e))?;
    let placed = |guid: u32| {
        (world.content)
            .get_landblock_instance_by_guid(guid)
            .map(|i| i.weenie_class_id)
    };
    houses_lost(&mut r, &saved, &placed);
    left_out(&mut r, &players);

    for (class, at) in &world.without_boot_spot {
        if !published.contains_key(class) {
            r.warnings.push(format!(
                "The house at {at} has no boot spot: nobody can be turned out of it"
            ));
        }
    }

    let moved = Moved::open(&auth, &shard).map_err(|e| plain(&e))?;
    let adrift = moved.adrift().map_err(|e| plain(&e))?;
    if adrift > 0 {
        r.loose_ends.push(format!(
            "{} inside something that isn't there any more. Nobody could reach them in ACE either",
            many(adrift, "item is", "items are")
        ));
    }
    let mut unknown = (0, Vec::new());
    for (class, n) in moved.made_from().map_err(|e| plain(&e))? {
        if world.content.get_weenie(class).is_none() {
            unknown.0 += n;
            unknown.1.push(class.to_string());
        }
    }
    if unknown.0 > 0 {
        r.loose_ends.push(format!(
            "{} of a kind this world doesn't have: {}. They move as they are",
            many(unknown.0, "item is", "items are"),
            some(unknown.1.into_iter())
        ));
    }
    Ok(r)
}

fn value(s: &Setting) -> serde_json::Value {
    match s {
        Setting::Bool(v) => json!(v),
        Setting::Long(v) => json!(v),
        Setting::Double(v) => json!(v),
        Setting::Text(v) => json!(v),
    }
}

/// The first of `all`, and how many more there are.
fn some(all: impl ExactSizeIterator<Item = String>) -> String {
    const SAID: usize = 20;
    let more = all.len().saturating_sub(SAID);
    let said: Vec<String> = all.take(SAID).collect();
    let said = said.join(", ");
    if more == 0 {
        said
    } else {
        format!("{said} and {more} more")
    }
}

/// The names of the mods in `folder`; none when it can't be read.
fn mods(folder: &Path) -> Option<Vec<String>> {
    let mut found: Vec<String> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| {
            let meta = std::fs::read_to_string(e.path().join("Meta.json")).ok();
            meta.and_then(|t| {
                empyrean_common::config_manager::ConfigManager::parse_json(&t).ok()?["Name"]
                    .as_str()
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| e.file_name().to_string_lossy().into_owned())
        })
        .collect();
    found.sort_by_key(|n| n.to_lowercase());
    Some(found)
}

/// ACE repairs what its older versions saved wrong, by updates of the shard that it runs as it
/// starts. Empyrean doesn't.
fn old_ace() -> Need {
    Need::new(
        "old-ace",
        "These databases are from an older ACE. Some of the players' items may need repairs that the \
         newest ACE makes when it starts"
            .to_owned(),
        "Such items stay unrepaired. To repair them first, start the newest ACE once with \
         AutoUpdateWorldDatabase off, or it replaces your world. Section 7.1 of SETUP.md has the \
         steps"
            .to_owned(),
    )
}

fn cut_short(dump: &str) -> Need {
    Need::new(
        "cut-short",
        format!("{dump} doesn't end as a whole dump does"),
        "What was cut off, if anything, is lost. Some programs never write that end; otherwise dump it again"
            .to_owned(),
    )
}

/// Tables, columns and statements that aren't ACE's, each database's dump read for its own.
fn stays_behind(r: &mut Report, players: &Players, world: &empyrean_content::import::Imported) {
    let is_known = |name: &str| {
        tables().iter().any(|t| t.name.eq_ignore_ascii_case(name))
            || WORLD_TABLES.iter().any(|t| t.eq_ignore_ascii_case(name))
    };
    let mut extra: BTreeMap<&String, u64> = BTreeMap::new();
    for (name, rows) in players.unknown_tables.iter().chain(&world.unknown_tables) {
        if !is_known(name) {
            // A dump of every database is read for the players and for the world.
            let n = extra.entry(name).or_default();
            *n = (*n).max(*rows);
        }
    }
    let said = extra.into_iter().map(|(name, rows)| Table {
        name: name.clone(),
        rows,
    });
    r.stays_behind.tables.extend(said);
    let other = &mut r.stays_behind.other;
    for ((table, column), rows) in &players.unknown_columns {
        let rows = many(*rows, "row", "rows");
        other.push(format!(
            "The column {column} of the table {table}, which isn't ACE's: {rows}"
        ));
    }
    for (table, column) in &world.unread_columns {
        other.push(format!(
            "The column {column} of the world's table {table}, which isn't ACE's"
        ));
    }
    let mut skipped = players.skipped_statements.clone();
    for (kind, s) in &world.skipped_statements {
        *skipped.entry(kind.clone()).or_default() += s.count;
    }
    for (kind, n) in skipped {
        let n = many(n, "statement", "statements");
        other.push(format!("{n} that isn't a table or its rows: {kind}"));
    }
}

fn names_that_change(r: &mut Report, players: &Players, characters: Vec<RenamedCharacter>) {
    for a in &players.renamed_accounts {
        r.needs.push(Need {
            was: Some(a.was.clone()),
            is: Some(a.is.clone()),
            ..Need::new(
                "account-name",
                format!(
                    "The account {:?} has the same name as an older one in Empyrean",
                    a.was
                ),
                format!("It logs in as {:?}, with the same password", a.is),
            )
        });
    }
    for c in characters {
        r.needs.push(Need {
            was: Some(c.was.clone()),
            is: Some(c.is.clone()),
            ..Need::new(
                "character-name",
                format!(
                    "The character {:?} has the same name as an older one in Empyrean",
                    c.was
                ),
                format!("It is called {:?}", c.is),
            )
        });
    }
}

/// The houses of `saved` the world doesn't have where they are, one need each.
fn houses_lost(
    r: &mut Report,
    saved: &saved_placements::SavedPlacements,
    placed: &dyn Fn(u32) -> Option<u32>,
) {
    let mut lost: BTreeMap<(u32, &String), u64> = BTreeMap::new();
    for u in &saved.in_use {
        if placed(u.saved.guid) != Some(u.saved.weenie_class_id) {
            *lost.entry((u.house, &u.owner)).or_default() += u64::from(u.holds);
        }
    }
    for ((house, owner), items) in lost {
        let held = match items {
            0 => String::new(),
            n => format!(
                ", and {} can't be reached",
                many(n, "item in it", "items in it")
            ),
        };
        r.needs.push(Need {
            who: Some(owner.clone()),
            ..Need::new(
                "house",
                format!("{owner}'s house (number {house}) isn't all in this world"),
                format!("{owner} loses what isn't{held}"),
            )
        });
    }
}

/// The rows that couldn't be kept: a loss, unless what they belonged to was gone already.
fn left_out(r: &mut Report, players: &Players) {
    for ((table, why), left) in &players.left_out {
        let rows = many(left.rows, "row", "rows");
        let which = some(left.named.iter().cloned());
        match why {
            Why::Alone { of } => r.loose_ends.push(format!(
                "{rows} of {table} belonged to nothing in {of} any more, and were left out"
            )),
            Why::SameKey => r.needs.push(Need::new(
                "left-out",
                format!("{rows} of {table} are the same as another row in Empyrean: {which}"),
                "They are left out; the other row is kept".to_owned(),
            )),
            Why::Value { column, expected } => r.needs.push(Need::new(
                "left-out",
                format!("{rows} of {table} have a {column} that isn't {expected}: {which}"),
                "They are left out".to_owned(),
            )),
        }
    }
    let n = players.accounts_without_level.len() as u64;
    if n > 0 {
        r.loose_ends.push(format!(
            "{} an access level that isn't there, and got a player's",
            many(n, "account had", "accounts had")
        ));
    }
    let mended: u64 = players.mended.values().sum();
    if mended > 0 {
        r.loose_ends.push(format!(
            "{} written in a way that can't be kept as it was, and mended",
            many(mended, "value was", "values were")
        ));
    }
}
