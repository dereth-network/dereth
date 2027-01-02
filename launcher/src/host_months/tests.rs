//! Behaviour: none (tooling: a hosted world put on a month of the game, against stand-ins for its releases and its import tool).

use super::*;
use std::cell::{Cell, RefCell};

use dereth_launch::testing::{write_classic_set, write_dat_set};

use crate::world_repos::tests::Fake;

const JUNE: &str = "2001-06-chains-of-command";
const JULY: &str = "2001-07-lost-in-the-new-horizon";
const AUGUST: &str = "2001-08-crests-of-a-turbulent-sea";
const APRIL_2005: &str = "2005-04-a-month-after-infiltration";

/// A capture the archive offers, and one of its pair before Throne of Destiny.
const CAPTURE: &str = "cell-2001-03-26";

/// The releases of the repository: the newest's manifest. An older one asked for by its tag is
/// [`manifest`]'s, its June `d1`.
struct Published(RefCell<String>);

impl Published {
    fn of(&self, tag: &str) -> String {
        let newest = self.0.borrow().clone();
        let is = newest.contains(&format!("\"release\":\"{tag}\",\"version\""));
        if is {
            newest
        } else {
            manifest(tag, "d1")
        }
    }
}

impl Releases for Published {
    fn release(&self, repository: &str, asked: Option<&str>) -> Result<String, String> {
        assert_eq!(repository, "dereth-network/empyrean-world");
        let newest: serde_json::Value = serde_json::from_str(&self.0.borrow()).unwrap();
        let tag = asked.unwrap_or(newest["release"].as_str().unwrap());
        let manifest = self.of(tag);
        Ok(serde_json::json!({
            "tag_name": tag,
            "body": format!("- The changes of {tag}."),
            "assets": [{
                "name": "manifest.json",
                "browser_download_url": format!("https://github.com/dereth-network/empyrean-world/releases/download/{tag}/manifest.json"),
                "digest": format!("sha256:{}", host_world::sha256_hex(manifest.as_bytes())),
            }],
        })
        .to_string())
    }

    fn bytes(&self, url: &str, _limit: u64) -> Result<Vec<u8>, String> {
        let tag = url.rsplit('/').nth(1).unwrap();
        Ok(self.of(tag).into_bytes())
    }
}

/// Releases that can't be read.
struct Offline;
impl Releases for Offline {
    fn release(&self, _: &str, _: Option<&str>) -> Result<String, String> {
        Err("Could not reach GitHub.".into())
    }
    fn bytes(&self, _: &str, _: u64) -> Result<Vec<u8>, String> {
        unreachable!("no release was named")
    }
}

/// The manifest of release `tag`: the three eras' own worlds, three months of 2001 between them,
/// the last not finished, and one of 2005; June 2001's digest is `june`, and it alone is named.
fn manifest(tag: &str, june: &str) -> String {
    let restore = |portal: u32, cell: u32| {
        serde_json::json!({ "digest": "r", "recipe": {
            "portal": { "base": portal, "steps": [{ "up_to": portal }] },
            "cell": { "base": cell, "steps": [{ "whole": CAPTURE }] },
        }})
    };
    let layer = |id: &str, era: &str, digest: &str, pack: bool, restore: serde_json::Value| {
        let pack = pack.then(|| {
            serde_json::json!({ "release": tag, "asset": format!("{id}.pack"),
                "sha256": "00", "size": 40_000_000, "sql": [] })
        });
        serde_json::json!({ "id": id, "dataset_id": digest, "era": era, "written": id != AUGUST,
            "digest": digest, "version": tag.trim_start_matches('v'), "pack": pack,
            "restore": restore })
    };
    let mut named = layer(JUNE, "launch", june, false, restore(2112, 1593));
    named["title"] = "Chains of Command".into();
    named["date"] = "2001-06-19".into();
    let none = serde_json::Value::Null;
    serde_json::json!({
        "format": 2, "world": "empyrean-world", "release": tag,
        "version": tag.trim_start_matches('v'), "land": null,
        "layers": [
            layer("base", "launch", "d0", true, restore(2112, 1593)),
            named,
            layer(JULY, "launch", "d2", false, restore(2112, 1593)),
            layer(AUGUST, "launch", "d3", false, restore(2112, 1593)),
            layer("2005-02-infiltration", "infiltration", "d4", true, restore(2112, 1593)),
            layer(APRIL_2005, "infiltration", "d5", false, restore(2112, 1593)),
            layer("2014-05-may-patch", "eor", "d6", true, none),
        ],
    })
    .to_string()
}

fn parsed() -> Manifest {
    Manifest::parse(&manifest("v0.3.0", "d1")).unwrap()
}

fn ids(months: &[Month]) -> Vec<&str> {
    months.iter().map(|m| m.id.as_str()).collect()
}

/// A stopped world of the era `era` in `dir`, as the launcher makes one, its data files in `dats`.
fn world(dir: &Path, era: &str, dats: &Path) {
    let definition = host_runtime::Definition {
        id: "host-test".into(),
        version: "0.3.19".into(),
        program: dir.join("server/empyrean-server.exe"),
        wrapper: dir.join("manager/dereth-host.exe"),
        checkout: false,
        game: Game::Dereth,
    };
    std::fs::create_dir_all(dir).unwrap();
    host_runtime::write_json(&dir.join("host.json"), &definition).unwrap();
    let settings = Settings {
        era: era.into(),
        dats: dats.to_path_buf(),
        ..Settings::default()
    };
    std::fs::write(
        dir.join("empyrean.toml"),
        settings.update_config("").unwrap(),
    )
    .unwrap();
}

fn config(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("empyrean.toml")).unwrap()
}

/// A Library with the data files of before Throne of Destiny, a world, the releases, the repository
/// and an import tool that makes months as the real one leaves them.
struct Stage {
    temp: tempfile::TempDir,
    published: Published,
    repository: Fake,
    newest: Newest,
    /// The arguments each run of the import tool had.
    ran: RefCell<Vec<Vec<String>>>,
    told: Mutex<Vec<Step>>,
    /// The worlds an era's own database was got for, and the restores that were built.
    got: RefCell<Vec<String>>,
    /// What the import tool fails with.
    fails: Cell<Option<&'static str>>,
    stopped: Cell<bool>,
    /// What Lyceum says of a month of the host's own world, and what it was asked for.
    yours: RefCell<Result<Yours, String>>,
    read: RefCell<Vec<(PathBuf, String)>>,
}

impl Stage {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let sets = temp.path().join("library/infiltration");
        write_classic_set(&sets, 2112, 1593);
        world(&temp.path().join("world"), "launch", &sets);
        let repository = Fake::new(vec![("world.toml", "key = \"empyrean-world\"\n")]);
        repository.release("v0.3.0");
        Self {
            temp,
            published: Published(RefCell::new(manifest("v0.3.0", "d1"))),
            repository,
            newest: Newest::default(),
            ran: RefCell::default(),
            told: Mutex::default(),
            got: RefCell::default(),
            fails: Cell::default(),
            stopped: Cell::default(),
            yours: RefCell::new(Ok(Yours::default())),
            read: RefCell::default(),
        }
    }

    fn dir(&self) -> PathBuf {
        self.temp.path().join("world")
    }

    fn here(&self) -> Here {
        Here {
            library: self.temp.path().join("library"),
            ..Here::default()
        }
    }

    /// Its characters.
    fn played(&self) {
        std::fs::write(self.dir().join("shard.db"), b"the characters").unwrap();
    }

    fn import(&self, args: &[OsString], line: &mut dyn FnMut(&str)) -> Result<(), String> {
        let args = args.iter().map(|a| a.to_string_lossy().replace('\\', "/"));
        let args: Vec<String> = args.collect();
        self.ran.borrow_mut().push(args.clone());
        line(r#"{"step":"downloading","what":"the capture cell-2001-03-26","done":5,"total":20}"#);
        line("a line for a person");
        if let Some(why) = self.fails.get() {
            return Err(why.into());
        }
        let dir = self.dir();
        if dir.join("shard.db").is_file() {
            line(r#"{"step":"backing-up"}"#);
            std::fs::create_dir_all(dir.join("backups")).unwrap();
            std::fs::copy(dir.join("shard.db"), dir.join("backups/shard.db")).unwrap();
        }
        line(r#"{"step":"building"}"#);
        let month = &args[2];
        let folder = dir.join("months").join(month);
        std::fs::create_dir_all(folder.join("overlay")).unwrap();
        std::fs::write(folder.join("world.pack"), month).unwrap();
        std::fs::write(
            folder.join("month.json"),
            serde_json::json!({ "layer": month, "portal": 2112, "cell": 1593,
                "systems": { "squelch_filters": true, "trade": false } })
            .to_string(),
        )
        .unwrap();
        let mut doc: toml_edit::DocumentMut = config(&dir).parse().unwrap();
        doc["server"]["world_pack_path"] = toml_edit::value(format!("months/{month}/world.pack"));
        let overlay = format!("months/{month}/overlay");
        doc["dat_overlay"]["path"] = toml_edit::value(overlay);
        std::fs::write(dir.join("empyrean.toml"), doc.to_string()).unwrap();
        Ok(())
    }

    fn rows(&self, world: &Path, month: &str, into: &Path) -> Result<Yours, String> {
        self.read.borrow_mut().push((world.into(), month.into()));
        assert!(!into.exists(), "a new folder");
        std::fs::create_dir_all(into.join("weenie")).unwrap();
        self.yours.borrow().clone()
    }

    /// The host's own world, copied from release `from`, which this world is made of from now on.
    fn own(&self, from: &str) -> PathBuf {
        let dir = self.temp.path().join("my-dereth");
        std::fs::create_dir_all(&dir).unwrap();
        let world = dir.join("world.toml");
        let text = "key = \"my-dereth\"\ntitle = \"My Dereth\"\nlineage = \"lineage.toml\"\n";
        std::fs::write(&world, text).unwrap();
        let made = world_repos::MadeFrom {
            world: "empyrean-world".into(),
            version: from.into(),
            ..Default::default()
        };
        let made = toml::to_string(&made).unwrap();
        std::fs::write(dir.join(world_repos::MADE_FROM), made).unwrap();
        let record = host_world::Record {
            made_of: Some(made_of(world.clone()).unwrap()),
            ..host_world::record(&self.dir())
        };
        host_runtime::write_json(&self.dir().join(host_world::RECORD), &record).unwrap();
        world
    }

    /// The data files of the restore `restore`, built over the pair in `pair`.
    fn files(
        &self,
        restore: &Restore,
        pair: &Path,
        tell: &(dyn Fn(Step) + Sync),
    ) -> Result<Built, String> {
        self.got
            .borrow_mut()
            .push(format!("files {}", restore.digest));
        tell(Step::downloading(&capture_file(CAPTURE), 5, Some(20)));
        if let Some(why) = self.fails.get() {
            return Err(why.into());
        }
        let library = self.temp.path().join("library");
        let built = Built {
            digest: restore.digest.clone(),
            folder: release_restore::folder(&library, &restore.digest),
            dats: pair.to_path_buf(),
            without: false,
        };
        std::fs::create_dir_all(&built.folder).unwrap();
        host_runtime::write_json(&built.folder.join(release_restore::MARKER), &built).unwrap();
        Ok(built)
    }

    /// The world database of Launch, as Get world database gets it.
    fn database(&self, tell: &dyn Fn(Step)) -> Result<String, String> {
        self.got.borrow_mut().push("database".into());
        tell(Step::downloading(
            "world.pack",
            40_000_000,
            Some(40_000_000),
        ));
        std::fs::write(self.dir().join("world.pack.launch"), b"launch").unwrap();
        let said = "cached layer base of empyrean-world v0.3.0 (dataset d0, from v0.3.0) as x.pack";
        host_world::fetched(&self.dir(), said).unwrap();
        Ok("The world database is ready.".into())
    }

    fn host(&self, month: &str) -> Result<String, String> {
        self.by(&self.published, |by| host(&self.dir(), month, by))
    }

    /// Make the world ready on its era's own month, its releases read through `releases`.
    fn host_own(&self, releases: &dyn Releases) -> Result<String, String> {
        self.by(releases, |by| host_own(&self.dir(), by))
    }

    fn by<T>(&self, releases: &dyn Releases, make: impl FnOnce(&Means<'_>) -> T) -> T {
        let told = &self.told;
        make(&Means {
            here: self.here(),
            catalogue: backend::catalogue(),
            newest: &self.newest,
            releases,
            remote: &self.repository,
            data_set: &|set, _| panic!("{} is in the Library", set.id),
            import: &|args, line| self.import(args, line),
            rows: &|world, month, into| self.rows(world, month, into),
            month_files: &|restore, pair, tell| self.files(restore, pair, tell),
            database: &|tell| self.database(tell),
            tell: &|step| held(told).push(step),
            stopped: &|| self.stopped.get(),
        })
    }

    /// The value of the option `name` in the last run of the import tool.
    fn option(&self, name: &str) -> String {
        let ran = self.ran.borrow();
        let args = ran.last().unwrap();
        let at = args.iter().position(|a| a == name).unwrap();
        args[at + 1].clone()
    }

    fn moves(&self) -> Moves {
        moves(&self.dir(), &parsed()).unwrap()
    }
}

#[test]
fn every_month_is_listed_oldest_first_with_its_era_and_whether_it_is_written() {
    let months = Months::of(&parsed());
    assert_eq!(months.release, "v0.3.0");
    let listed: Vec<_> = months
        .months
        .iter()
        .map(|m| (m.id.as_str(), m.era.as_str(), m.written))
        .collect();
    assert_eq!(
        listed,
        [
            ("base", "launch", true),
            (JUNE, "launch", true),
            (JULY, "launch", true),
            (AUGUST, "launch", false),
            ("2005-02-infiltration", "infiltration", true),
            (APRIL_2005, "infiltration", true),
            ("2014-05-may-patch", "eor", true),
        ]
    );
}

#[test]
fn a_month_is_called_by_its_date_until_its_release_names_it() {
    assert_eq!(called(JUNE), "June 2001");
    assert_eq!(called("base"), "Launch");
    assert_eq!(called("something-else"), "something-else");
    let months = Months::of(&parsed()).months;
    assert_eq!(months[0].name(), "Launch");
    assert_eq!(months[0].when, "November 1999");
    assert_eq!(months[1].when, "June 2001");
    assert_eq!(months[1].title.as_deref(), Some("Chains of Command"));
    assert_eq!(months[1].date.as_deref(), Some("2001-06-19"));
    assert_eq!(months[1].name(), "Chains of Command (June 2001)");
    assert_eq!(months[2].title, None);
    assert_eq!(months[2].name(), "July 2001");
}

#[test]
fn a_month_says_what_it_needs_downloaded_until_it_is_here() {
    let stage = Stage::new();
    let catalogue = backend::catalogue();
    let empty = Here {
        library: stage.temp.path().join("empty"),
        ..Here::default()
    };
    let kinds = |n: &Needs| n.downloads.iter().map(|d| d.kind).collect::<Vec<_>>();
    let need = |here: &Here, month| needs(here, catalogue, &parsed(), month, From::Release, None);
    let june = need(&empty, JUNE).unwrap();
    assert_eq!(kinds(&june), ["data-files", "months", "capture"]);
    let known: u64 = june.downloads.iter().filter_map(|d| d.bytes).sum();
    assert_eq!(june.bytes, known);
    assert!(june.bytes > REPOSITORY_BYTES.0 && june.disk > june.bytes);
    // What is here isn't downloaded again.
    let with_files = need(&stage.here(), JUNE).unwrap();
    assert_eq!(kinds(&with_files), ["months", "capture"]);
    let named = Here {
        repository: Some(stage.temp.path().join("a copy")),
        ..stage.here()
    };
    assert_eq!(kinds(&need(&named, JUNE).unwrap()), ["capture"]);
    assert!(need(&empty, AUGUST).unwrap_err().contains("August 2001"));
    assert!(need(&empty, "2030-01-no-such-month").is_err());
}

#[test]
fn a_month_from_2005_on_needs_aces_world_database_once() {
    let stage = Stage::new();
    let databases = stage.temp.path().join("databases");
    std::fs::create_dir_all(&databases).unwrap();
    let here = Here {
        databases: Some(databases.clone()),
        ..stage.here()
    };
    let wanted = |month: &str| {
        let need = needs(
            &here,
            backend::catalogue(),
            &parsed(),
            month,
            From::Repository,
            None,
        )
        .unwrap();
        need.downloads
            .iter()
            .filter(|d| d.kind == "database")
            .count()
    };
    assert_eq!(wanted(JUNE), 0);
    assert_eq!(wanted(APRIL_2005), 1);
    assert_eq!(wanted("2014-05-may-patch"), 2);
    std::fs::write(databases.join("ACE-World-16PY-db-v0.8.8.sql"), "").unwrap();
    assert_eq!(wanted(APRIL_2005), 0);
    assert_eq!(wanted("2014-05-may-patch"), 1);
}

/// The month a release packs whole is a new world's as Get world database gets it: its pack, not
/// the repository. A world moved to it is made it from the repository, as any other month is.
#[test]
fn a_new_world_on_an_eras_own_month_needs_its_built_world_alone() {
    let stage = Stage::new();
    let kinds = |from| {
        let need = needs(
            &stage.here(),
            backend::catalogue(),
            &parsed(),
            "base",
            from,
            None,
        );
        let need = need.unwrap();
        need.downloads.iter().map(|d| d.kind).collect::<Vec<_>>()
    };
    assert_eq!(kinds(From::Release), ["world", "capture"]);
    assert_eq!(kinds(From::Repository), ["months", "capture"]);
    let manifest = parsed();
    let own = |id: &str| own_line(manifest.layer(id).unwrap()).map(|l| l.era);
    assert_eq!(own("base"), Some("launch"));
    assert_eq!(own("2005-02-infiltration"), Some("infiltration"));
    assert_eq!(own("2014-05-may-patch"), Some("eor"));
    assert_eq!(own(JUNE), None);
}

#[test]
fn a_month_says_which_data_files_it_is_made_over_and_where_they_are() {
    let stage = Stage::new();
    let need = |here: &Here, month| {
        let need = needs(
            here,
            backend::catalogue(),
            &parsed(),
            month,
            From::Release,
            None,
        )
        .unwrap();
        (need.data_files, need.dats)
    };
    let here = stage.here();
    let kept = here.library.join("infiltration");
    assert_eq!(need(&here, JUNE), ("Infiltration".into(), Some(kept)));
    assert_eq!(
        need(&here, "2014-05-may-patch"),
        ("End of Retail".into(), None)
    );
}

/// The manifest of a release of the months `ids`, all written but the ones marked `false`, each
/// dated by its id, or none dated.
fn lineage(ids: &[(&str, bool)], dated: bool) -> Manifest {
    let layers: Vec<_> = ids
        .iter()
        .map(|(id, written)| {
            let mut layer = serde_json::json!({ "id": id, "dataset_id": "d", "era": "launch",
                "written": written, "digest": "d", "version": "0.3.0", "pack": null, "restore": null });
            if dated {
                let date = if *id == "base" { "1999-11" } else { &id[..7] };
                layer["title"] = "A month".into();
                layer["date"] = format!("{date}-20").into();
            }
            layer
        })
        .collect();
    let manifest = serde_json::json!({ "format": 2, "world": "empyrean-world", "release": "v0.3.0",
        "version": "0.3.0", "land": null, "layers": layers });
    Manifest::parse(&manifest.to_string()).unwrap()
}

/// The four eras players name, each from the month that began it: a new world's form has a button
/// for each, and its slider steps over the months that can be hosted alone.
#[test]
fn the_months_are_offered_by_the_four_eras_players_name() {
    let months = [
        ("base", true),
        ("1999-12-sudden-season", true),
        ("2001-10-the-widening-gyre", true),
        ("2001-10-dark-majesty", true),
        ("2002-10-festivus", false),
        ("2002-11-the-iron-coast", true),
        ("2005-02-infiltration", true),
        ("2005-07-throne-of-destiny", false),
        ("2014-03-spring-2014", false),
        ("2014-05-may-patch", true),
    ];
    for dated in [true, false] {
        let eras = Months::of(&lineage(&months, dated)).eras;
        let shown: Vec<_> = eras
            .iter()
            .map(|e| (e.name, e.span.as_str(), e.months.len()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Launch", "Nov 1999 to Oct 2001", 3),
                ("Dark Majesty", "Oct 2001 to Feb 2005", 3),
                ("Throne of Destiny", "Jul 2005 to Mar 2014", 0),
                ("End of Retail", "May 2014", 1),
            ],
            "a month that isn't written is in its era's years and can't be picked"
        );
        assert_eq!(
            eras[1].months,
            [
                "2001-10-dark-majesty",
                "2002-11-the-iron-coast",
                "2005-02-infiltration"
            ],
            "from the month that began it to the last before the next era"
        );
    }
    // A release of fewer months has the eras it reaches.
    let eras = Months::of(&lineage(&months[..3], true)).eras;
    assert_eq!(eras.len(), 1);
}

/// While the releases can't be read the page is told why, and those read before are kept.
#[test]
fn the_months_are_the_ones_last_read_while_the_releases_cant_be() {
    let newest = Newest::default();
    assert_eq!(
        newest.months(&Offline).unwrap_err(),
        "Could not reach GitHub."
    );
    let published = Published(RefCell::new(manifest("v0.3.0", "d1")));
    let read = newest.months(&published).unwrap();
    assert_eq!(newest.months(&Offline).unwrap(), read);
}

/// A world made on a month is called by it wherever the launcher shows it, running or not, until
/// it plays another world database.
#[test]
fn a_world_made_on_a_month_is_known_by_its_name() {
    let stage = Stage::new();
    stage.host(JUNE).unwrap();
    let dir = stage.dir();
    let june = dereth_launch::world::Month::of(JUNE, "Chains of Command", "2001-06-19");
    assert_eq!(host_world::view(&dir).unwrap().named, june);
    assert_eq!(host_world::month_played(&dir, "launch"), june);
    // A month its release doesn't name is known by its date alone.
    stage.host(JULY).unwrap();
    assert_eq!(host_world::view(&dir).unwrap().named, None);
    stage.host(JUNE).unwrap();
    let text = config(&dir);
    let pack = host_config::plays(&text, &dir).pack;
    std::fs::write(
        dir.join("empyrean.toml"),
        text.replace(&pack, "my-own.pack"),
    )
    .unwrap();
    assert_eq!(host_world::month_played(&dir, "launch"), None);
}

#[test]
fn a_new_world_is_put_on_a_month_between_the_eras_own() {
    let stage = Stage::new();
    let said = stage.host(JUNE).unwrap();
    assert_eq!(said, "This world plays Chains of Command (June 2001).");
    let library = stage.temp.path().join("library");
    let repository = library.join("worlds/empyrean-world/world.toml");
    assert!(
        repository.is_file(),
        "the repository is kept in the Library"
    );
    let path = |p: &Path| p.to_string_lossy().replace('\\', "/");
    assert_eq!(
        stage.ran.borrow()[0],
        [
            "world",
            "host",
            JUNE,
            "--world",
            &path(&repository),
            "--out",
            &path(&stage.dir()),
            "--serves",
            "none",
            "--dats",
            &path(&library.join("infiltration")),
            "--keep",
            &path(&library),
            "--progress",
        ]
    );
    let record = host_world::record(&stage.dir());
    assert_eq!(record.month.as_deref(), Some(JUNE));
    let served = record.served.unwrap();
    assert_eq!(
        (served.layer.as_str(), served.release.as_str()),
        (JUNE, "v0.3.0")
    );
    let plays = host_config::plays(&config(&stage.dir()), &stage.dir());
    assert_eq!(plays.database, "era");
    assert!(plays.month_files && !plays.data_set);
    assert!(host_publication::prepared(&stage.dir()));
    assert!(host_publication::selected(&stage.dir()).unwrap().is_none());
    // Each step is told as it comes, a download with its bytes.
    let told = held(&stage.told);
    let steps: Vec<_> = told.iter().map(|s| s.step.as_str()).collect();
    assert_eq!(steps.first(), Some(&"looking"));
    assert_eq!(steps.last(), Some(&"building"));
    let capture = |s: &Step| s.what.as_deref() == Some("the capture cell-2001-03-26");
    assert!(told.iter().any(|s| s.step == "downloading" && capture(s)));
    assert!(told
        .iter()
        .any(|s| s.what.as_deref() == Some("the game, month by month") && s.done > Some(0)));
}

#[test]
fn a_world_moves_on_with_its_characters_from_the_month_it_served() {
    let stage = Stage::new();
    stage.host(JUNE).unwrap();
    stage.played();
    let moves = stage.moves();
    assert_eq!(moves.on.map(|m| m.id).as_deref(), Some(JUNE));
    assert_eq!(
        ids(&moves.to),
        [
            JULY,
            "2005-02-infiltration",
            APRIL_2005,
            "2014-05-may-patch"
        ],
        "the later months that are written"
    );
    let said = stage.host(JULY).unwrap();
    assert!(said.starts_with("This world plays July 2001."), "{said}");
    assert!(said.contains("backups"), "{said}");
    assert_eq!(
        stage.option("--serves"),
        JUNE,
        "whose files' key is carried on"
    );
    let shard = |at: &str| std::fs::read(stage.dir().join(at)).unwrap();
    assert_eq!(shard("shard.db"), b"the characters");
    assert_eq!(shard("backups/shard.db"), b"the characters");
    let record = host_world::record(&stage.dir());
    assert_eq!(record.month.as_deref(), Some(JULY));
    assert_eq!(record.served.unwrap().layer, JULY);
}

#[test]
fn a_world_never_goes_back_once_it_has_characters() {
    let stage = Stage::new();
    stage.host(JULY).unwrap();
    let moves = stage.moves();
    assert!(ids(&moves.to).contains(&JUNE), "nobody has played yet");
    assert!(!moves.characters);
    stage.host(JUNE).unwrap();
    stage.host(JULY).unwrap();
    stage.played();
    let before = config(&stage.dir());
    let runs = stage.ran.borrow().len();
    let why = stage.host(JUNE).unwrap_err();
    assert_eq!(
        why,
        "This world has characters who have played July 2001, and they can't go back to Chains of Command (June 2001). Make another world for it."
    );
    assert_eq!(stage.ran.borrow().len(), runs, "nothing was made");
    assert_eq!(config(&stage.dir()), before);
    assert_eq!(
        host_world::record(&stage.dir()).month.as_deref(),
        Some(JULY)
    );
    let moves = stage.moves();
    assert!(!ids(&moves.to).contains(&JUNE));
    assert!(moves.characters);
}

/// What today's launcher saved: no month in the world's record, its database its era's own.
#[test]
fn a_world_saved_before_there_were_months_plays_on_and_can_move() {
    let stage = Stage::new();
    let dir = stage.dir();
    std::fs::write(dir.join("world.pack.launch"), b"launch").unwrap();
    std::fs::write(
        dir.join("world-release.json"),
        r#"{"served":{"world":"empyrean-world","release":"v0.2.0","layer":"base",
            "dataset_id":"d0","digest":"d0","version":"0.2.0"},"notes":"- Launch.","checked":5}"#,
    )
    .unwrap();
    stage.played();
    assert_eq!(host_runtime::read_definition(&dir).unwrap().id, "host-test");
    let view = host_world::view(&dir).unwrap();
    assert_eq!(view.layer.as_deref(), Some("base"));
    assert_eq!(view.month, None, "it follows its era's own world");
    assert!(host_publication::prepared(&dir));
    assert_eq!(host_config::plays(&config(&dir), &dir).database, "era");
    let record = host_world::record(&dir);
    host_world::save(&dir, &record).unwrap();
    let saved = std::fs::read_to_string(dir.join("world-release.json")).unwrap();
    assert!(!saved.contains("\"month\""), "{saved}");
    let moves = stage.moves();
    assert_eq!(moves.on.map(|m| m.id).as_deref(), Some("base"));
    assert_eq!(ids(&moves.to)[..2], [JUNE, JULY]);
    stage.host(JUNE).unwrap();
    assert_eq!(stage.option("--serves"), "base");
}

/// A world on ACE's own world database for its era has no record of a release: it is its era's
/// own month.
#[test]
fn a_world_on_aces_world_database_moves_on_from_its_eras_month() {
    let stage = Stage::new();
    let dir = stage.dir();
    world(
        &dir,
        "infiltration",
        &stage.here().library.join("infiltration"),
    );
    std::fs::write(dir.join("world.pack.infiltration"), b"ACE's").unwrap();
    stage.played();
    assert_eq!(ids(&stage.moves().to), [APRIL_2005, "2014-05-may-patch"]);
    stage.host(APRIL_2005).unwrap();
    assert_eq!(stage.option("--serves"), "2005-02-infiltration");
}

#[test]
fn a_new_dereth_world_has_no_other_months() {
    let stage = Stage::new();
    world(&stage.dir(), "newdereth", &stage.here().library);
    let moves = stage.moves();
    assert!(moves.to.is_empty());
    assert!(moves.why.unwrap().contains("New Dereth"));
    assert!(stage.host(JUNE).is_err());
    assert!(stage.ran.borrow().is_empty());
}

#[test]
fn a_running_world_is_not_moved() {
    let stage = Stage::new();
    let running = std::fs::File::create(stage.dir().join("run.lock")).unwrap();
    running.lock().unwrap();
    assert_eq!(
        stage.host(JUNE).unwrap_err(),
        "Stop the world before changing its month."
    );
    assert!(stage.ran.borrow().is_empty());
}

#[test]
fn a_month_that_cant_be_made_leaves_the_world_on_the_one_it_plays() {
    let stage = Stage::new();
    stage.host(JUNE).unwrap();
    stage.played();
    let (text, record) = (config(&stage.dir()), host_world::record(&stage.dir()));
    stage.fails.set(Some("Two houses would move."));
    assert_eq!(stage.host(JULY).unwrap_err(), "Two houses would move.");
    assert_eq!(config(&stage.dir()), text);
    assert_eq!(host_world::record(&stage.dir()), record);
    // Stopped before the import tool runs, it doesn't.
    stage.fails.set(None);
    stage.stopped.set(true);
    let runs = stage.ran.borrow().len();
    assert_eq!(stage.host(JULY).unwrap_err(), STOPPED);
    assert_eq!(stage.ran.borrow().len(), runs);
}

/// The bytes told are those of everything the month downloads, of what was counted before.
#[test]
fn a_months_downloads_are_told_as_one() {
    let stage = Stage::new();
    let need = needs(
        &stage.here(),
        backend::catalogue(),
        &parsed(),
        JUNE,
        From::Repository,
        None,
    )
    .unwrap();
    assert_eq!(need.downloads.len(), 2, "the repository and a capture");
    stage.host(JUNE).unwrap();
    let told = held(&stage.told);
    let told: Vec<_> = told.iter().filter(|s| s.step == "downloading").collect();
    assert!(told.iter().all(|s| s.total == Some(need.bytes)));
    let done: Vec<_> = told.iter().map(|s| s.done.unwrap()).collect();
    assert!(done.is_sorted());
    // The repository's archive is in whole, smaller here than what was counted for it.
    assert_eq!(done.last(), Some(&(REPOSITORY_BYTES.0 + 5)));
    let what = told.last().unwrap().what.as_deref();
    assert_eq!(what, Some("the capture cell-2001-03-26"));
}

/// The sum never falls: not for a download that turns out larger or smaller than was counted, one
/// of several files, one asked for again, or one nobody counted.
#[test]
fn the_sum_of_the_downloads_never_falls() {
    let part = |told: &str, bytes| Part {
        told: told.into(),
        bytes,
        done: 0,
        file: (0, None),
        begun: false,
    };
    let sum = Sum(Mutex::new(vec![
        part("the Infiltration data files", 100),
        part("the game, month by month", 50),
        part("the world database ACE-World-16PY-db-", 20),
        part("the capture cell-2001-03-26", 30),
        part("the capture cell-2001-03-26x", 10),
    ]));
    let at = |what: &str, done, total| {
        let step = sum.step(Step::downloading(what, done, total));
        assert_eq!(step.what.as_deref(), Some(what));
        assert_eq!(step.total, Some(210));
        step.done.unwrap()
    };
    let before = Step::of("downloading", "the Infiltration data files");
    assert_eq!(sum.step(before.clone()), before, "none of it is in yet");
    // Two files, each counted from nothing.
    assert_eq!(at("the Infiltration data files", 60, Some(60)), 60);
    assert_eq!(at("the Infiltration data files", 0, Some(40)), 60);
    assert_eq!(at("the Infiltration data files", 30, Some(40)), 90);
    let unpacking = Step::of("unpacking", "the Infiltration data files");
    assert_eq!(sum.step(unpacking.clone()), unpacking);
    // Larger than was counted, and of a size nobody says.
    assert_eq!(at("the game, month by month", 0, None), 100);
    assert_eq!(at("the game, month by month", 49, None), 149);
    assert_eq!(at("the game, month by month", 70, None), 150);
    // Smaller than was counted: in whole once the next one comes.
    let database = "the world database ACE-World-16PY-db-v0.8.8.sql";
    assert_eq!(at(database, 12, Some(12)), 162);
    assert_eq!(at("a picture", 4, Some(8)), 170);
    // Asked for again from its beginning.
    assert_eq!(at("the capture cell-2001-03-26", 25, Some(30)), 195);
    assert_eq!(at("the capture cell-2001-03-26", 3, Some(30)), 195);
    assert_eq!(at("the capture cell-2001-03-26", 30, Some(30)), 200);
    // One whose name begins with another's.
    assert_eq!(at("the capture cell-2001-03-26x", 10, Some(10)), 210);
    // One whose archive a making that was stopped left here.
    let sum = Sum(Mutex::new(vec![
        part("the capture a", 30),
        part("Launch's world", 10),
    ]));
    let unpacking = Step::of("unpacking", "the capture a");
    assert_eq!(sum.step(unpacking.clone()), unpacking);
    let last = sum.step(Step::downloading("Launch's world", 10, Some(10)));
    assert_eq!((last.done, last.total), (Some(40), Some(40)));
    // With nothing counted, a download tells its own bytes.
    let own = Step::downloading("Launch's world", 3, Some(9));
    assert_eq!(Sum::default().step(own.clone()), own);
}

/// The repository is got once and kept; a newer release brings it up to date.
#[test]
fn the_repository_is_downloaded_again_only_for_a_newer_release() {
    let stage = Stage::new();
    let downloads = || {
        let told = held(&stage.told);
        let is = |s: &&Step| {
            s.what.as_deref() == Some("the game, month by month") && s.step == "unpacking"
        };
        told.iter().any(|s| is(&s))
    };
    stage.host(JUNE).unwrap();
    assert!(downloads());
    held(&stage.told).clear();
    stage.host(JULY).unwrap();
    assert!(!downloads(), "it is here");
    stage
        .repository
        .commit(vec![("world.toml", "key = \"empyrean-world\"\nnew = 1\n")]);
    stage.repository.release("v0.4.0");
    *stage.published.0.borrow_mut() = manifest("v0.4.0", "d1b");
    stage.host(JUNE).unwrap();
    let kept = stage.here().library.join("worlds/empyrean-world");
    assert!(std::fs::read_to_string(kept.join("world.toml"))
        .unwrap()
        .contains("new = 1"));
    let served = host_world::record(&stage.dir()).served.unwrap();
    assert_eq!(served.release, "v0.4.0");
}

/// A person's own files where the repository goes, or their changes to it, are never replaced or
/// deleted: the month isn't made, and they are told of the folder.
#[test]
fn a_persons_own_files_in_the_repositorys_folder_are_left_alone() {
    let stage = Stage::new();
    let kept = stage.here().library.join("worlds/empyrean-world");
    let toml = kept.join("world.toml");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(&toml, "my own").unwrap();
    let why = stage.host(JUNE).unwrap_err();
    assert!(why.contains("was not downloaded by the launcher"), "{why}");
    assert_eq!(std::fs::read_to_string(&toml).unwrap(), "my own");

    std::fs::remove_dir_all(&kept).unwrap();
    stage.host(JUNE).unwrap();
    std::fs::write(&toml, "my change").unwrap();
    stage
        .repository
        .commit(vec![("world.toml", "key = \"empyrean-world\"\nnew = 1\n")]);
    stage.repository.release("v0.4.0");
    *stage.published.0.borrow_mut() = manifest("v0.4.0", "d1b");
    let why = stage.host(JULY).unwrap_err();
    assert!(why.contains("has changed files in it"), "{why}");
    assert_eq!(std::fs::read_to_string(&toml).unwrap(), "my change");
    let served = host_world::record(&stage.dir()).served.unwrap();
    assert_eq!(served.release, "v0.3.0", "it plays the month it did");
}

/// Downloads and builds nothing.
struct NoFetch;

impl host_world::Fetcher for NoFetch {
    fn pack(&self, _: &Line, _: &Served, _: &Path) -> Result<(), String> {
        panic!("a month is never downloaded by itself")
    }
    fn build(&self, _: &Line, _: &Served, _: &Path) -> Result<(), String> {
        panic!("a month is never built by itself")
    }
}

#[test]
fn a_release_that_changes_a_worlds_month_is_offered_and_never_put_in_by_itself() {
    let stage = Stage::new();
    stage.host(JUNE).unwrap();
    let check = |at| {
        let dir = stage.dir();
        host_world::check(&dir, &stage.published, &NoFetch, true, None, at).unwrap();
        host_world::view(&dir).unwrap()
    };
    // A release that changed other months alone says nothing.
    *stage.published.0.borrow_mut() = manifest("v0.4.0", "d1");
    let view = check(1);
    assert_eq!(view.offered, None);
    assert_eq!(view.name, "June 2001");
    let said = view.message.unwrap();
    assert!(said.starts_with("June 2001 v0."), "{said}");
    *stage.published.0.borrow_mut() = manifest("v0.5.0", "d1b");
    let view = check(2);
    assert_eq!(view.offered.as_deref(), Some("v0.5.0"));
    assert_eq!(view.layer.as_deref(), Some(JUNE));
    assert_eq!(host_world::pending_release(&stage.dir()), None);
    // Taking it makes the month again.
    stage.repository.release("v0.5.0");
    stage.played();
    stage.host(JUNE).unwrap();
    assert_eq!(stage.option("--serves"), JUNE);
    assert_eq!(check(3).offered, None);
}

#[test]
fn a_worlds_settings_never_take_its_characters_back_to_an_earlier_era() {
    let stage = Stage::new();
    let dir = stage.dir();
    world(&dir, "infiltration", &stage.here().library);
    let text = config(&dir);
    may_change_era(&dir, &text, "launch").unwrap();
    stage.played();
    may_change_era(&dir, &text, "infiltration").unwrap();
    may_change_era(&dir, &text, "eor").unwrap();
    let why = may_change_era(&dir, &text, "launch").unwrap_err();
    assert!(
        why.contains("Infiltration") && why.contains("Launch"),
        "{why}"
    );
    // Set to a later era whose world it never got, it goes back to the one it played.
    std::fs::write(dir.join("world.pack.infiltration"), "ACE's").unwrap();
    world(&dir, "eor", &stage.here().library);
    let text = config(&dir);
    may_change_era(&dir, &text, "infiltration").unwrap();
    assert!(may_change_era(&dir, &text, "launch").is_err());
    assert_eq!(serves(&dir, &text).as_deref(), Some("2005-02-infiltration"));
}

#[test]
fn a_world_imported_from_ace_keeps_its_era() {
    let stage = Stage::new();
    let dir = stage.dir();
    world(&dir, "eor", &stage.here().library);
    let text = config(&dir);
    may_change_era(&dir, &text, "newdereth").unwrap();
    let imported = host_world::Record {
        from_ace: Some(String::new()),
        ..host_world::record(&dir)
    };
    host_world::save(&dir, &imported).unwrap();
    may_change_era(&dir, &text, "eor").unwrap();
    let why = may_change_era(&dir, &text, "newdereth").unwrap_err();
    assert!(why.contains("came from your ACE server"), "{why}");
}

#[test]
fn a_world_on_a_month_keeps_its_era_and_its_base_files_in_its_settings() {
    let stage = Stage::new();
    stage.host(JUNE).unwrap();
    let dir = stage.dir();
    let text = config(&dir);
    let settings = Settings::from_config(&text).unwrap();
    assert!(may_change_era(&dir, &text, "infiltration").is_err());
    let other = stage.temp.path().join("other");
    write_dat_set(&other, dereth_launch::Iterations::END_OF_RETAIL);
    let to = |dats: &Path| Settings {
        name: "Renamed".into(),
        dats: dats.to_path_buf(),
        ..settings.clone()
    };
    assert!(host_config::save_over(&text, &dir, &to(&other)).is_err());
    let same = stage.temp.path().join("same");
    write_classic_set(&same, 2112, 1593);
    let saved = host_config::save_over(&text, &dir, &to(&same)).unwrap();
    let plays = host_config::plays(&saved, &dir);
    assert!(plays.month_files, "{saved}");
    let systems = [("squelch_filters", true), ("trade", false)].map(|(s, on)| (s.to_owned(), on));
    assert_eq!(plays.month_systems, Some(systems.into()));
    // Starting it leaves the month's files where they are.
    assert_eq!(
        host_config::with_data_set(&saved, &dir, None).unwrap(),
        saved
    );
}

#[test]
fn only_the_import_tools_steps_are_read_from_what_it_prints() {
    let said = Step::said(r#"{"step":"downloading","what":"a capture","done":3,"total":null}"#);
    assert_eq!(said, Some(Step::downloading("a capture", 3, None)));
    assert_eq!(
        Step::said(r#"{"step":"checking"}"#),
        Some(Step::named("checking"))
    );
    assert_eq!(Step::said("June 2001 is ready."), None);
    assert_eq!(Step::said(r#"{"month":"base"}"#), None);
}

/// Not a test: the program [`stopping_a_making_ends_its_program`] stops.
#[test]
#[ignore = "runs until it is ended: another test runs it"]
fn runs_until_it_is_ended() {
    println!("started");
    loop {
        std::thread::park();
    }
}

#[test]
fn stopping_a_making_ends_its_program() {
    let stop = Stop::default();
    let args = [
        "--exact",
        "host_months::tests::runs_until_it_is_ended",
        "--ignored",
        "--nocapture",
    ]
    .map(OsString::from);
    let program = std::env::current_exe().unwrap();
    let ended = stop.run(&program, &args, &std::env::temp_dir(), &mut |line| {
        if line.contains("started") {
            stop.stop();
        }
    });
    assert_eq!(ended.unwrap_err(), STOPPED);
}

/// A new world on an era's own month gets all that was counted for it before it was made, told as
/// one, and plays its month's data files: the next check for updates has nothing to get.
#[test]
fn a_new_world_on_an_eras_own_month_leaves_the_next_check_nothing_to_get() {
    struct Nothing;
    impl host_world::Fetcher for Nothing {
        fn pack(&self, line: &Line, _: &Served, _: &Path) -> Result<(), String> {
            panic!("{}'s world was got again", line.name)
        }
        fn build(&self, line: &Line, _: &Served, _: &Path) -> Result<(), String> {
            panic!("{}'s world was built again", line.name)
        }
        fn restore(&self, restore: &Restore) -> Result<Built, String> {
            panic!("the data files of {} were still to get", restore.digest)
        }
    }
    let stage = Stage::new();
    let dir = stage.dir();
    let need = needs(
        &stage.here(),
        backend::catalogue(),
        &parsed(),
        "base",
        From::Release,
        None,
    )
    .unwrap();
    stage.host_own(&stage.published).unwrap();
    assert!(host_publication::prepared(&dir));
    let plays = host_config::plays(&config(&dir), &dir);
    assert!(plays.month_files, "it plays the month's data files");
    let told = held(&stage.told);
    let told: Vec<_> = told.iter().filter(|s| s.step == "downloading").collect();
    assert!(told.iter().all(|s| s.total == Some(need.bytes)), "{told:?}");
    assert_eq!(told.last().unwrap().done, Some(need.bytes));
    let before = config(&dir);
    host_world::check(&dir, &stage.published, &Nothing, true, None, 1_800_000_000).unwrap();
    let record = host_world::record(&dir);
    assert_eq!((record.pending, record.offer), (None, None));
    assert_eq!(record.served.unwrap().restore.as_deref(), Some("r"));
    assert_eq!(config(&dir), before);
}

/// Stopped, or without a capture of its month's, a new world has no world database to start with,
/// and is made as it was to be when it is asked for again.
#[test]
fn a_world_whose_own_month_was_not_made_is_made_when_it_is_asked_for_again() {
    let stage = Stage::new();
    let (dir, before) = (stage.dir(), config(&stage.dir()));
    let unmade = || !host_publication::prepared(&dir) && own_unmade(&stage.here(), &dir);
    stage.fails.set(Some("The archive did not answer."));
    let why = stage.host_own(&stage.published).unwrap_err();
    assert_eq!(why, "The archive did not answer.");
    stage.fails.set(None);
    stage.stopped.set(true);
    assert_eq!(stage.host_own(&stage.published).unwrap_err(), STOPPED);
    assert_eq!(*stage.got.borrow(), ["files r"], "and no world database");
    assert_eq!(config(&dir), before);
    assert!(unmade());
    stage.stopped.set(false);
    stage.host_own(&stage.published).unwrap();
    assert!(!unmade());
    // One over data files of its host's own gets its world database alone.
    let theirs = stage.temp.path().join("theirs");
    write_classic_set(&theirs, 2100, 1500);
    world(&dir, "launch", &theirs);
    assert!(!own_unmade(&stage.here(), &dir));
}

/// While the releases can't be read, an era's own world still gets its world database.
#[test]
fn an_eras_own_world_is_made_while_the_releases_cant_be_read() {
    let stage = Stage::new();
    let said = stage.host_own(&Offline).unwrap();
    assert_eq!(said, "The world database is ready.");
    assert_eq!(*stage.got.borrow(), ["database"]);
    assert!(host_publication::prepared(&stage.dir()));
}

/// A month of the host's own world is made from that world and the release it was copied from, with
/// what they haven't written into it, and a newer release doesn't touch it.
#[test]
fn a_month_of_ones_own_world_is_made_from_it_and_follows_no_release() {
    let stage = Stage::new();
    let world = stage.own("v0.3.0");
    *stage.published.0.borrow_mut() = manifest("v0.4.0", "changed");
    *stage.yours.borrow_mut() = Ok(Yours {
        changes: 3,
        title: "Tougher drudges".into(),
        sent: true,
        others: vec!["New town".into(), "2 changes".into()],
    });
    let said = stage.host(JUNE).unwrap();
    assert_eq!(
        said,
        "This world plays Chains of Command (June 2001) of My Dereth. The 3 changes, “Tougher \
         drudges”, you haven't written into it yet are in it too. The changes somebody sent you \
         aren't. Not included: New town, 2 changes."
    );
    assert_eq!(*stage.read.borrow(), [(world.clone(), JUNE.to_owned())]);
    let slashes = |p: &Path| p.to_string_lossy().replace('\\', "/");
    assert_eq!(stage.option("--world"), slashes(&world));
    let rows = stage.dir().join(ROWS);
    assert_eq!(stage.option("--rows"), slashes(&rows));
    assert!(!rows.exists(), "it was only for the making");

    let record = host_world::record(&stage.dir());
    let served = record.served.as_ref().unwrap();
    assert_eq!(
        (served.release.as_str(), served.layer.as_str()),
        ("v0.3.0", JUNE)
    );
    let own = record.made_of.as_ref().unwrap();
    assert_eq!((&own.world, own.title.as_str()), (&world, "My Dereth"));

    // The newest release has another June, which is not this world's.
    host_world::check(
        &stage.dir(),
        &stage.published,
        &NoFetch,
        true,
        None,
        1_800_000_000,
    )
    .unwrap();
    assert_eq!(host_world::record(&stage.dir()).offer, None);

    // It goes on to a later month of the same world, and is still made of it.
    stage.host(JULY).unwrap();
    assert_eq!(stage.option("--world"), slashes(&world));
    assert_eq!(host_world::record(&stage.dir()).made_of, record.made_of);
}

/// A world of the host's own that begins at `month` of the Dereth of release `from`, with two
/// finished updates and one that isn't; its file.
fn begun_at(stage: &Stage, from: &str, month: &str) -> PathBuf {
    let dereth = stage.temp.path().join("dereth");
    let world = stage.temp.path().join("winter-event/world.toml");
    let put = |path: &Path, text: String| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    put(
        &dereth.join("world.toml"),
        "key = \"empyrean-world\"\n".into(),
    );
    let fetched = world_repos::Fetched {
        release: Some(from.into()),
        ..Default::default()
    };
    let fetched = serde_json::to_string(&fetched).unwrap();
    put(&dereth.join(world_repos::MARKER), fetched);
    // The tests share what the launcher keeps of its worlds, by where each is and by its key.
    let name = stage.temp.path().file_name().unwrap().to_string_lossy();
    let of_its_own = name.trim_start_matches('.').to_lowercase();
    put(
        &world,
        format!(
            "key = \"winter-event-{of_its_own}\"\ntitle = \"Winter Event\"\nlineage = [\"{FIRST}\", \"{SECOND}\", \"2001-09-third\"]\n[from]\nworld = \"../dereth/world.toml\"\nkey = \"empyrean-world\"\ntitle = \"Dereth\"\nmonth = \"{month}\"\n"
        ),
    );
    for (id, title, status) in [
        (FIRST, "First Update", "written"),
        (SECOND, "Snow", "written"),
        ("2001-09-third", "Later", "draft"),
    ] {
        let patch = format!(
            "id = \"{id}\"\ntitle = \"{title}\"\ndate = \"{}-01\"\nstatus = \"{status}\"\n",
            &id[..7]
        );
        put(
            &world.with_file_name("patches").join(id).join("patch.toml"),
            patch,
        );
    }
    world
}

const FIRST: &str = "2001-07-first-update";
const SECOND: &str = "2001-08-snow";

/// A world that begins at a month of another has the months up to that one and then its own updates,
/// in the era they follow, and is hosted at the last of its own unless Lyceum is at another of them.
#[test]
fn a_world_that_begins_at_a_month_is_hosted_at_its_own_update() {
    let stage = Stage::new();
    let world = begun_at(&stage, "v0.3.0", JUNE);
    // A newer release is out, and it isn't the one the world reads.
    *stage.published.0.borrow_mut() = manifest("v0.4.0", "changed");
    let months = || {
        let release = stage.newest.of(&stage.published, Some(&world)).unwrap();
        Months::of(&release.manifest)
    };
    let read = months();
    assert_eq!(read.release, "v0.3.0");
    assert_eq!(
        ids(&read.months),
        ["base", JUNE, FIRST, SECOND, "2001-09-third"]
    );
    assert_eq!(read.eras.len(), 1);
    assert_eq!(read.eras[0].months, ["base", JUNE, FIRST, SECOND]);
    for (left, at) in [
        (None, SECOND),
        (Some(FIRST), FIRST),
        // A month of the other world, or an update that isn't finished.
        (Some(JUNE), SECOND),
        (Some("2001-09-third"), SECOND),
    ] {
        let opened = months().opened(left.map(str::to_owned), &world);
        assert_eq!(opened.open.as_deref(), Some(at), "{left:?}");
    }
    // While none of its updates is written it is at the month it begins at.
    let mut none = months();
    none.months
        .iter_mut()
        .skip(2)
        .for_each(|m| m.written = false);
    assert_eq!(none.opened(None, &world).open.as_deref(), Some(JUNE));

    let record = host_world::Record {
        made_of: Some(made_of(world.clone()).unwrap()),
        ..Default::default()
    };
    host_runtime::write_json(&stage.dir().join(host_world::RECORD), &record).unwrap();
    assert_eq!(
        stage.host(FIRST).unwrap(),
        "This world plays First Update (July 2001) of Winter Event."
    );
    assert_eq!(*stage.read.borrow(), [(world.clone(), FIRST.to_owned())]);
    let slashes = |p: &Path| p.to_string_lossy().replace('\\', "/");
    assert_eq!(stage.option("--world"), slashes(&world));
    // It is played on the data files of the month it begins at.
    let release = stage.newest.of(&stage.published, Some(&world)).unwrap();
    let need = |month| {
        let (here, all) = (stage.here(), backend::catalogue());
        needs(
            &here,
            all,
            &release.manifest,
            month,
            From::Own(&world),
            None,
        )
        .unwrap()
    };
    let what = |n: Needs| (n.data_files, n.downloads);
    assert_eq!(what(need(FIRST)), what(need(JUNE)));

    // It goes on to its next update, and to none of the other world's later months.
    let to = moves(&stage.dir(), &release.manifest).unwrap().to;
    assert_eq!(ids(&to)[ids(&to).len() - 1], SECOND);
    assert!(!ids(&to).contains(&JULY));
    let why = stage.host("2001-09-third").unwrap_err();
    assert!(why.contains("isn't finished yet"), "{why}");
}

/// A world whose other world is gone, or hasn't the month, says so and is not hosted.
#[test]
fn a_world_that_begins_at_a_month_needs_the_world_it_begins_in() {
    let stage = Stage::new();
    let of = |world: &Path| {
        let read = stage.newest.of(&stage.published, Some(world));
        read.unwrap_err()
    };
    let world = begun_at(&stage, "v0.3.0", "2003-06-heart-of-woe");
    assert_eq!(
        of(&world),
        "This world starts from June 2003, which Dereth v0.3.0 doesn't have."
    );
    let dereth = stage.temp.path().join("dereth");
    std::fs::remove_dir_all(&dereth).unwrap();
    assert_eq!(
        of(&world),
        format!(
            "This world starts from Dereth, which isn't in {} any more. Put it back there.",
            dereth.display()
        )
    );
    // One that names itself is no way round.
    let text = std::fs::read_to_string(&world).unwrap();
    let key = lyceum_world::header(&world).key.unwrap();
    let text = text.replace("../dereth/", "");
    std::fs::write(&world, text.replace("empyrean-world", &key)).unwrap();
    assert_eq!(of(&world), "Too many worlds, each started from the next.");
}

/// A Dereth kept in the Library of `stage`, of release `version`, which has [`JUNE`]; its world file.
fn kept_in(stage: &Stage, version: &str) -> PathBuf {
    let home = releases_in(&stage.here().library);
    let dir = home.join(format!("{}-{version}-0123456789", REPOSITORY.folder));
    let month = dir.join("patches").join(JUNE);
    std::fs::create_dir_all(&month).unwrap();
    std::fs::write(month.join("patch.toml"), "status = \"written\"\n").unwrap();
    std::fs::write(dir.join("world.toml"), "key = \"empyrean-world\"\n").unwrap();
    let fetched = world_repos::Fetched {
        release: Some(version.into()),
        ..Default::default()
    };
    host_runtime::write_json(&dir.join(world_repos::MARKER), &fetched).unwrap();
    dir.join("world.toml")
}

/// A world that somebody made on another computer names a Dereth that isn't there. It is hosted from
/// the one in the Library.
#[test]
fn a_world_from_another_computer_starts_from_the_dereth_in_the_library() {
    let stage = Stage::new();
    let world = begun_at(&stage, "v0.3.0", JUNE);
    let library = stage.here().library;
    let read = || std::fs::read_to_string(&world).unwrap();
    let here = read();
    kept_in(&stage, "v0.5.0");
    find_start(&world, &library).unwrap();
    let at = |world: &Path| lyceum_world::begun(world).unwrap().world.unwrap();
    let dereth = stage.temp.path().join("dereth");
    assert_eq!(at(&world), dereth.join("world.toml"), "the one it names");

    std::fs::remove_dir_all(dereth).unwrap();
    let theirs = here.replace("world = \"../dereth/world.toml\"", "release = \"v0.3.0\"");
    assert_ne!(theirs, here);
    std::fs::write(&world, &theirs).unwrap();
    let record = host_world::Record {
        made_of: Some(made_of(world.clone()).unwrap()),
        ..Default::default()
    };
    host_runtime::write_json(&stage.dir().join(host_world::RECORD), &record).unwrap();
    assert_eq!(
        stage.host(FIRST).unwrap(),
        "This world plays First Update (July 2001) of Winter Event."
    );
    let same =
        |a: &Path, b: &Path| assert_eq!(a.canonicalize().unwrap(), b.canonicalize().unwrap());
    let newest = kept_in(&stage, "v0.5.0");
    same(&at(&world), &newest);
    assert_eq!(read(), theirs, "the world isn't written");

    // So is one that names a folder of its author's. When that Dereth is gone, the release it was
    // started from comes before a newer one.
    let named = theirs.replace(
        "[from]\n",
        "[from]\nworld = 'C:\\Users\\Somebody\\worlds\\world.toml'\n",
    );
    std::fs::write(&world, &named).unwrap();
    same(&at(&world), &newest);
    std::fs::remove_dir_all(newest.parent().unwrap()).unwrap();
    kept_in(&stage, "v0.5.1");
    let first = kept_in(&stage, "v0.3.0");
    find_start(&world, &library).unwrap();
    same(&at(&world), &first);
    assert_eq!(read(), named);
}

/// Without a Dereth here that has the month it says what to do, and a world that starts from
/// another world than Dereth isn't given Dereth in its place.
#[test]
fn a_world_from_another_computer_asks_for_dereth_when_there_is_none() {
    let stage = Stage::new();
    let world = begun_at(&stage, "v0.3.0", JUNE);
    std::fs::remove_dir_all(stage.temp.path().join("dereth")).unwrap();
    let library = stage.here().library;
    assert_eq!(
        find_start(&world, &library).unwrap_err(),
        "This world starts from Dereth, which isn't on this computer. Download Dereth first."
    );
    // One from before the month was in it won't do.
    let kept = kept_in(&stage, "v0.2.0");
    std::fs::remove_dir_all(kept.with_file_name("patches")).unwrap();
    let text = std::fs::read_to_string(&world).unwrap();
    assert_eq!(
        find_start(&world, &library).unwrap_err(),
        "This world starts from June 2001, which the Dereth in your Library (v0.2.0) doesn't have. Update it first."
    );
    assert_eq!(std::fs::read_to_string(&world).unwrap(), text);

    kept_in(&stage, "v0.3.0");
    let text = text.replace("key = \"empyrean-world\"", "key = \"their-realm\"");
    std::fs::write(&world, &text).unwrap();
    find_start(&world, &library).unwrap();
    assert_eq!(std::fs::read_to_string(&world).unwrap(), text);
}

/// A world whose folder has another name now is found again by a world that starts from it, unless
/// there are two that it could be, or the one there hasn't the month.
#[test]
fn a_world_that_another_starts_from_is_found_in_its_renamed_folder() {
    let stage = Stage::new();
    let world = begun_at(&stage, "v0.3.0", JUNE);
    let root = stage.temp.path();
    let library = stage.here().library;
    let text = std::fs::read_to_string(&world).unwrap();
    let text = text.replace("key = \"empyrean-world\"", "key = \"their-realm\"");
    std::fs::write(&world, &text).unwrap();
    let put = |folder: &str, key: &str, month: bool| {
        let dir = root.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("world.toml"), format!("key = \"{key}\"\n")).unwrap();
        if month {
            let patch = dir.join("patches").join(JUNE);
            std::fs::create_dir_all(&patch).unwrap();
            std::fs::write(patch.join("patch.toml"), "").unwrap();
        }
    };
    let at = || lyceum_world::begun(&world).unwrap().world.unwrap();
    let was = at();
    let looked = || {
        find_start(&world, &library).unwrap();
        at()
    };
    // Another world has come in its place, and one of its key hasn't the month.
    put("dereth", "another", true);
    put("without", "their-realm", false);
    assert_eq!(looked(), was);
    put("renamed", "their-realm", true);
    put("renamed-copy", "their-realm", true);
    assert_eq!(looked(), was, "either could be it");
    std::fs::remove_dir_all(root.join("renamed-copy")).unwrap();
    let found = looked().canonicalize().unwrap();
    assert_eq!(
        found,
        root.join("renamed/world.toml").canonicalize().unwrap()
    );
    assert_eq!(std::fs::read_to_string(&world).unwrap(), text);
}

/// Changes that can't be done over the world stop the making: it isn't hosted without them. So does
/// a world that is no longer there.
#[test]
fn a_month_of_ones_own_world_is_not_made_without_the_changes_or_the_world() {
    let stage = Stage::new();
    let world = stage.own("v0.3.0");
    let before = config(&stage.dir());
    *stage.yours.borrow_mut() = Err("“Drudge” is no longer there.".into());
    assert_eq!(
        stage.host(JUNE).unwrap_err(),
        "“Drudge” is no longer there."
    );
    assert!(stage.ran.borrow().is_empty());
    assert!(!stage.dir().join(ROWS).exists());
    std::fs::remove_file(&world).unwrap();
    let why = stage.host(JUNE).unwrap_err();
    assert!(why.starts_with("My Dereth isn't at "), "{why}");
    assert_eq!(config(&stage.dir()), before);
}

/// Nothing of the repository is downloaded for a month of one's own world, whichever month it is.
#[test]
fn a_month_of_ones_own_world_needs_only_its_data_files() {
    let stage = Stage::new();
    let world = stage.own("v0.3.0");
    for month in ["base", JUNE] {
        let need = needs(
            &stage.here(),
            backend::catalogue(),
            &parsed(),
            month,
            From::Own(&world),
            None,
        );
        let kinds: Vec<_> = need.unwrap().downloads.iter().map(|d| d.kind).collect();
        assert_eq!(kinds, ["capture"], "{month}");
    }
}

/// What an update of one's own world borrows from other months is in files of theirs, which are
/// downloaded with the month's: a file by itself, and a whole set of data files. The months before
/// that update don't need them.
#[test]
fn a_month_of_ones_own_world_needs_the_files_that_hold_what_it_borrows() {
    let stage = Stage::new();
    let world = begun_at(&stage, "v0.3.0", JUNE);
    let (root, dereth) = (world.parent().unwrap(), stage.temp.path().join("dereth"));
    let write = |path: PathBuf, text: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    // What the world it begins in has to say for its months to be read.
    let june = format!(
        "id = \"{JUNE}\"\ntitle = \"June\"\ndate = \"2001-06-01\"\nafter = \"\"\npacks = []\n"
    );
    write(dereth.join("patches").join(JUNE).join("patch.toml"), &june);
    write(
        dereth.join("world.toml"),
        &format!("key = \"empyrean-world\"\nlineage = [\"{JUNE}\"]\n"),
    );
    let mut after = JUNE;
    for (id, packs) in [(FIRST, ""), (SECOND, "\"looks\""), ("2001-09-third", "")] {
        let text = format!("id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\nstatus = \"written\"\npacks = [{packs}]\n", &id[..7]);
        write(root.join("patches").join(id).join("patch.toml"), &text);
        after = id;
    }
    let pack = root.join("patches").join(SECOND).join("packs/looks");
    write(pack.join("pack.toml"), "name = \"looks\"\n");
    let all = backend::catalogue();
    let capture = "portal-2010-06-09";
    let row = |name: &str| {
        format!(
            "[[borrowed]]\nname = \"{name}\"\nfrom = \"end-of-retail\"\nrecords = [0x04000010]\n"
        )
    };
    write(
        pack.join("records/looks.toml"),
        &format!("{}{}", row("one"), row("two")),
    );
    let lock = |name: &str, file: &str| {
        format!(
            "[borrowed.\"looks:{name}\"]\nfrom = \"end-of-retail\"\nnamed = [0x04000010]\n\n[[borrowed.\"looks:{name}\".file]]\n{file}\nsha256 = \"{}\"\nrecords = [0x04000010]\n\n",
            "0".repeat(64)
        )
    };
    let file = format!("capture = \"{capture}\"");
    let both = lock("one", &file) + &lock("two", "set = \"end-of-retail\"");
    write(root.join("world.lock"), &both);

    let release = stage.newest.of(&stage.published, Some(&world)).unwrap();
    let here = stage.here();
    let need = |month| {
        needs(
            &here,
            all,
            &release.manifest,
            month,
            From::Own(&world),
            None,
        )
        .unwrap()
    };
    let (before, with) = (need(FIRST), need(SECOND));
    let more: Vec<_> = with
        .downloads
        .iter()
        .filter(|d| !before.downloads.contains(d))
        .collect();
    let (set, capture) = (
        all.set("end-of-retail").unwrap(),
        all.capture(capture).unwrap(),
    );
    let told: Vec<_> = more
        .iter()
        .map(|d| (d.kind, d.what.clone(), d.bytes))
        .collect();
    assert_eq!(
        told,
        [
            (
                "data-files",
                format!("{} data files", set.label),
                Some(set.download_bytes())
            ),
            (
                "capture",
                capture.label.clone(),
                Some(capture.download_bytes())
            ),
        ]
    );
    assert_eq!(
        with.bytes,
        before.bytes + set.download_bytes() + capture.download_bytes()
    );
    assert!(with.disk > before.disk);
    assert_eq!(
        need("2001-09-third").downloads,
        with.downloads,
        "every later month has it too"
    );
}

/// From February 2005 on a month is made from ACE's world database too, the host's own as well.
#[test]
fn a_late_month_of_ones_own_world_needs_aces_database() {
    let stage = Stage::new();
    let need = needs(
        &stage.here(),
        backend::catalogue(),
        &parsed(),
        APRIL_2005,
        From::Own(&stage.own("v0.3.0")),
        None,
    );
    let need = need.unwrap();
    assert!(need.downloads.iter().any(|d| d.kind == "database"));
    assert!(need.downloads.iter().all(|d| d.kind != "months"));
}

/// What stopped Lyceum is told, without what else it said.
#[test]
fn only_why_lyceum_stopped_is_told() {
    let both =
        "lyceum: base/a.toml: no such row\nlyceum: act 2: “Drudge” is not here\nin June 2001";
    assert_eq!(said_last(both), "act 2: “Drudge” is not here\nin June 2001");
    assert_eq!(said_last("lyceum: no such month"), "no such month");
}

/// Making a month again brings in what the host changed in their world since, over the same
/// characters.
#[test]
fn a_month_of_ones_own_world_is_made_again_over_its_characters() {
    let stage = Stage::new();
    let world = stage.own("v0.3.0");
    stage.host(JUNE).unwrap();
    stage.played();
    let yours = Yours {
        changes: 1,
        ..Yours::default()
    };
    *stage.yours.borrow_mut() = Ok(yours);
    let said = stage.host(JUNE).unwrap();
    assert!(said.contains("The change you haven't written into it yet is in it too."));
    assert!(said.ends_with("Its characters as they were are in its backups folder."));
    assert_eq!(
        stage.read.borrow().len(),
        2,
        "{} is read again",
        world.display()
    );
    assert_eq!(stage.ran.borrow().len(), 2);
    let kept = std::fs::read(stage.dir().join("shard.db")).unwrap();
    assert_eq!(kept, b"the characters");
}

/// The months a world of one's own can begin at are read from the files of the Dereth here, each by
/// its name and month, in the eras players know; one not written yet is not offered.
#[test]
fn the_months_to_begin_at_are_read_from_the_files() {
    let temp = tempfile::tempdir().unwrap();
    let world = temp.path().join("world.toml");
    let text = "era = \"launch\"\nlineage = [\"2001-06-chains\", \"2001-10-dark-majesty\", \"2001-11-storm\", \"2014-05-may-patch\"]\n";
    std::fs::write(&world, text).unwrap();
    let patch = |id: &str, text: &str| {
        let dir = temp.path().join("patches").join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("patch.toml"), text).unwrap();
    };
    patch(
        "2001-06-chains",
        "title = \"Chains of Command\"\ndate = \"2001-06-19\"\nstatus = \"written\"\n",
    );
    patch("2001-10-dark-majesty", "status = \"written\"\n");
    assert!(
        Months::in_files(&world).is_err(),
        "a month without its file"
    );
    patch("2001-11-storm", "title = \"The Gathering Storm\"\n");
    patch("2014-05-may-patch", "date = \"2014-05-08\"\n");
    let whole = temp
        .path()
        .join("patches/2014-05-may-patch/checkpoint.toml");
    std::fs::write(whole, "world = \"patches\"\n").unwrap();
    // What isn't called as an update is none: a path out of the folder isn't followed.
    let more = text.replace(
        "lineage = [",
        "lineage = [\"../../elsewhere\", \"//far/share\", ",
    );
    std::fs::write(&world, more).unwrap();
    let months = Months::in_files(&world).unwrap();
    let named: Vec<_> = months.months.iter().map(Month::name).collect();
    assert_eq!(
        named,
        [
            "Launch (November 1999)",
            "Chains of Command (June 2001)",
            "October 2001",
            "The Gathering Storm (November 2001)",
            "May 2014"
        ]
    );
    let eras: Vec<_> = months
        .eras
        .iter()
        .map(|e| (e.name, e.months.join(" ")))
        .collect();
    assert_eq!(
        eras,
        [
            ("Launch", "base 2001-06-chains".to_owned()),
            ("Dark Majesty", "2001-10-dark-majesty".to_owned()),
            ("End of Retail", "2014-05-may-patch".to_owned())
        ]
    );
}

/// Releases that aren't read any more once the import tool ran.
struct Before<'a>(&'a Published, &'a RefCell<Vec<Vec<String>>>);

impl Releases for Before<'_> {
    fn release(&self, repository: &str, asked: Option<&str>) -> Result<String, String> {
        assert!(self.1.borrow().is_empty(), "{asked:?} is asked for after");
        self.0.release(repository, asked)
    }
    fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        self.0.bytes(url, limit)
    }
}

/// Once its folder is on a month a world says so at once: nothing slow comes between, in which a
/// launcher that is closed would leave it on one month and its record on another.
#[test]
fn a_month_that_was_made_is_recorded_before_anything_else_is_asked() {
    let stage = Stage::new();
    // The month's last change came with a release before the newest, whose notes are asked for.
    let newest = stage.published.0.borrow().clone();
    let mut newest: serde_json::Value = serde_json::from_str(&newest).unwrap();
    newest["layers"][1]["version"] = "0.2.0".into();
    *stage.published.0.borrow_mut() = newest.to_string();
    let releases = Before(&stage.published, &stage.ran);
    let made = stage.by(&releases, |by| host(&stage.dir(), JUNE, by));
    made.unwrap();
    let record = host_world::record(&stage.dir());
    assert_eq!(record.month.as_deref(), Some(JUNE));
    assert_eq!(record.notes, "- The changes of v0.2.0.");
}
