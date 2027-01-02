//! Behaviour: none (tooling: a month of a world of layers made ready to host in a folder: which month a person means, what it needs found or fetched, the server's configuration, and a folder moved on to a later month)
//! Fixture: a small world of four months over two base pairs, its data files and captures written
//! to a temporary folder, the captures under ids the archive's list offers; an archive's host
//! answered in the test for what is downloaded.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::sync::{Arc, Mutex};

use dereth_artwork::symbol::Kind;
use dereth_dat::container::{CELL_DATFILE, LOCAL_DATFILE, PORTAL_DATFILE};
use dereth_dat::overlay::OverlayDir;
use dereth_dat::{DatFile, ModernDat};
use dereth_datfetch::files::Answer;
use dereth_datfetch::testing::{host as kept_by_the_archive, Hosted as Archived};
use dereth_pack::origins::Origins;
use dereth_primitives::era::EraFeatureBits;
use dereth_primitives::DataId;
use empyrean_common::era::EraId;
use empyrean_common::toml_config;
use empyrean_content::PackContent;

use super::*;
use crate::world::tests::{append, dat_of, drawn, rows_in, world, Scratch};

const FIRST: &str = "1999-12-sudden-season";
const PLAIN: &str = "2000-01-dark-thaw";
const OTHER_PAIR: &str = "2000-02-shadows-of-the-past";

const SETUP: u32 = 0x0200_0001;
const ICON: u32 = 0x0600_0001;
const ADDED: u32 = 0x0600_0002;
const ROOM: u32 = 0x0138_0100;

/// An archive nothing may be asked of.
struct NoArchive;

impl Net for NoArchive {
    fn post(&self, url: &str, _: &str, _: Option<&str>) -> Result<Answer, String> {
        panic!("asked {url}")
    }
    fn get(&self, url: &str, _: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<u16, String> {
        panic!("asked {url}")
    }
}

/// The pair of these iterations, whatever its language file.
fn pair(portal: u32, cell: u32) -> Pair {
    Pair {
        portal,
        cell,
        local: None,
    }
}

/// A world whose base and first patch are restored over one pair (portal 5, cell 4), whose second
/// patch is that pair as it is, and whose third is another pair (portal 9, cell 8) as it is.
struct Fixture {
    dir: Scratch,
    options: Options,
    places: Places,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = Scratch::new(&format!("host-{name}"));
        let root = dir.0.clone();
        let toml = world(
            &root.join("world"),
            &drawn(),
            &[
                (FIRST, Some("[[weenie]]\nclass = 11\nint = { Value = 9 }\n")),
                (PLAIN, None),
                (OTHER_PAIR, None),
            ],
        );
        append(&toml, "\n[base]\ndate = \"1999-11-23\"\n");
        let patch = |id: &str, file: &str| root.join("world/patches").join(id).join(file);
        append(&patch(FIRST, "patch.toml"), "status = \"written\"\n");
        let restore = |portal: &str| {
            format!(
                "[portal]\nbase = 5\nsteps = [{{ whole = \"{portal}\" }}]\n\
                 [cell]\nbase = 4\nsteps = [{{ whole = \"cell-1999-10-09\" }}]\n"
            )
        };
        fs::write(
            root.join("world/restore.toml"),
            restore("portal-1999-10-09"),
        )
        .unwrap();
        fs::write(patch(FIRST, "restore.toml"), restore("portal-1999-10-31")).unwrap();
        append(
            &patch(PLAIN, "patch.toml"),
            "portal_iteration = 5\ncell_iteration = 4\n",
        );
        append(
            &patch(OTHER_PAIR, "patch.toml"),
            "portal_iteration = 9\ncell_iteration = 8\n",
        );
        for (pair, portal, cell) in [("pair", 5, 4), ("other", 9, 8)] {
            let dir = root.join("dats").join(pair);
            let portal_records = [(SETUP, b"plain".to_vec()), (ICON, b"plain".to_vec())];
            dat_of(&dir, "portal.dat", PORTAL_DATFILE, portal, &portal_records);
            let cell_records = [(ROOM, b"plain".to_vec())];
            dat_of(&dir, "cell.dat", CELL_DATFILE, cell, &cell_records);
        }
        for (id, icon, added) in [
            ("portal-1999-10-09", "launch", false),
            ("portal-1999-10-31", "winter", true),
        ] {
            let mut records = vec![(SETUP, b"plain".to_vec()), (ICON, icon.into())];
            if added {
                records.push((ADDED, b"snow".to_vec()));
            }
            let dir = root.join("captures").join(id);
            dat_of(&dir, "portal.dat", PORTAL_DATFILE, 3, &records);
        }
        dat_of(
            &root.join("captures/cell-1999-10-09"),
            "cell.dat",
            CELL_DATFILE,
            3,
            &[(ROOM, b"old".to_vec())],
        );
        Self {
            options: Options {
                world: toml,
                out: root.join("hosted"),
                ..Options::default()
            },
            places: Places {
                dats: vec![root.join("dats")],
                captures: vec![root.join("captures")],
                fetched: root.join("fetched"),
                offline: true,
                ..Places::default()
            },
            dir,
        }
    }

    fn host(&self, month: &str) -> Result<String, String> {
        self.host_telling(month, &Steps::default())
    }

    fn host_telling(&self, month: &str, steps: &Steps) -> Result<String, String> {
        let o = Options {
            month: month.into(),
            ..self.options.clone()
        };
        let said = host(&o, &self.places, &Catalogue::built_in(), &NoArchive, steps);
        said.map_err(|e| match e {
            Stop::NewNames(why) | Stop::Lacks(why, _) | Stop::Why(why) => why,
        })
    }

    fn out(&self, below: &str) -> PathBuf {
        self.options.out.join(below)
    }

    /// The configuration, as the server reads it.
    fn config(&self) -> empyrean_common::master_configuration::MasterConfiguration {
        let text = fs::read_to_string(self.out(CONFIG)).unwrap();
        let read = toml_config::from_toml_str(&text).unwrap();
        assert!(read.unknown_keys.is_empty(), "{:?}", read.unknown_keys);
        assert!(read.ignored.is_empty() && read.deprecated.is_empty());
        read.config
    }

    fn record(&self) -> Record {
        let hosted = folder::read(&self.options.out, None).unwrap().unwrap();
        hosted.record.unwrap()
    }

    /// A shard, as the folder's server makes one, changed by `sql`.
    fn played(&self, sql: &str) {
        let shard = self.config().database.shard_db_path;
        let db = empyrean_store::SqliteShard::open(self.out(&shard)).unwrap();
        db.connection().execute_batch(sql).unwrap();
    }

    fn names(&self, below: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.out(below))
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// The portal's records a player reads through the overlay the folder serves, and how many
    /// revisions it has over the pair in `pair`.
    fn served(&self, pair: &str) -> (BTreeMap<u32, String>, usize) {
        let base = self.dir.0.join("dats").join(pair).join("portal.dat");
        let base = DatFile::open(&base).unwrap();
        let overlay = OverlayDir::new(&self.out(&self.config().dat_overlay.path)).unwrap();
        let over = overlay
            .layer_over(ModernDat::Portal, &base, Some(&self.record().world_key))
            .unwrap()
            .expect("a portal overlay over the pair");
        let read = [ICON, ADDED]
            .into_iter()
            .filter_map(|id| Some((id, over.read(DataId(id)).ok()?)))
            .map(|(id, bytes)| (id, String::from_utf8(bytes.to_vec()).unwrap()))
            .collect();
        (read, over.own_iterations().len())
    }
}

/// Steps for a program, and what it is told.
fn told() -> (Steps, Arc<Mutex<Vec<serde_json::Value>>>) {
    let said = Arc::new(Mutex::new(Vec::new()));
    let to = Arc::clone(&said);
    let line = move |line: &str| {
        let line = serde_json::from_str(line).unwrap();
        to.lock().unwrap().push(line);
    };
    (Steps::to(line), said)
}

fn month(id: &str, title: &str, date: &str) -> Month {
    Month {
        id: id.into(),
        title: title.into(),
        of: "Dereth".into(),
        date: date.into(),
        state: "draft",
        pair: None,
        captures: Vec::new(),
        sets: Vec::new(),
        recipe: None,
        images: Vec::new(),
        pins: Vec::new(),
        land: None,
    }
}

fn some_months() -> Vec<Month> {
    vec![
        month("base", "Launch", "1999-11-23"),
        month(
            "2001-10-the-widening-gyre",
            "The Widening Gyre",
            "2001-10-16",
        ),
        month("2001-10-dark-majesty", "Dark Majesty", "2001-10-30"),
        month(
            "2001-11-the-gathering-storm",
            "The Gathering Storm",
            "2001-11-20",
        ),
        month("2003-06-heart-of-woe", "Heart of Woe", "2003-06-19"),
        month("2003-07-a-swelling-tide", "A Swelling Tide", "2003-07-17"),
        month("2003-12-heros-return", "Hero's Return", "2003-12-11"),
        month(
            "2005-07-throne-of-destiny",
            "Throne of Destiny",
            "2005-07-17",
        ),
    ]
}

#[test]
fn a_month_is_found_by_its_date_its_layers_id_or_its_patchs_name() {
    let months = some_months();
    for (asked, id) in [
        ("2003-06", "2003-06-heart-of-woe"),
        ("2003-06-heart-of-woe", "2003-06-heart-of-woe"),
        ("Heart of Woe", "2003-06-heart-of-woe"),
        ("heart-of-woe", "2003-06-heart-of-woe"),
        ("heros return", "2003-12-heros-return"),
        ("Hero's Return", "2003-12-heros-return"),
        ("base", "base"),
        ("launch", "base"),
        ("1999-11", "base"),
        ("2001-10-dark-majesty", "2001-10-dark-majesty"),
        ("dark majesty", "2001-10-dark-majesty"),
        ("dm", "2001-10-dark-majesty"),
        ("DM", "2001-10-dark-majesty"),
        ("tod", "2005-07-throne-of-destiny"),
        ("ToD", "2005-07-throne-of-destiny"),
        ("2005-07", "2005-07-throne-of-destiny"),
        // Two patches came that October: the month is the first.
        ("2001-10", "2001-10-the-widening-gyre"),
    ] {
        assert_eq!(months::find(&months, asked).unwrap().id, id, "{asked}");
    }
}

#[test]
fn a_list_says_what_a_patch_is_called_for_short() {
    let lines: Vec<String> = some_months().iter().map(Month::line).collect();
    let short: Vec<&String> = lines.iter().filter(|l| l.contains(", or ")).collect();
    assert_eq!(short.len(), 2, "{short:?}");
    assert!(short[0].ends_with("2001-10-dark-majesty  (Dark Majesty, or dm)"));
    assert!(short[1].ends_with("2005-07-throne-of-destiny  (Throne of Destiny, or tod)"));
}

#[test]
fn a_month_that_is_none_names_the_nearest() {
    let months = some_months();
    let why = |asked: &str| months::find(&months, asked).unwrap_err();
    let slip = why("hart of wo");
    assert!(slip.contains("2003-06-heart-of-woe"), "{slip}");
    assert!(!slip.contains("dark-majesty"), "{slip}");
    assert!(why("storm").contains("2001-11-the-gathering-storm"));
    let gap = why("2003-08");
    assert!(gap.contains("2003-07-a-swelling-tide"), "{gap}");
    assert!(!gap.contains("(Launch)"), "{gap}");
    let none = why("zzzzzzzzzzzz");
    assert!(!none.contains("nearest"), "{none}");
    assert!(none.contains("--list"), "{none}");
}

#[test]
fn every_month_is_listed_with_its_date_its_state_and_its_name() {
    let f = Fixture::new("list");
    let months = months::read(&f.options.world).unwrap();
    let lines: Vec<String> = months.iter().map(Month::line).collect();
    assert_eq!(lines.len(), 4);
    for (line, [date, state, id]) in lines.iter().zip([
        ["1999-11-23", "written", "base"],
        ["1999-12-01", "written", FIRST],
        ["2000-01-01", "draft", PLAIN],
        ["2000-02-01", "draft", OTHER_PAIR],
    ]) {
        let words: Vec<&str> = line.split_whitespace().take(3).collect();
        assert_eq!(words, [date, state, id]);
    }
    let pairs: Vec<_> = months.iter().map(|m| m.pair.unwrap()).collect();
    let (pair, other) = (pair(5, 4), pair(9, 8));
    assert_eq!(pairs, [pair, pair, pair, other]);
    assert_eq!(months[1].captures, ["cell-1999-10-09", "portal-1999-10-31"]);
    assert!(months[2].captures.is_empty());

    let elsewhere = months::read(&f.dir.0.join("world.toml")).unwrap_err();
    assert!(elsewhere.contains("--world"), "{elsewhere}");
}

/// It isn't told as files that are missing, which a person could go and get.
#[test]
fn a_month_that_does_not_say_what_it_is_played_on_is_refused_with_that_alone() {
    let f = Fixture::new("unsaid");
    let path = f.dir.0.join("world/patches").join(PLAIN).join("patch.toml");
    let text = fs::read_to_string(&path).unwrap();
    let text = text.replace("portal_iteration = 5\ncell_iteration = 4\n", "");
    fs::write(&path, text).unwrap();
    let why = f.host(PLAIN).unwrap_err();
    assert_eq!(
        why,
        format!("{PLAIN} doesn't say which data files it is played on.")
    );
    assert!(!f.options.out.exists());
}

#[test]
fn what_a_month_lacks_is_said_all_at_once_and_nothing_is_built() {
    let mut f = Fixture::new("missing");
    let none = f.dir.0.join("none");
    f.places.captures = vec![none.clone()];
    fs::create_dir_all(&none).unwrap();
    fs::rename(f.dir.0.join("dats/pair"), f.dir.0.join("elsewhere")).unwrap();
    let why = f.host(FIRST).unwrap_err();
    for part in [
        "portal 5, cell 4",
        "--dats",
        "The capture cell-1999-10-09 is not",
        "The capture portal-1999-10-31 is not",
        "--captures",
    ] {
        assert!(why.contains(part), "{part}: {why}");
    }
    assert_eq!(why.lines().count(), 4, "a line each: {why}");
    assert!(!f.options.out.exists());

    // Without a folder named, the pair is only wrong in not being offered.
    f.places.dats.clear();
    let why = f.host(FIRST).unwrap_err();
    assert!(why.contains("doesn't offer"), "{why}");
    f.places.dumps = Some(f.dir.0.join("no-dumps"));
    let why = f.host(FIRST).unwrap_err();
    assert!(why.contains("There is no folder"), "{why}");
    assert!(!f.options.out.exists());
}

/// A capture is here by the name of its file, whatever else a person keeps beside it, and not while
/// its download is unfinished.
#[test]
fn a_capture_is_here_by_its_files_name_once_its_download_is_whole() {
    let f = Fixture::new("beside");
    let archive = Catalogue::built_in();
    let month = months::read(&f.options.world).unwrap().remove(1);
    let dir = f.dir.0.join("captures/portal-1999-10-31");
    fs::write(dir.join("copy.dat"), "a person's own").unwrap();
    let lacks = files::look(&month, &f.places, &archive).err();
    assert!(lacks.is_none(), "{lacks:?}");
    fs::remove_file(dir.join("copy.dat")).unwrap();
    fs::write(dir.join(dereth_datfetch::INCOMPLETE), "").unwrap();
    assert!(files::look(&month, &f.places, &archive).is_err());
    assert_eq!(crate::world::restores::capture_file(&dir), None);
}

/// The later files of portal 40 and cell 30 in the folder `dir`, with a language file of iteration
/// `local`.
fn later_set(dir: &Path, local: u32) {
    let none: [(u32, Vec<u8>); 0] = [];
    dat_of(dir, "client_portal.dat", PORTAL_DATFILE, 40, &none);
    dat_of(dir, "client_cell_1.dat", CELL_DATFILE, 30, &none);
    let name = ModernDat::Local.file_name();
    dat_of(dir, name, LOCAL_DATFILE, local, &none);
}

#[test]
fn a_month_that_names_its_language_file_is_hosted_on_that_one_alone() {
    let f = Fixture::new("language");
    let dats = f.dir.0.join("dats");
    later_set(&dats.join("a/set"), 7);
    later_set(&dats.join("b/set"), 9);
    let asked = |local| {
        f.places.pair(Pair {
            local,
            ..pair(40, 30)
        })
    };
    assert_eq!(asked(Some(9)), Some(dats.join("b/set")));
    assert_eq!(asked(None), Some(dats.join("a/set")));
    assert_eq!(asked(Some(8)), None);
    // Its patch names it by its language.
    let patch = f
        .dir
        .0
        .join("world/patches")
        .join(OTHER_PAIR)
        .join("patch.toml");
    append(&patch, "local_English_iteration = 9\n");
    let months = months::read(&f.options.world).unwrap();
    let of = |id: &str| months::find(&months, id).unwrap().pair.unwrap().local;
    assert_eq!((of(OTHER_PAIR), of(PLAIN)), (Some(9), None));
    let month = Month {
        pair: Some(Pair {
            local: Some(8),
            ..pair(40, 30)
        }),
        ..months[3].clone()
    };
    let lacks = files::look(&month, &f.places, &Catalogue::built_in()).unwrap_err();
    assert!(
        lacks.said[0].contains("portal 40, cell 30, language 8"),
        "{lacks:?}"
    );
}

/// A folder named with `--dats` is looked in first; what it doesn't hold is downloaded like anything
/// else, and what isn't to be downloaded is told with its size.
#[test]
fn data_files_the_named_folders_do_not_hold_are_downloaded() {
    let f = Fixture::new("named");
    let archive = Catalogue::built_in();
    let set = archive.sets.iter().find(|s| s.id == INFILTRATION).unwrap();
    let mut month = months::read(&f.options.world).unwrap().remove(1);
    month.pair = files::pair_of(set);
    let mut places = f.places.clone();
    assert!(!places.dats.is_empty() && places.offline);
    let lacks = files::look(&month, &places, &archive).unwrap_err();
    assert_eq!(lacks.bytes, Some(set.download_bytes()), "{lacks:?}");
    places.captures.clear();
    let more = files::look(&month, &places, &archive).unwrap_err();
    assert!(more.said.len() > 1 && more.bytes > lacks.bytes, "{more:?}");
    // A folder that isn't there can't be downloaded.
    places.captures = vec![f.dir.0.join("nowhere")];
    let nowhere = files::look(&month, &places, &archive).unwrap_err();
    assert_eq!(nowhere.bytes, None);
    let places = Places {
        offline: false,
        ..f.places.clone()
    };
    let needs = files::look(&month, &places, &archive).unwrap();
    assert_eq!(needs.pair, Need::Get(set.clone()));
}

#[test]
fn a_world_database_that_is_not_here_is_fetched_or_when_offline_missing() {
    let f = Fixture::new("dumps");
    let mut asked = months::read(&f.options.world).unwrap().remove(0);
    let sixteen = &empyrean_common::world_release::SIXTEEN_PY;
    let pin = empyrean_world_db::checkpoint::Pin {
        world: sixteen,
        source: "a release".into(),
        tag: "v0.0.1".into(),
        dataset_id: String::new(),
        era: None,
    };
    asked.pins.push(pin.clone());
    let look = |places: &Places| files::look(&asked, places, &Catalogue::built_in());
    let mut places = f.places.clone();
    let why = look(&places).unwrap_err().said.join("\n");
    assert!(why.contains(&sixteen.sql_name("v0.0.1")), "{why}");
    places.offline = false;
    assert_eq!(look(&places).unwrap().dumps, [pin]);
    // A folder named for them is where they are, or they are missing.
    let dumps = f.dir.0.join("dumps");
    fs::create_dir_all(&dumps).unwrap();
    places.dumps = Some(dumps.clone());
    assert!(look(&places).is_err());
    fs::write(dumps.join(sixteen.sql_name("v0.0.1")), "").unwrap();
    assert!(look(&places).unwrap().dumps.is_empty());
}

#[test]
fn files_are_found_in_the_launchers_library_and_where_downloads_are_kept() {
    let f = Fixture::new("found");
    let root = &f.dir.0;
    let launcher = root.join("launcher");
    fs::create_dir_all(&launcher).unwrap();
    let library = root.join("my library");
    let state = serde_json::json!({
        "dat_sets": [{ "id": "a", "path": root.join("dats/pair"), "kind": "classic" }],
        "settings": { "library_dir": library },
    });
    fs::write(launcher.join("launcher-state.json"), state.to_string()).unwrap();
    let env: BTreeMap<&str, OsString> = [
        ("DERETH_STATE_DIR", launcher.clone().into()),
        ("LOCALAPPDATA", root.join("cache").into()),
        ("HOME", root.join("cache").into()),
    ]
    .into();
    let here = Places::here(&|name| env.get(name).cloned()).unwrap();
    assert!(here.fetched.starts_with(root.join("cache")));
    assert_eq!(here.pair(pair(5, 4)), Some(root.join("dats/pair")));
    assert_eq!(here.pair(pair(5, 8)), None);

    // The captures: one in the launcher's library, one downloaded before.
    let months = months::read(&f.options.world).unwrap();
    let put = |id: &str, to: &Path| {
        fs::create_dir_all(to.join("captures")).unwrap();
        fs::rename(root.join("captures").join(id), to.join("captures").join(id)).unwrap();
    };
    put("portal-1999-10-31", &library);
    put("cell-1999-10-09", &here.fetched);
    let needs = files::look(&months[1], &here, &Catalogue::built_in()).unwrap();
    assert_eq!(needs.pair, Need::Here(root.join("dats/pair")));
    let at = |to: &Path, id: &str, file: &str| Need::Here(to.join("captures").join(id).join(file));
    assert_eq!(
        needs.captures["portal-1999-10-31"],
        at(&library, "portal-1999-10-31", "portal.dat")
    );
    assert_eq!(
        needs.captures["cell-1999-10-09"],
        at(&here.fetched, "cell-1999-10-09", "cell.dat")
    );
    // One a download left unfinished isn't here.
    let unfinished = library
        .join("captures/portal-1999-10-31")
        .join(".incomplete");
    fs::write(unfinished, "").unwrap();
    let needs = files::look(&months[1], &here, &Catalogue::built_in()).unwrap();
    assert!(matches!(needs.captures["portal-1999-10-31"], Need::Get(_)));
}

/// The archive's host as the test runs it, keeping one file.
struct OneArchive {
    file: Archived,
    asked: Mutex<usize>,
}

impl Net for OneArchive {
    fn post(&self, _: &str, _: &str, _: Option<&str>) -> Result<Answer, String> {
        *self.asked.lock().unwrap() += 1;
        Ok(Answer::Body(self.file.api_reply("https://a.example/f")))
    }
    fn get(&self, url: &str, piece: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<u16, String> {
        let (from, to) = url.rsplit('/').next().unwrap().split_once('-').unwrap();
        let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
        piece(&mut self.file.cipher[from..=to].to_vec());
        Ok(200)
    }
}

#[test]
fn a_capture_that_is_not_here_is_downloaded_once_and_the_month_is_hosted() {
    use std::io::Write as _;
    let mut f = Fixture::new("download");
    let id = "portal-1999-10-31";
    let file = f.dir.0.join("captures").join(id).join("portal.dat");
    let bytes = fs::read(&file).unwrap();
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("portal.dat", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&bytes).unwrap();
    let zip = zip.finish().unwrap().into_inner();
    let net = OneArchive {
        file: kept_by_the_archive("AbCdEfGh", "a.zip", &zip, 3),
        asked: Mutex::new(0),
    };
    let mut list = serde_json::to_value(Catalogue::built_in()).unwrap();
    let captures = list["captures"].as_array_mut().unwrap();
    let listed = captures.iter_mut().find(|c| c["id"] == id).unwrap();
    listed["archives"] = serde_json::json!([{
        "format": "zip",
        "size": zip.len(),
        "mirrors": [{ "link": net.file.link() }],
        "files": [{
            "name": "portal.dat",
            "size": bytes.len(),
            "sha256": crate::fetch::sha256_of(&bytes),
        }]
    }]);
    let list = Catalogue::parse(&list.to_string()).unwrap();
    f.places.offline = false;
    f.options.month = FIRST.into();
    let (steps, said) = told();
    host(&f.options, &f.places, &list, &net, &steps).unwrap();
    // A program is told the download as it comes in, by its bytes, and what comes after it.
    let said = said.lock().unwrap().clone();
    let [downloads @ .., whole, unpacking, building] = said.as_slice() else {
        panic!("{said:?}");
    };
    assert!(downloads.iter().all(|d| d["step"] == "downloading"));
    assert_eq!(unpacking["step"], "unpacking");
    assert_eq!(unpacking["what"], whole["what"]);
    assert_eq!(building, &serde_json::json!({ "step": "building" }));
    assert_eq!(whole["step"], "downloading");
    assert!(whole["what"].as_str().unwrap().starts_with("the capture "));
    assert_eq!(whole["done"], whole["total"]);
    assert!(whole["total"].as_u64() > Some(0), "{whole}");
    assert_eq!(*net.asked.lock().unwrap(), 1);
    assert_eq!(f.served("pair").0[&ICON], "winter");
    let kept = f
        .places
        .fetched
        .join("captures")
        .join(id)
        .join("portal.dat");
    assert_eq!(fs::read(kept).unwrap(), bytes);

    // The next time it is here.
    f.options.out = f.dir.0.join("again");
    host(&f.options, &f.places, &list, &NoArchive, &Steps::default()).unwrap();
}

/// An address the test answers for: a status, and a body sent a piece at a time.
struct OneFile {
    status: u16,
    body: Vec<u8>,
    asked: Mutex<Vec<String>>,
}

impl OneFile {
    fn new(status: u16, body: &[u8]) -> Self {
        Self {
            status,
            body: body.to_vec(),
            asked: Mutex::default(),
        }
    }

    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

impl Net for OneFile {
    fn post(&self, url: &str, _: &str, _: Option<&str>) -> Result<Answer, String> {
        panic!("asked {url}")
    }
    fn get(&self, url: &str, piece: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<u16, String> {
        self.asked.lock().unwrap().push(url.to_owned());
        for part in self.body.chunks(1 << 20) {
            if !piece(&mut part.to_vec()) {
                break;
            }
        }
        Ok(self.status)
    }
}

#[test]
fn an_image_file_is_got_once_and_only_the_one_named_is_kept() {
    use dereth_datfetch::files::{image, image_held};
    let dir = Scratch::new("host-image");
    let captures = dir.0.join("captures");
    let (file, url) = (b"a picture".as_slice(), "https://a.example/a.jpg");
    let named = crate::fetch::sha256_of(file);
    // Refused before anything is asked: no HTTPS, or a name that is no SHA-256.
    for (url, named) in [
        ("http://a.example/a.jpg", named.as_str()),
        ("file:///etc/passwd", &named),
        (url, "../../elsewhere"),
        (url, ""),
    ] {
        assert!(
            image(&captures, url, named, &NoArchive).is_err(),
            "{url} {named}"
        );
    }
    // Answered with something else, nothing is kept.
    let large = vec![0; 40 << 20];
    for (net, why) in [
        (OneFile::new(404, b"gone"), "404"),
        (OneFile::new(200, b"another"), "not the one named"),
        (OneFile::new(200, &large), "too large"),
    ] {
        let e = image(&captures, url, &named, &net).unwrap_err();
        assert!(e.contains(why), "{e}");
        assert_eq!(net.asked(), 1, "asked once, never again by itself");
        assert!(!captures.exists());
    }
    let path = image(&captures, url, &named, &OneFile::new(200, file)).unwrap();
    assert_eq!(path, captures.join(&named).join("image.jpg"));
    assert_eq!(fs::read(&path).unwrap(), file);
    assert_eq!(image(&captures, url, &named, &NoArchive), Ok(path.clone()));
    // One changed since is not the file, and is got again.
    fs::write(&path, b"spoiled").unwrap();
    assert_eq!(image_held(&captures, &named), None);
    assert_eq!(
        image(&captures, url, &named, &OneFile::new(200, file)),
        Ok(path)
    );
}

/// Has the first month of the fixture in `root` show the picture in the file of the bytes
/// "a picture": its SHA-256.
fn shows_a_picture(root: &Path) -> String {
    let named = crate::fetch::sha256_of(b"a picture");
    let logo = [ADDED.to_le_bytes(), 6u32.to_le_bytes()].concat();
    let records = [
        (SETUP, b"plain".to_vec()),
        (ICON, b"winter".to_vec()),
        (ADDED, logo),
    ];
    let capture = root.join("captures/portal-1999-10-31");
    dat_of(&capture, "portal.dat", PORTAL_DATFILE, 3, &records);
    fs::write(
        root.join("world/patches").join(FIRST).join("restore.toml"),
        format!(
            "[portal]\nbase = 5\nsteps = [{{ whole = \"portal-1999-10-31\" }}, \
             {{ image = {ICON}, url = \"https://a.example/a.jpg\", sha256 = \"{named}\", or = {ADDED} }}]\n\
             [cell]\nbase = 4\nsteps = [{{ whole = \"cell-1999-10-09\" }}]\n"
        ),
    )
    .unwrap();
    named
}

#[test]
fn a_month_is_hosted_without_a_picture_that_cannot_be_got() {
    let mut f = Fixture::new("picture");
    let root = f.dir.0.clone();
    shows_a_picture(&root);
    // Offline it isn't asked for, and isn't missing.
    f.host(FIRST).unwrap();
    f.places.offline = false;
    f.options.month = FIRST.into();
    for (out, net) in [
        ("gone", OneFile::new(404, b"")),
        // This one is the file named, but no picture.
        ("here", OneFile::new(200, b"a picture")),
    ] {
        f.options.out = root.join(out);
        host(
            &f.options,
            &f.places,
            &Catalogue::built_in(),
            &net,
            &Steps::default(),
        )
        .unwrap();
        assert_eq!(*net.asked.lock().unwrap(), ["https://a.example/a.jpg"]);
        let shown = &f.served("pair").0[&ICON];
        assert!(
            shown.starts_with('\u{1}'),
            "the other picture, under this one's id"
        );
    }
    // Kept now, so the next setup asks for nothing.
    f.options.out = root.join("again");
    host(
        &f.options,
        &f.places,
        &Catalogue::built_in(),
        &NoArchive,
        &Steps::default(),
    )
    .unwrap();
}

/// A server that sends every request on to `to`, over a connection that is never made.
mod sent_on {
    use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
    use ureq::unversioned::transport::{
        Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, Transport,
    };
    use ureq::Error;

    #[derive(Debug)]
    pub(super) struct To(pub(super) &'static str);

    pub(super) struct Line {
        buffers: LazyBuffers,
        answer: Option<String>,
    }

    impl std::fmt::Debug for Line {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Line")
        }
    }

    impl Connector for To {
        type Out = Line;
        fn connect(&self, to: &ConnectionDetails, _: Option<()>) -> Result<Option<Line>, Error> {
            assert_eq!(to.uri.scheme_str(), Some("https"), "asked {}", to.uri);
            Ok(Some(Line {
                buffers: LazyBuffers::new(4096, 4096),
                answer: Some(format!(
                    "HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\n\r\n",
                    self.0
                )),
            }))
        }
    }

    impl Transport for Line {
        fn buffers(&mut self) -> &mut dyn Buffers {
            &mut self.buffers
        }
        fn transmit_output(&mut self, _: usize, _: NextTimeout) -> Result<(), Error> {
            Ok(())
        }
        fn await_input(&mut self, _: NextTimeout) -> Result<bool, Error> {
            let Some(answer) = self.answer.take() else {
                return Ok(false);
            };
            self.buffers.input_append_buf()[..answer.len()].copy_from_slice(answer.as_bytes());
            self.buffers.input_appended(answer.len());
            Ok(true)
        }
        fn is_open(&mut self) -> bool {
            false
        }
        fn is_tls(&self) -> bool {
            true
        }
    }

    /// Every name is this computer's.
    #[derive(Debug)]
    pub(super) struct Here;

    impl Resolver for Here {
        fn resolve(
            &self,
            _: &ureq::http::Uri,
            _: &ureq::config::Config,
            _: NextTimeout,
        ) -> Result<ResolvedSocketAddrs, Error> {
            let mut all = self.empty();
            all.push(([127, 0, 0, 1], 9).into());
            Ok(all)
        }
    }
}

#[test]
fn a_request_sent_on_to_another_scheme_goes_no_further() {
    for to in ["http://a.example/b.jpg", "ftp://a.example/b.jpg"] {
        let agent = ureq::Agent::with_parts(files::Https::config(), sent_on::To(to), sent_on::Here);
        let e = agent.get("https://a.example/a.jpg").call().unwrap_err();
        assert!(matches!(e, ureq::Error::RequireHttpsOnly(_)), "{to}: {e:?}");
    }
}

#[test]
fn a_hosted_month_is_a_folder_its_server_starts_from() {
    let mut f = Fixture::new("folder");
    f.options.listen = Some("127.0.0.1:9040".parse().unwrap());
    let said = f.host("sudden season").unwrap();
    assert!(said.contains("empyrean-server --config"), "{said}");
    assert!(said.contains("127.0.0.1:9040"), "{said}");

    let c = f.config();
    assert_eq!(c.server.world_name, format!("Dereth: {FIRST}"));
    assert_eq!(c.server.network.host, "127.0.0.1");
    assert_eq!(c.server.network.port, 9040);
    assert_eq!(c.server.status_address, "127.0.0.1:9140");
    assert!(
        c.server.publish_portals,
        "plugins plan over the month's own portals"
    );
    assert_eq!(c.era.profile, EraId::Launch);
    let pair = f.dir.0.join("dats").join("pair");
    assert_eq!(Path::new(&c.server.dat_files_directory), pair);
    let pack = PackContent::open(&f.out(&c.server.world_pack_path)).unwrap();
    assert!(pack.get_landblock_instance_by_guid(0x7A9B_4001).is_some());

    // Its files are the month's, over the pair, under a key of its own.
    let (icons, revisions) = f.served("pair");
    assert_eq!(icons[&ICON], "winter");
    assert_eq!(icons[&ADDED], "snow");
    assert_eq!(revisions, 1);

    let readme = fs::read_to_string(f.out(README)).unwrap();
    let bits = EraFeatureBits::of(EraId::Launch.features());
    let classic = format!("--classic-dat-dir {}", pair.display());
    for part in [
        "-h 127.0.0.1 -p 9040",
        "--connect 127.0.0.1:9040",
        &format!("this month's are in\n{}\n", pair.display()),
        &classic,
        &format!("--era launch --era-features {bits}"),
    ] {
        assert!(readme.contains(part), "{part}: {readme}");
    }
    assert_eq!(f.names(""), [README, CONFIG, folder::MAKING, MONTHS]);
}

/// The folder's record has the month's systems, those its patch turned on or off among them.
#[test]
fn a_months_record_says_which_systems_it_has() {
    let f = Fixture::new("systems");
    let patch = f.dir.0.join("world/patches").join(FIRST);
    fs::write(
        patch.join("features.toml"),
        "features_on = [\"squelch_filters\"]\nfeatures_off = []\n",
    )
    .unwrap();
    f.host(FIRST).unwrap();
    let mut month = EraId::Launch.features();
    assert!(!month.squelch_filters);
    month.squelch_filters = true;
    let systems: BTreeMap<String, bool> = month.iter().map(|(s, on)| (s.into(), on)).collect();
    assert_eq!(f.record().systems, systems);
}

/// A world in the folder `own` that begins at the first month of the world whose file is `from`, with
/// an update of its own.
fn begun(own: &Path, from: &str) {
    begun_at(own, from, FIRST, "2000-01");
}

/// The same, which begins at the month `at` and whose update is in the month `in_month`.
fn begun_at(own: &Path, from: &str, at: &str, in_month: &str) {
    let patch = own.join(format!("patches/{in_month}-mine"));
    fs::create_dir_all(patch.join("packs/fixes")).unwrap();
    fs::write(
        own.join("world.toml"),
        format!("format_version = 1\nkey = \"own\"\ntitle = \"My Realm\"\ngame = \"ac1\"\nlineage = [\"{in_month}-mine\"]\n[ids]\nclasses = [3000000, 3999999]\n[from]\nworld = \"{from}\"\nkey = \"other\"\nmonth = \"{at}\"\n"),
    )
    .unwrap();
    fs::write(
        patch.join("patch.toml"),
        format!("id = \"{in_month}-mine\"\ntitle = \"Mine\"\ndate = \"{in_month}-01\"\nafter = \"{at}\"\nstatus = \"written\"\npacks = [\"fixes\"]\n"),
    )
    .unwrap();
    let pack = "name = \"fixes\"\nversion = \"1\"\n";
    fs::write(patch.join("packs/fixes/pack.toml"), pack).unwrap();
    // A class of its own, and one of the other world's changed.
    let rows = "[[weenie]]\nclass = 11\nint = { Value = 77 }\n";
    fs::write(patch.join("packs/fixes/rows.toml"), rows).unwrap();
}

/// A world that begins at a month of another is hosted as that month is: over its files, with its
/// pictures and its systems, one that the other world only turns on later still off.
#[test]
fn a_world_that_begins_at_a_month_of_another_is_hosted_under_its_own_name() {
    let mut f = Fixture::new("begun");
    let other = f.dir.0.join("world");
    let text = fs::read_to_string(other.join("world.toml")).unwrap();
    fs::write(other.join("world.toml"), format!("key = \"other\"\n{text}")).unwrap();
    fs::write(
        other.join("patches").join(OTHER_PAIR).join("features.toml"),
        "features_on = [\"squelch_filters\"]\n",
    )
    .unwrap();
    f.host(FIRST).unwrap();
    let (systems, served) = (f.record().systems, f.served("pair"));

    let own = f.dir.0.join("own");
    begun(&own, "../world/world.toml");
    f.options.world = own.join("world.toml");
    f.options.out = f.dir.0.join("hosted-own");
    f.host("2000-01").unwrap();
    let c = f.config();
    assert_eq!(c.server.world_name, "My Realm: Mine");
    assert_eq!(f.record().systems, systems);
    assert_eq!(f.served("pair").0, served.0);
    let readme = fs::read_to_string(f.out(README)).unwrap();
    assert!(readme.contains("run this in your world's folder"));
    let pack = PackContent::open(&f.out(&c.server.world_pack_path)).unwrap();
    assert!(pack.get_landblock_instance_by_guid(0x7A9B_4001).is_some());
    // Another month of the other world, before its own, is there to be hosted too.
    f.options.out = f.dir.0.join("hosted-first");
    f.host(FIRST).unwrap();
    assert_eq!(f.config().server.world_name, format!("My Realm: {FIRST}"));
}

/// The land of block `lb`, flat, as the older files have it.
fn flat(lb: u32) -> (u32, Vec<u8>) {
    let id = lb << 16 | 0xFFFF;
    let mut out = vec![0; 252];
    out[..4].copy_from_slice(&id.to_le_bytes());
    out[170..251].fill(10);
    (id, out)
}

/// The hill is at the edge of its landblock, so that the one to the north has a part of it. The
/// older files don't say a version of any record.
#[test]
fn a_world_s_own_land_is_served_over_a_restored_month_and_over_base_files_as_they_are() {
    use dereth_assets::world::CellLandblock;
    use dereth_assets::Decode as _;
    use dereth_dat::testing::classic_container;

    let mut f = Fixture::new("land-edits");
    let other = f.dir.0.join("world");
    let text = fs::read_to_string(other.join("world.toml")).unwrap();
    fs::write(other.join("world.toml"), format!("key = \"other\"\n{text}")).unwrap();
    let pair = f.dir.0.join("dats/pair");
    let portal = [(ICON, b"plain".to_vec()), (SETUP, b"plain".to_vec())];
    let cell = [flat(0x0101), flat(0x0102), (ROOM, b"plain".to_vec())];
    fs::write(
        pair.join("portal.dat"),
        classic_container(0x400, 5, &portal),
    )
    .unwrap();
    fs::write(pair.join("cell.dat"), classic_container(0x100, 4, &cell)).unwrap();

    for month in [FIRST, PLAIN] {
        let own = f.dir.0.join(format!("own-{month}"));
        begun(&own, "../world/world.toml");
        for file in ["world.toml", "patches/2000-01-mine/patch.toml"] {
            let text = fs::read_to_string(own.join(file)).unwrap();
            fs::write(own.join(file), text.replace(FIRST, month)).unwrap();
        }
        let edits = own.join("patches/2000-01-mine/packs/fixes/edits/landblocks");
        fs::create_dir_all(&edits).unwrap();
        let hill = "[[vertex]]\nat = [2, 8]\nheight = 50\n";
        fs::write(edits.join("0101.toml"), hill).unwrap();
        f.options.world = own.join("world.toml");
        f.options.out = f.dir.0.join(format!("hosted-{month}"));
        let height = |lb: u32, y: usize| {
            let base = DatFile::open(&pair.join("cell.dat")).unwrap();
            let overlay = OverlayDir::new(&f.out(&f.config().dat_overlay.path)).unwrap();
            let over = overlay
                .layer_over(ModernDat::Cell, &base, Some(&f.record().world_key))
                .unwrap()?;
            let id = DataId(lb << 16 | 0xFFFF);
            let bytes = over.record(id).map(|_| over.read(id).unwrap())?;
            let land = CellLandblock::decode_payload_for(EraId::Infiltration, id, &bytes);
            Some(land.unwrap().height[2 * 9 + y])
        };
        // The month it begins at keeps its land.
        f.host(month).unwrap();
        assert_eq!((height(0x0101, 8), height(0x0102, 0)), (None, None));
        f.host("2000-01-mine").unwrap();
        assert_eq!(height(0x0101, 8), Some(50), "{month}");
        assert_eq!(height(0x0102, 0), Some(50), "{month}");
        assert_eq!(height(0x0101, 7), Some(10));
    }
}

/// A land for the world of `f` in the folder `at`, made by the recipe that world gives or by
/// another, over the later files in `pair`.
fn build_land(f: &Fixture, at: &Path, pair: &Path, own: bool) {
    use dereth_dat::overlay::OverlayWriter;
    use dereth_pack::land::{read, BuiltLand, LAND_RECORD};
    fs::create_dir_all(at).unwrap();
    let recipe = read(&f.options.world).unwrap().unwrap().recipe_hex();
    let built = BuiltLand {
        format: 1,
        revision: 1,
        recipe: if own { recipe } else { "0".repeat(64) },
        recipe_generation: 1,
        land: 1001,
        world: "own land 1001".to_owned(),
        content: "0".repeat(64),
    };
    let base = DatFile::open(&ModernDat::Portal.in_dir(pair)).unwrap();
    let file = OverlayDir::new(at).unwrap().container(ModernDat::Portal);
    let mut portal =
        OverlayWriter::open_or_create(&file, &base, "client_portal.dat", "own", 1).unwrap();
    let record = built.record();
    portal.put(DataId(LAND_RECORD), &record, 1, 1, 1).unwrap();
    portal.flush(1).unwrap();
}

/// A world on a land of its own says no iterations: its files are the end-of-retail ones with that
/// land over them, which the server reads where it was built.
#[test]
fn a_month_of_a_world_on_its_own_land_is_hosted_on_that_land_where_it_is() {
    let mut f = Fixture::new("own-land");
    let own = f.dir.0.join("own");
    f.options.world = world(&own, &drawn(), &[(PLAIN, None)]);
    let text = fs::read_to_string(&f.options.world).unwrap();
    assert!(text.contains("format_version = 1\n"), "{text}");
    let text = text.replace("format_version = 1\n", "format_version = 2\n");
    let head = "key = \"isle\"\ntitle = \"My Isle\"\nera = \"eor\"\n";
    let land = "[land]\nland_format = 1\nrecipes = \"recipes.tsv\"\n";
    fs::write(&f.options.world, format!("{head}{text}{land}")).unwrap();
    let last = Catalogue::built_in();
    let last = &last.set(END_OF_RETAIL).unwrap().iterations;
    let (portal, cell) = (last.portal.unwrap(), last.cell.unwrap());
    let pair = f.dir.0.join("dats/last");
    let records = [(SETUP, b"plain".to_vec()), (ICON, b"plain".to_vec())];
    dat_of(&pair, "client_portal.dat", PORTAL_DATFILE, portal, &records);
    let records = [(ROOM, b"plain".to_vec())];
    dat_of(&pair, "client_cell_1.dat", CELL_DATFILE, cell, &records);
    // A server opens the language file with the pair.
    let language = "client_local_English.dat";
    dat_of(&pair, language, LOCAL_DATFILE, 1, &[]);
    let library = f.dir.0.join("library");
    fs::create_dir_all(&library).unwrap();
    f.places.dats.push(library.clone());
    let rows = f.dir.0.join("rows");
    rows_in(&rows, &drawn());
    f.options.rows = Some(rows);

    // One of another recipe is no land for it, and neither is one that is still being built.
    build_land(&f, &library.join("another/overlay"), &pair, false);
    build_land(&f, &library.join(".building/overlay"), &pair, true);
    let why = f.host(PLAIN).unwrap_err();
    assert!(
        why.contains("The land of My Isle is not on this computer"),
        "{why}"
    );
    assert!(!f.options.out.exists());

    let land = library.join("isle/overlay");
    build_land(&f, &land, &pair, true);
    // Made again, and then of the world's own rows, which are checked on that land.
    for given in [true, true, false] {
        if !given {
            f.options.rows = None;
        }
        f.host(PLAIN).unwrap();
        let c = f.config();
        assert_eq!(Path::new(&c.dat_overlay.path), land);
        assert_eq!(Path::new(&c.server.dat_files_directory), pair);
        assert_eq!(c.server.world_name, format!("My Isle: {PLAIN}"));
        assert!(!f.names(MONTHS).iter().any(|m| {
            f.out(MONTHS)
                .join(m)
                .join(crate::world::stage::OVERLAY)
                .exists()
        }));
        assert!(land.join("overlay_portal.dat").is_file());
    }
}

/// The client's classic interface is drawn from the files of February 2005 whatever the month, so
/// a month drawn from the later files names them too, when they are on this computer.
#[test]
fn a_month_drawn_from_the_later_files_names_the_2005_files_to_its_client() {
    let f = Fixture::new("classic-files");
    let world = f.dir.0.join("world/patches").join(OTHER_PAIR);
    fs::write(world.join("features.toml"), "era = \"eor\"\n").unwrap();
    f.host(OTHER_PAIR).unwrap();
    let readme = || fs::read_to_string(f.out(README)).unwrap();
    assert!(readme().contains("--era eor "), "{}", readme());
    assert!(!readme().contains("--classic-dat-dir"), "{}", readme());

    let older = f.dir.0.join("dats").join("2005");
    dat_of(&older, "portal.dat", PORTAL_DATFILE, 2112, &[]);
    dat_of(&older, "cell.dat", CELL_DATFILE, 1593, &[]);
    f.host(OTHER_PAIR).unwrap();
    let named = format!("--classic-dat-dir {} --era eor ", older.display());
    assert_eq!(readme().matches(&named).count(), 2, "{}", readme());
}

#[test]
fn whether_the_end_of_retail_files_are_here_is_known_before_anything_is_made() {
    let mut f = Fixture::new("end-of-retail");
    f.options.json = true;
    let has = |f: &Fixture, month: &str| {
        has_end_of_retail(&f.options.world, month, &f.places, &Catalogue::built_in())
    };
    let found = |f: &Fixture, month: &str| {
        let said: serde_json::Value = serde_json::from_str(&f.host(month).unwrap()).unwrap();
        said["end_of_retail"].as_bool().unwrap()
    };
    assert_eq!(has(&f, OTHER_PAIR), Ok(false));
    assert!(!f.options.out.exists() && !f.places.fetched.exists());
    assert!(!found(&f, OTHER_PAIR));

    // A month that is built over them downloads them itself.
    let archive = Catalogue::built_in();
    let set = archive.set(END_OF_RETAIL).unwrap().iterations;
    let (portal, cell) = (set.portal.unwrap(), set.cell.unwrap());
    let patch = f.dir.0.join("world/patches").join(PLAIN).join("patch.toml");
    let text = fs::read_to_string(&patch).unwrap();
    let text = text
        .replace(
            "portal_iteration = 5",
            &format!("portal_iteration = {portal}"),
        )
        .replace("cell_iteration = 4", &format!("cell_iteration = {cell}"));
    fs::write(&patch, text).unwrap();
    assert_eq!(has(&f, PLAIN), Ok(true));
    assert_eq!(has(&f, OTHER_PAIR), Ok(false));

    // Wherever they are, the month finds them where the question did.
    let kept = f.places.fetched.join("sets").join(END_OF_RETAIL);
    dat_of(&kept, "client_portal.dat", PORTAL_DATFILE, portal, &[]);
    dat_of(&kept, "client_cell_1.dat", CELL_DATFILE, cell, &[]);
    assert_eq!(
        has(&f, OTHER_PAIR),
        Ok(false),
        "no client opens without the language file"
    );
    let name = ModernDat::Local.file_name();
    let local = set.local.unwrap();
    dat_of(&kept, name, LOCAL_DATFILE, local, &[]);
    assert_eq!(has(&f, OTHER_PAIR), Ok(true));
    assert!(found(&f, OTHER_PAIR));
    assert!(has(&f, "2001-01").is_err(), "no month of this world");
}

#[test]
fn folders_named_from_where_a_person_stands_are_known_from_anywhere() {
    let ask = |line: &str| {
        let args: Vec<String> = line.split(' ').map(Into::into).collect();
        let mut places = Places::default();
        asked(&args, &mut places).map(|a| (a, places))
    };
    let line = "2003-06 --out hosted --dats old --dats dats --keep library";
    let (Asked::Host(o), places) = ask(line).unwrap() else {
        panic!("asked for the list")
    };
    let here = std::env::current_dir().unwrap();
    assert_eq!((o.month.as_str(), o.out), ("2003-06", here.join("hosted")));
    assert_eq!(places.dats, [here.join("old"), here.join("dats")]);
    assert_eq!(places.fetched, here.join("library"));
    assert_eq!(o.world, Path::new("world.toml"));
    assert!(matches!(ask("--list"), Ok((Asked::List(_), _))));
    let line = "2003-06 --end-of-retail --world w --dats dats";
    let (Asked::EndOfRetail { world, month }, places) = ask(line).unwrap() else {
        panic!("asked for something else")
    };
    assert_eq!((world.to_str(), month.as_str()), (Some("w"), "2003-06"));
    assert_eq!(places.dats, [here.join("dats")]);
    for wrong in [
        "2003-06",
        "--out x",
        "2003-06 2003-07 --out x",
        "2003-06 --out x --dat y",
        "--end-of-retail",
    ] {
        assert!(ask(wrong).unwrap_err().starts_with("usage"), "{wrong}");
    }
}

#[test]
fn two_hosted_worlds_never_share_a_key() {
    let mut f = Fixture::new("keys");
    f.host("base").unwrap();
    let one = f.record().world_key;
    f.options.out = f.dir.0.join("another");
    f.host("base").unwrap();
    assert_ne!(f.record().world_key, one);
}

#[test]
fn a_world_moves_on_with_its_characters_copied_aside_and_its_settings_kept() {
    let mut f = Fixture::new("move");
    f.options.name = Some("My Dereth".into());
    f.host("base").unwrap();
    f.options.name = None;
    assert_eq!(f.served("pair").0[&ICON], "launch");
    let key = f.record().world_key;
    f.played("CREATE TABLE marker (a); INSERT INTO marker VALUES (1);");
    let text = fs::read_to_string(f.out(CONFIG)).unwrap();
    let text = text
        .replace("port = 9000", "port = 9050 # mine")
        .replace("publish_portals = true", "publish_portals = false")
        .replace("/overlay\"", "/overlay\" # its files")
        + "\n[server.accounts]\nallow_auto_account_creation = false\n";
    fs::write(f.out(CONFIG), &text).unwrap();

    let said = f.host(FIRST).unwrap();
    assert!(said.contains("Moved on from base"), "{said}");
    let c = f.config();
    assert_eq!(c.server.world_name, "My Dereth");
    assert_eq!(c.server.network.port, 9050);
    assert!(!c.server.publish_portals, "turned off, it stays off");
    assert!(!c.server.accounts.allow_auto_account_creation);
    let now = fs::read_to_string(f.out(CONFIG)).unwrap();
    assert!(now.contains("port = 9050 # mine"), "{now}");
    let files = format!("path = \"months/{FIRST}/overlay\" # its files\n");
    assert!(now.contains(&files), "{now}");
    assert!(now.contains(&format!("months/{FIRST}/world.pack")), "{now}");
    // The client's files go on from those it has: the same key, one revision more.
    assert_eq!(f.record().world_key, key);
    let (icons, revisions) = f.served("pair");
    assert_eq!((icons[&ICON].as_str(), revisions), ("winter", 2));
    let backups = f.names(BACKUPS);
    assert_eq!(backups.len(), 1);
    let copy = f.out(BACKUPS).join(&backups[0]);
    assert_eq!(markers(&copy), 1, "the characters are in the copy");
    assert_eq!(f.names(MONTHS), [FIRST, "base"]);

    // The same month again takes in what changed in it, and only one month back is kept.
    let said = f.host(FIRST).unwrap();
    assert!(said.contains("Made again."), "{said}");
    let again = format!("{FIRST}-2");
    assert_eq!(f.names(MONTHS), [FIRST, again.as_str()]);
    // The pair as it is takes back what the months changed.
    f.host(PLAIN).unwrap();
    assert_eq!(f.names(MONTHS), [again.as_str(), PLAIN]);
    let (icons, _) = f.served("pair");
    assert_eq!(icons[&ICON], "plain");
    assert_eq!(icons.get(&ADDED), None);
    assert_eq!(f.record().world_key, key);
}

#[test]
fn a_month_whose_rows_are_given_is_hosted_with_them_and_keeps_its_files_when_made_again() {
    let mut f = Fixture::new("rows");
    let world = f.options.world.clone();
    let month = || crate::world::content(&world, Some(FIRST), None, &[], None).unwrap();
    let rows = |name: &str, value: i32| {
        let mut c = month();
        let apple = c.weenies.iter_mut().find(|w| w.class_id == 11).unwrap();
        apple.weenie_properties_int[0].value = value;
        let to = f.dir.0.join(name);
        rows_in(&to, &c);
        Some(to)
    };
    let (one, two) = (rows("one", 21), rows("two", 22));
    let worth = |f: &Fixture| {
        let pack = PackContent::open(&f.out(&f.config().server.world_pack_path)).unwrap();
        let apple = pack.get_weenie(11).unwrap();
        apple.weenie_properties_int[0].value
    };
    f.options.rows = one;
    f.options.json = true;
    // The first line says which month it is, the last what a program needs: the rest is for people.
    let said: serde_json::Value = serde_json::from_str(&f.host(FIRST).unwrap()).unwrap();
    assert_eq!(said["config"], f.out(CONFIG).to_str().unwrap());
    assert_eq!(
        (&said["host"], &said["port"]),
        (&"127.0.0.1".into(), &9000.into())
    );
    let pair = f.dir.0.join("dats").join("pair");
    let bits = EraFeatureBits::of(EraId::Launch.features()).to_string();
    let switches = [
        "--classic-dat-dir",
        pair.to_str().unwrap(),
        "--era",
        "launch",
        "--era-features",
        &bits,
    ];
    assert_eq!(said["client"], serde_json::json!(switches));
    assert_eq!(said["end_of_retail"], false, "none is on this computer");
    assert_eq!(worth(&f), 21);
    assert_eq!(f.served("pair").0[&ICON], "winter");

    // Made again: other rows, the same files, and no revision more for a player to be sent.
    let of_files = |f: &Fixture| f.out(&f.config().dat_overlay.path);
    fs::write(of_files(&f).join("mark"), "").unwrap();
    f.options.rows = two;
    f.host(FIRST).unwrap();
    assert_eq!(worth(&f), 22);
    assert!(
        of_files(&f).join("mark").exists(),
        "they are taken as they were"
    );
    let (icons, revisions) = f.served("pair");
    assert_eq!((icons[&ICON].as_str(), revisions), ("winter", 1));

    // Files that are to be made otherwise are made anew.
    let recipe = f
        .dir
        .0
        .join("world/patches")
        .join(FIRST)
        .join("restore.toml");
    let text = fs::read_to_string(&recipe).unwrap();
    fs::write(
        &recipe,
        text.replace("portal-1999-10-31", "portal-1999-10-09"),
    )
    .unwrap();
    f.host(FIRST).unwrap();
    assert!(!of_files(&f).join("mark").exists());
    assert_eq!(f.served("pair").0[&ICON], "launch");
}

#[test]
fn files_that_went_without_a_picture_are_made_anew_once_it_is_here() {
    let mut f = Fixture::new("rows-picture");
    let root = f.dir.0.clone();
    let named = shows_a_picture(&root);
    let content = crate::world::content(&f.options.world, Some(FIRST), None, &[], None).unwrap();
    rows_in(&root.join("rows"), &content);
    f.options.rows = Some(root.join("rows"));
    // Whether the files that were hosted before are taken as they were.
    let kept = |f: &mut Fixture| {
        let files = |f: &Fixture| f.out(&f.config().dat_overlay.path);
        fs::write(files(f).join("mark"), "").unwrap();
        f.host(FIRST).unwrap();
        files(f).join("mark").exists()
    };
    f.host(FIRST).unwrap();
    assert!(kept(&mut f));
    let folder = root.join("captures").join(named);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("image.jpg"), "a picture").unwrap();
    assert!(!kept(&mut f));
    assert!(kept(&mut f));
}

/// How many rows the marker table of the database at `path` has.
fn markers(path: &Path) -> i64 {
    let db = empyrean_store::SqliteShard::open(path).unwrap();
    db.connection()
        .query_row("SELECT COUNT(*) FROM marker", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn a_month_over_another_pair_starts_under_a_key_of_its_own() {
    let f = Fixture::new("pairs");
    f.host(FIRST).unwrap();
    let was = f.record();
    assert_eq!(f.config().server.world_name, format!("Dereth: {FIRST}"));
    f.played("");
    f.host(OTHER_PAIR).unwrap();
    let c = f.config();
    assert_ne!(f.record().world_key, was.world_key);
    assert_eq!(c.dat_overlay.path, "", "the pair as it is needs no overlay");
    assert_eq!(
        Path::new(&c.server.dat_files_directory),
        f.dir.0.join("dats/other")
    );
    assert_eq!(c.server.world_name, format!("Dereth: {OTHER_PAIR}"));
}

#[test]
fn characters_never_go_back_to_an_earlier_month() {
    let f = Fixture::new("back");
    f.host(PLAIN).unwrap();
    // With no characters yet, any month may take the folder.
    f.host(FIRST).unwrap();
    f.played("");
    let before = fs::read_to_string(f.out(CONFIG)).unwrap();
    let why = f.host("base").unwrap_err();
    assert!(why.contains("can't go back"), "{why}");
    assert_eq!(fs::read_to_string(f.out(CONFIG)).unwrap(), before);
    assert!(!f.out(BACKUPS).exists());
}

/// A folder as the launcher keeps a world in: its own files, a configuration naming the world's
/// pack, its data files and the pair by their folders, and no `month.json`. It plays `base`, its
/// data files built elsewhere under the key `restore one`.
fn kept_by_another(f: &Fixture) -> String {
    let elsewhere = Fixture {
        options: Options {
            out: f.dir.0.join("made"),
            ..f.options.clone()
        },
        places: f.places.clone(),
        dir: Scratch(f.dir.0.join("nothing")),
    };
    elsewhere.host("base").unwrap();
    fs::create_dir_all(&f.options.out).unwrap();
    let made = elsewhere.out("months/base");
    fs::copy(made.join("world.pack"), f.out("world.pack.launch")).unwrap();
    let library = f.dir.0.join("library");
    fs::rename(made.join("overlay"), &library).unwrap();
    let key = elsewhere.record().world_key;
    let text = format!(
        "# Mine.\n[server]\nworld_name = \"Mine\"\ndat_files_directory = '{}'\n\
         world_pack_path = \"world.pack.launch\"\ninteractive_console = true\n\n\
         [dat_overlay]\npath = '{}'\n\n[era]\nprofile = \"launch\"\n",
        f.dir.0.join("dats/pair").display(),
        library.display(),
    );
    fs::write(f.out(CONFIG), text).unwrap();
    fs::write(f.out("host.json"), "{}").unwrap();
    key
}

#[test]
fn a_world_another_program_keeps_moves_on_by_the_same_rules() {
    let mut f = Fixture::new("kept");
    let key = kept_by_another(&f);
    f.played("CREATE TABLE marker (a); INSERT INTO marker VALUES (1);");
    assert!(f.host(FIRST).unwrap_err().contains("something else"));
    f.options.serves = Some("base".into());
    let (steps, said) = told();
    f.host_telling(FIRST, &steps).unwrap();
    let said: Vec<String> = said.lock().unwrap().iter().map(|l| l.to_string()).collect();
    let steps = ["backing-up", "building", "checking"];
    assert_eq!(said, steps.map(|s| format!("{{\"step\":\"{s}\"}}")));
    // The same key and one revision more, so a returning player is sent what changed.
    assert_eq!(f.record().world_key, key);
    let (icons, revisions) = f.served("pair");
    assert_eq!((icons[&ICON].as_str(), revisions), ("winter", 2));
    let backups = f.names(BACKUPS);
    assert_eq!(backups.len(), 1);
    assert_eq!(markers(&f.out(BACKUPS).join(&backups[0])), 1);
    assert_eq!(markers(&f.out("shard.db")), 1);
    let text = fs::read_to_string(f.out(CONFIG)).unwrap();
    assert!(text.starts_with("# Mine.") && text.contains("interactive_console = true"));
    assert_eq!(f.config().server.world_name, "Mine");
    assert!(
        !f.names("").contains(&README.to_owned()),
        "{:?}",
        f.names("")
    );
    assert!(f.out("host.json").is_file() && f.out("world.pack.launch").is_file());

    // The month says itself what it is from then on, whatever is said of it.
    let why = f.host("base").unwrap_err();
    assert!(why.contains("can't go back to base"), "{why}");
    assert_eq!(fs::read_to_string(f.out(CONFIG)).unwrap(), text);
}

#[test]
fn a_world_another_program_keeps_that_served_nothing_takes_any_month() {
    let mut f = Fixture::new("kept-new");
    kept_by_another(&f);
    let text = fs::read_to_string(f.out(CONFIG)).unwrap();
    let without = text.split("[dat_overlay]").next().unwrap();
    fs::write(f.out(CONFIG), without).unwrap();
    f.options.serves = Some(folder::NOTHING.into());
    f.host(FIRST).unwrap();
    assert_eq!(f.record().layer, FIRST);
    assert_eq!(f.config().server.world_name, "Mine");
    assert_eq!(f.served("pair").0[&ICON], "winter");
    assert!(!f.out(BACKUPS).exists());

    // One with characters has served something.
    fs::write(f.out(CONFIG), without).unwrap();
    f.played("");
    let why = f.host(FIRST).unwrap_err();
    assert!(why.contains("--serves"), "{why}");
}

#[test]
fn a_move_that_fails_leaves_the_folder_serving_the_month_it_did() {
    let f = Fixture::new("refused");
    f.host("base").unwrap();
    f.played(
        "CREATE TABLE IF NOT EXISTS world_numbering (id INTEGER PRIMARY KEY CHECK (id = 1), checkpoint TEXT NOT NULL);
         INSERT INTO world_numbering (id, checkpoint) VALUES (1, 'a checkpoint');
         INSERT INTO biota (id, weenie_Class_Id, weenie_Type) VALUES (0x70009005, 9621, 53);",
    );
    // A folder where the new configuration is written first, so that it can't be.
    let next = f.out(&format!("{CONFIG}.new"));
    fs::create_dir_all(&next).unwrap();
    let before = (fs::read_to_string(f.out(CONFIG)).unwrap(), f.names(""));
    let unchanged = |why: &str| {
        let now = (fs::read_to_string(f.out(CONFIG)).unwrap(), f.names(""));
        assert_eq!(now, before, "{why}");
        assert_eq!(f.names(MONTHS), ["base"], "{why}");
        assert_eq!(f.served("pair").0[&ICON], "launch");
    };
    // A saved house that is no placement of the new month's world.
    let why = f.host(FIRST).unwrap_err();
    assert!(why.contains("0x70009005"), "{why}");
    unchanged(&why);
    // Somebody's house that the new month doesn't have, under the month's own numbering.
    f.played(
        "DELETE FROM world_numbering;
         INSERT INTO character (id, account_Id, name, is_Plussed, is_Deleted) VALUES (0x50000001, 1, 'Rowan', 0, 0);
         INSERT INTO biota_properties_i_i_d (object_Id, type, value) VALUES (0x70009005, 32, 0x50000001);
         INSERT INTO biota_properties_d_i_d (object_Id, type, value) VALUES (0x70009005, 42, 11);",
    );
    let why = f.host(FIRST).unwrap_err();
    assert!(
        why.contains("House) of Rowan: this world doesn't have it"),
        "{why}"
    );
    unchanged(&why);
    // A configuration that can't be written, with the new month built.
    f.played("DELETE FROM biota;");
    let why = f.host(FIRST).unwrap_err();
    assert!(why.contains(CONFIG), "{why}");
    unchanged(&why);
    // A capture that isn't the data file it is listed as.
    let capture = f.dir.0.join("captures/portal-1999-10-31/portal.dat");
    fs::write(capture, "not one").unwrap();
    let why = f.host(FIRST).unwrap_err();
    assert!(!why.contains("0x70009005"), "{why}");
    unchanged(&why);
}

#[test]
fn a_running_server_and_a_folder_of_something_else_are_left_alone() {
    let f = Fixture::new("others");
    fs::create_dir_all(&f.options.out).unwrap();
    f.host("base").expect("an empty folder is a new one");
    let channel = f.out("admin-channel.json");
    // Whoever answers `says` there, once it was told the secret.
    let there = |says: &'static str| {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let said = serde_json::json!({
            "address": server.local_addr().unwrap().to_string(), "secret": "a secret", "pid": 1
        });
        fs::write(&channel, said.to_string()).unwrap();
        std::thread::spawn(move || {
            let (mut to, _) = server.accept().unwrap();
            let mut told = String::new();
            BufReader::new(to.try_clone().unwrap())
                .read_line(&mut told)
                .unwrap();
            assert_eq!(told, "a secret\n");
            to.write_all(says.as_bytes()).unwrap();
        })
    };
    let server = there("{\"hello\": \"empyrean\", \"world\": \"Mine\"}\n");
    let why = f.host(FIRST).unwrap_err();
    assert!(why.contains("is running"), "{why}");
    server.join().unwrap();
    assert!(channel.exists());
    // Nobody listens there any more: a server that didn't stop cleanly left it, and it goes.
    f.host(FIRST).unwrap();
    assert!(!channel.exists());
    // Another program does since.
    let other = there("HTTP/1.1 400 Bad Request\r\n\r\n");
    f.host(FIRST).unwrap();
    other.join().unwrap();
    assert!(!channel.exists());

    fs::remove_file(f.out(CONFIG)).unwrap();
    assert!(f.host("base").unwrap_err().contains("something else"));
    fs::write(f.out(CONFIG), "[server]\nworld_name = \"Mine\"\n").unwrap();
    assert!(f.host("base").unwrap_err().contains("something else"));
}

#[test]
fn a_making_that_was_stopped_leaves_nothing_the_next_one_minds() {
    let f = Fixture::new("stopped");
    let half = f.out(&format!("{MONTHS}/.empyrean-month-1/ready"));
    fs::create_dir_all(&half).unwrap();
    // Months of something else, for all anyone knows.
    assert!(f.host("base").unwrap_err().contains("something else"));
    assert!(half.is_dir());
    assert!(!f.out(folder::MAKING).exists());
    // The command that made them held the folder.
    fs::write(f.out(folder::MAKING), "").unwrap();
    f.host("base").unwrap();
    assert_eq!(f.names(MONTHS), ["base"]);
    // Stopped once more, when the folder serves a month already.
    fs::create_dir_all(&half).unwrap();
    f.host(FIRST).unwrap();
    assert!(!half.exists());
}

#[test]
fn two_commands_never_make_a_month_in_one_folder_at_once() {
    let f = Fixture::new("two");
    let other = folder::hold(&f.options.out).unwrap();
    let why = f.host("base").unwrap_err();
    assert!(why.contains("Another command is making"), "{why}");
    drop(other);
    // It came to nothing, and left nothing.
    assert!(!f.options.out.exists());
    f.host("base").unwrap();
    let other = folder::hold(&f.options.out).unwrap();
    assert!(f.host(FIRST).unwrap_err().contains("Another command"));
    drop(other);
    f.host(FIRST).unwrap();
}

#[test]
fn the_server_listens_on_this_computer_alone_unless_told_where() {
    let at = |text: &str| folder::listen(text).map(|a| a.to_string());
    assert_eq!(at("0.0.0.0").unwrap(), "0.0.0.0:9000");
    assert_eq!(at("192.168.1.5:9010").unwrap(), "192.168.1.5:9010");
    for bad in [
        "",
        "9000",
        "0.0.0.0:0",
        "0.0.0.0:65535",
        "0.0.0.0:99999",
        "here",
    ] {
        assert!(at(bad).unwrap_err().contains("--listen"), "{bad}");
    }
    let mut f = Fixture::new("listen");
    f.host("base").unwrap();
    assert_eq!(f.config().server.network.host, "127.0.0.1");
    let readme = || fs::read_to_string(f.out(README)).unwrap();
    assert!(readme().contains("Only this computer"));
    f.options.listen = Some("0.0.0.0:9000".parse().unwrap());
    f.host("base").unwrap();
    assert_eq!(f.config().server.network.host, "0.0.0.0");
    let text = fs::read_to_string(f.out(README)).unwrap();
    assert!(
        text.contains("Open UDP 9000 and 9001 and TCP 9000"),
        "{text}"
    );
    assert!(text.contains("--connect 127.0.0.1:9000"), "{text}");
}

/// A month whose rows name what it doesn't have is hosted and lists them; with the rows as they
/// were, one the change brought in refuses it, and the folder still hosts what it did.
#[test]
fn a_hosted_month_lists_what_it_lacks_and_refuses_what_a_change_adds_to_it() {
    let mut f = Fixture::new("names");
    let world = f.options.world.clone();
    let rows = |name: &str, wares: &[u32]| {
        let mut c = crate::world::content(&world, Some(FIRST), None, &[], None).unwrap();
        crate::world::tests::sells(&mut c, wares);
        let to = f.dir.0.join(name);
        rows_in(&to, &c);
        Some(to)
    };
    let (before, after) = (rows("before", &[4001]), rows("after", &[4002, 4001]));
    f.options.rows.clone_from(&before);
    f.host(FIRST).unwrap();
    let list = |f: &Fixture| {
        let month = &f.names(MONTHS)[0];
        fs::read_to_string(f.out(MONTHS).join(month).join(names::LIST)).unwrap()
    };
    assert!(list(&f).contains("class 4001 is in no weenie"));

    f.options.rows = after;
    f.options.unchanged.clone_from(&before);
    let held = f.names(MONTHS);
    let why = f.host(FIRST).unwrap_err();
    assert!(why.contains("4002") && !why.contains("4001"), "{why}");
    assert_eq!(f.names(MONTHS), held);
    f.options.rows = before;
    f.host(FIRST).unwrap();
}

/// The records the tests' world brings: a surface of one color, and the month's icon drawn anew.
const PLAIN_SURFACE: &str = "[[surface]]\nname = \"plain\"\ntype = 1\ncolor = 0xFF804020\n";
const NEW_ICON: &str = "[[render-surface]]\nreplace = 0x06000001\npicture = \"art/icon.png\"\n";
const OWN_SURFACE: u32 = 0x0800_22D3;
const OWN_LOCK: &str = "[surface]\n\"fixes:plain\" = 0x080022D3\n";

/// A picture of one pixel.
const PIXEL: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x38, 0xa1, 0xa0, 0x00,
    0x00, 0x02, 0xbc, 0x01, 0x09, 0x0d, 0xf5, 0x0e, 0xe5, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

impl Fixture {
    /// Has the pack `fixes` of the first month, or the same pack in the folder `at`, bring `rows`.
    fn brings(&self, at: Option<&Path>, rows: &str, lock: &str) {
        let world = self.dir.0.join("world");
        let (pack, lock_at) = match at {
            None => (
                world.join("patches").join(FIRST).join("packs/fixes"),
                world.join("world.lock"),
            ),
            Some(at) => (at.join(FIRST).join("fixes"), at.join("world.lock")),
        };
        for folder in ["records", "art"] {
            fs::create_dir_all(pack.join(folder)).unwrap();
        }
        fs::write(pack.join("records/looks.toml"), rows).unwrap();
        fs::write(pack.join("art/icon.png"), PIXEL).unwrap();
        fs::write(lock_at, lock).unwrap();
    }

    /// Has the month [`OTHER_PAIR`] be played on the last retail files, which hold `cells`.
    fn last_files(&self, cells: &[(u32, Vec<u8>)]) {
        let last = Catalogue::built_in();
        let last = &last.set(END_OF_RETAIL).unwrap().iterations;
        let (portal, cell) = (last.portal.unwrap(), last.cell.unwrap());
        let patch = self.dir.0.join("world/patches").join(OTHER_PAIR);
        let patch = patch.join("patch.toml");
        let text = fs::read_to_string(&patch).unwrap();
        let text = text
            .replace(
                "portal_iteration = 9",
                &format!("portal_iteration = {portal}"),
            )
            .replace("cell_iteration = 8", &format!("cell_iteration = {cell}"));
        fs::write(&patch, text).unwrap();
        let pair = self.dir.0.join("dats/last");
        let records = [(SETUP, b"plain".to_vec()), (ICON, b"plain".to_vec())];
        dat_of(&pair, "portal.dat", PORTAL_DATFILE, portal, &records);
        dat_of(&pair, "cell.dat", CELL_DATFILE, cell, cells);
    }

    /// What the folder serves for the portal record `id`, and the revision it is in.
    fn sent(&self, id: u32) -> Option<(Vec<u8>, u32)> {
        let base = DatFile::open(&self.dir.0.join("dats/pair/portal.dat")).unwrap();
        let overlay = OverlayDir::new(&self.out(&self.config().dat_overlay.path)).unwrap();
        let over = overlay
            .layer_over(ModernDat::Portal, &base, Some(&self.record().world_key))
            .unwrap()?;
        let entry = over.record(DataId(id))?;
        Some((over.read(DataId(id)).unwrap(), entry.iteration))
    }
}

#[test]
fn what_a_world_brings_is_served_in_its_month_and_the_later_ones() {
    let f = Fixture::new("own");
    f.brings(None, &format!("{PLAIN_SURFACE}{NEW_ICON}"), OWN_LOCK);
    f.host("base").unwrap();
    assert!(f.sent(OWN_SURFACE).is_none(), "the month before has none");
    f.played("");
    f.host(FIRST).unwrap();
    let (surface, _) = f.sent(OWN_SURFACE).expect("its own surface");
    let (icon, _) = f.sent(ICON).unwrap();
    assert_ne!(icon, b"winter", "the icon is the one it brings");
    // The month after is played on its base pair as it is.
    f.host(PLAIN).unwrap();
    assert_eq!(f.sent(OWN_SURFACE).unwrap().0, surface);
    assert_eq!(f.sent(ICON).unwrap().0, icon);
}

#[test]
fn a_month_played_on_its_pair_as_it_is_serves_what_the_world_brings_alone() {
    let f = Fixture::new("own-plain");
    f.brings(None, PLAIN_SURFACE, OWN_LOCK);
    f.host(PLAIN).unwrap();
    assert!(f.sent(OWN_SURFACE).is_some());
    assert!(f.sent(ICON).is_none(), "the pair's own needs no sending");
}

#[test]
fn a_changed_record_alone_is_sent_to_a_player_who_was_here() {
    let f = Fixture::new("own-changed");
    f.brings(None, &format!("{PLAIN_SURFACE}{NEW_ICON}"), OWN_LOCK);
    f.host(FIRST).unwrap();
    f.played("");
    let (was, first) = f.sent(OWN_SURFACE).unwrap();
    let icon = f.sent(ICON);
    // Another record under the number of one that is gone is sent as a changed one is.
    let other = PLAIN_SURFACE.replace("plain", "other").replace("80", "20");
    let lock = OWN_LOCK.replace("plain", "other");
    f.brings(None, &format!("{other}{NEW_ICON}"), &lock);
    f.host(FIRST).unwrap();
    let (now, second) = f.sent(OWN_SURFACE).unwrap();
    assert_ne!(was, now);
    assert!(second > first);
    assert_eq!(f.sent(ICON), icon, "the icon is as it was");
    // One that is taken out is gone, and a changed one of the game's is the game's again.
    f.brings(None, "", OWN_LOCK);
    f.host(FIRST).unwrap();
    assert!(f.sent(OWN_SURFACE).is_none());
    assert_eq!(f.sent(ICON).unwrap().0, b"winter");
}

/// The retail client has the last month's files: over those it is sent what a world brings, which it
/// writes into its own.
#[test]
fn the_retail_client_is_sent_a_world_s_artwork_over_the_last_files_alone() {
    let mut f = Fixture::new("own-retail");
    f.last_files(&[(ROOM, b"plain".to_vec())]);
    let sent = |f: &Fixture| f.config().ddd.enable_dat_patching;
    let readme = |f: &Fixture| fs::read_to_string(f.out(README)).unwrap();

    f.host(OTHER_PAIR).unwrap();
    assert!(!sent(&f), "that client has all of it");
    f.brings(None, PLAIN_SURFACE, OWN_LOCK);
    f.host(OTHER_PAIR).unwrap();
    assert!(sent(&f));
    let command = "acclient.exe -rodat off -h 127.0.0.1 -p ";
    assert!(readme(&f).contains(command), "{}", readme(&f));

    f.options.out = f.dir.0.join("hosted-first");
    f.host(FIRST).unwrap();
    assert!(!f.config().dat_overlay.path.is_empty() && !sent(&f));
    assert!(!readme(&f).contains("acclient"), "{}", readme(&f));
}

#[test]
fn artwork_that_is_not_saved_stands_in_place_of_the_pack_s_own() {
    let mut f = Fixture::new("own-unsaved");
    f.brings(None, NEW_ICON, "");
    let world = f.options.world.clone();
    let c = crate::world::content(&world, Some(FIRST), None, &[], None).unwrap();
    let rows = f.dir.0.join("rows");
    rows_in(&rows, &c);
    f.options.rows = Some(rows);
    f.host(FIRST).unwrap();
    let icon = f.sent(ICON).unwrap().0;
    assert_ne!(icon, b"winter");

    let unsaved = f.dir.0.join("unsaved");
    f.brings(Some(&unsaved), PLAIN_SURFACE, OWN_LOCK);
    f.options.artwork = Some(unsaved.clone());
    f.host(FIRST).unwrap();
    assert!(f.sent(OWN_SURFACE).is_some());
    assert_eq!(
        f.sent(ICON).unwrap().0,
        b"winter",
        "the pack has it no more"
    );
    let saved = fs::read(f.dir.0.join("world/world.lock")).unwrap();
    assert!(saved.is_empty(), "nothing is written in the world's folder");

    // The same again keeps its files, and another color doesn't.
    let mark = f.out(&f.config().dat_overlay.path).join("mark");
    fs::write(&mark, "").unwrap();
    let marked = |f: &Fixture| f.out(&f.config().dat_overlay.path).join("mark").exists();
    f.host(FIRST).unwrap();
    assert!(marked(&f));
    f.brings(Some(&unsaved), &PLAIN_SURFACE.replace("80", "20"), OWN_LOCK);
    f.host(FIRST).unwrap();
    assert!(!marked(&f));
}

#[test]
fn a_saved_file_that_does_not_read_is_no_trouble_once_an_unsaved_one_takes_its_place() {
    let mut f = Fixture::new("own-mended");
    let broken = "[[surface]\n";
    let unsaved = f.dir.0.join("unsaved");
    f.brings(None, broken, broken);
    f.brings(Some(&unsaved), PLAIN_SURFACE, OWN_LOCK);
    let world = f.options.world.clone();
    let said = |f: &Fixture| own::of(&f.options.world, f.options.artwork.as_deref()).err();
    let of = |f: &Fixture, what: &str| said(f).is_some_and(|e| e.contains(what));
    assert!(of(&f, "looks.toml"), "{:?}", said(&f));
    f.options.artwork = Some(unsaved.clone());
    assert_eq!(said(&f), None);
    assert!(own::of(&world, Some(&unsaved)).unwrap().last().is_some());

    // What nothing takes the place of still counts: the lockfile, another pack, and what is unsaved.
    fs::remove_file(unsaved.join("world.lock")).unwrap();
    assert!(of(&f, "world.lock"), "{:?}", said(&f));
    fs::write(unsaved.join("world.lock"), OWN_LOCK).unwrap();
    fs::rename(unsaved.join(FIRST).join("fixes"), unsaved.join("aside")).unwrap();
    fs::create_dir_all(unsaved.join(FIRST).join("other/records")).unwrap();
    assert!(of(&f, "looks.toml"), "{:?}", said(&f));
    fs::remove_dir_all(unsaved.join("aside")).unwrap();
    f.brings(None, PLAIN_SURFACE, OWN_LOCK);
    f.brings(Some(&unsaved), broken, OWN_LOCK);
    assert!(said(&f).is_some_and(|e| e.contains("unsaved") && e.contains("looks.toml")));
}

#[test]
fn what_can_not_be_made_is_refused_with_its_name_and_the_folder_is_left_as_it_was() {
    let f = Fixture::new("own-refused");
    f.brings(None, PLAIN_SURFACE, OWN_LOCK);
    f.host(FIRST).unwrap();
    f.played("");
    let before = (f.names(MONTHS), fs::read(f.out(CONFIG)).unwrap());
    let missing = "[[surface]]\nreplace = 0x08000812\ntype = 1\ncolor = 0xFF804020\n";
    for (rows, why) in [
        (PLAIN_SURFACE.replace("plain", "red"), "fixes:red has no id"),
        (missing.to_owned(), "0x08000812 is not in the files"),
    ] {
        f.brings(None, &rows, OWN_LOCK);
        let said = f.host(FIRST).unwrap_err();
        assert!(said.contains(why), "{said}");
        assert!(said.contains("looks.toml"), "{said}");
        let after = (f.names(MONTHS), fs::read(f.out(CONFIG)).unwrap());
        assert_eq!(before, after);
    }
}

#[test]
fn a_world_s_check_looks_among_what_it_brings_and_says_what_has_no_id() {
    let f = Fixture::new("own-check");
    let world = &f.options.world;
    let picture = "[[render-surface]]\nname = \"icon\"\npicture = \"art/icon.png\"\n";
    let rows = f.dir.0.join("world/patches").join(FIRST);
    fs::write(
        rows.join("packs/fixes/rows.toml"),
        "[[weenie]]\nclass = 10\ndid = { Icon = 0x06007600 }\n",
    )
    .unwrap();
    let errors = |captures: bool| {
        let dats = if captures { &f.places.dats[..] } else { &[] };
        let captures = captures.then(|| f.places.captures[0].as_path());
        let checks = crate::world::open_with(world, None, dats, captures).unwrap();
        checks.check()[1].errors()
    };
    assert_eq!(errors(true).len(), 1, "no file has that icon");
    f.brings(
        None,
        picture,
        "[render-surface]\n\"fixes:icon\" = 0x06007600\n",
    );
    assert_eq!(errors(true), Vec::<String>::new());
    f.brings(None, picture, "");
    for files in [true, false] {
        let said = errors(files);
        assert!(
            said.iter().any(|e| e.contains("fixes:icon has no id")),
            "{said:?}"
        );
    }
}

/// Which number a room gets depends on how many the landblock has already.
#[test]
fn numbering_a_room_needs_the_data_files() {
    let f = Fixture::new("own-rooms");
    let own = f.dir.0.join("own");
    let other = f.dir.0.join("world/world.toml");
    let text = fs::read_to_string(&other).unwrap();
    fs::write(&other, format!("key = \"other\"\n{text}")).unwrap();
    begun(&own, "../world/world.toml");
    let edits = own.join("patches/2000-01-mine/packs/fixes/edits/landblocks");
    fs::create_dir_all(&edits).unwrap();
    let room = "[[cell]]\nname = \"nook\"\nenvironment = 0x0D000001\nsurfaces = []\nat = [1.0, 1.0, 1.0]\nportals = []\n";
    fs::write(edits.join("0101.toml"), room).unwrap();
    let args = [
        "--world".to_owned(),
        own.join("world.toml").display().to_string(),
    ];
    let number = || crate::world::own::run_number(&args).map(|_| own.join("world.lock").exists());
    let said = number().unwrap_err();
    assert!(said.contains("needs the data files (--dats"), "{said}");
    let lock = "[cell]\n\"fixes:nook@0101\" = 0x01010100\n";
    fs::write(own.join("world.lock"), lock).unwrap();
    assert_eq!(number(), Ok(true), "it has one");
    assert_eq!(fs::read_to_string(own.join("world.lock")).unwrap(), lock);
}

#[test]
fn numbering_a_world_gives_ids_to_what_has_none_and_keeps_the_rest() {
    let f = Fixture::new("own-number");
    let world = f.options.world.to_str().unwrap().to_owned();
    let number = || {
        let args = ["--world".to_owned(), world.clone()];
        crate::world::own::run_number(&args).unwrap();
        fs::read_to_string(f.dir.0.join("world/world.lock")).unwrap()
    };
    let red = PLAIN_SURFACE.replace("plain", "red");
    f.brings(None, &format!("{PLAIN_SURFACE}{red}"), OWN_LOCK);
    let lock = number();
    assert!(lock.contains("\"fixes:plain\" = 0x080022D3"), "{lock}");
    assert!(lock.contains("\"fixes:red\" = 0x080022D4"), "{lock}");
    assert_eq!(number(), lock);
    f.host(FIRST).unwrap();
    assert!(f.sent(OWN_SURFACE + 1).is_some());
}

#[test]
fn a_world_s_folder_is_all_that_somebody_else_needs_to_host_it_with_its_artwork() {
    let mut f = Fixture::new("own-published");
    let (_, gray) = lends(&f);
    let other = f.dir.0.join("world/world.toml");
    let text = fs::read_to_string(&other).unwrap();
    fs::write(&other, format!("key = \"other\"\n{text}")).unwrap();
    let author = f.dir.0.join("author/my-realm");
    begun(&author, "../../world/world.toml");
    let pack = author.join("patches/2000-01-mine/packs/fixes");
    for folder in ["records", "art"] {
        fs::create_dir_all(pack.join(folder)).unwrap();
    }
    let rows = format!("{PLAIN_SURFACE}{NEW_ICON}{LENT}");
    fs::write(pack.join("records/looks.toml"), rows).unwrap();
    fs::write(pack.join("art/icon.png"), PIXEL).unwrap();
    fs::write(author.join("world.lock"), OWN_LOCK).unwrap();
    f.options.world = author.join("world.toml");
    let text = |p: &Path| p.to_str().unwrap().to_owned();
    let args = [
        "--world".to_owned(),
        text(&f.options.world),
        "--dats".to_owned(),
        text(&f.places.dats[0]),
        "--captures".to_owned(),
        text(&f.places.captures[0]),
    ];
    crate::world::own::run_number(&args).unwrap();
    let lock = fs::read_to_string(author.join("world.lock")).unwrap();
    let id = lock.split("\"fixes:gray\" = 0x").nth(1).unwrap();
    let borrowed = u32::from_str_radix(&id[..8], 16).unwrap();
    let all = [OWN_SURFACE, ICON, borrowed];
    f.host("2000-01").unwrap();
    let was = all.map(|id| f.sent(id).unwrap().0);
    assert_eq!(was[2][4..], gray[4..]);

    // It goes to another computer, where the world it starts from is somewhere else.
    let theirs = f.dir.0.join("theirs/a/b/my-realm");
    copy_all(&author, &theirs);
    fs::remove_dir_all(&author).unwrap();
    f.options.world = theirs.join("world.toml");
    f.options.out = f.dir.0.join("hosted-there");
    let holds = |file: &Path| fs::read(file).unwrap().windows(12).any(|w| w == &gray[4..]);
    assert!(holds(
        &f.dir.0.join("captures/portal-1999-10-09/portal.dat")
    ));
    assert!(
        !files_in(&theirs).iter().any(|f| holds(f)),
        "a borrowed look stays a row"
    );
    let why = f.host("2000-01").unwrap_err();
    assert!(why.contains("this world starts from other"), "{why}");
    // As one is made: where the other world is isn't in it, but kept on each computer.
    let text = fs::read_to_string(&f.options.world).unwrap();
    let text = text.replace("world = \"../../world/world.toml\"\n", "");
    fs::write(&f.options.world, text).unwrap();
    let origins = Origins::stand_in(f.dir.0.join("user/origins.toml"));
    let why = f.host("2000-01").unwrap_err();
    assert!(why.contains("nothing says where that is"), "{why}");
    origins
        .keep(&f.options.world, "own", "other", &other)
        .unwrap();
    f.host("2000-01").unwrap();
    assert_eq!(all.map(|id| f.sent(id).unwrap().0), was);
}

/// A landblock of level ground, as the cell file holds it.
fn level(landblock: u32) -> Vec<u8> {
    let mut b = [landblock | 0xFFFF, 0].map(u32::to_le_bytes).concat();
    b.resize(8 + 81 * 2, 0);
    b.resize(b.len() + 81, 7);
    b.push(0);
    b
}

/// The land a world changes is in its folder as what it changes, never as the game's own land, and
/// is made anew of the files of whoever hosts it: over the last files, for the retail client too.
#[test]
fn a_world_s_folder_is_all_that_somebody_else_needs_to_host_it_with_its_land() {
    const HILL: u32 = 0xA9B4_FFFF;
    const FAR: u32 = 0xA9C0_FFFF;
    let mut f = Fixture::new("land-given");
    f.last_files(&[(HILL, level(HILL)), (FAR, level(FAR))]);
    let other = f.dir.0.join("world/world.toml");
    let text = fs::read_to_string(&other).unwrap();
    fs::write(&other, format!("key = \"other\"\n{text}")).unwrap();
    let author = f.dir.0.join("author/my-realm");
    begun_at(&author, "../../world/world.toml", OTHER_PAIR, "2000-03");
    let edits = author.join("patches/2000-03-mine/packs/fixes/edits/landblocks");
    fs::create_dir_all(&edits).unwrap();
    let hill = "[[vertex]]\nat = [3, 4]\nheight = 90\n";
    fs::write(edits.join("A9B4.toml"), hill).unwrap();
    f.options.world = author.join("world.toml");
    let served = |f: &Fixture, id: u32| {
        let base = DatFile::open(&f.dir.0.join("dats/last/cell.dat")).unwrap();
        let overlay = OverlayDir::new(&f.out(&f.config().dat_overlay.path)).unwrap();
        let key = f.record().world_key;
        let over = overlay.layer_over(ModernDat::Cell, &base, Some(&key));
        over.unwrap().unwrap().read(DataId(id)).ok()
    };
    f.host("2000-03-mine").unwrap();
    let mut raised = level(HILL);
    raised[8 + 81 * 2 + 3 * 9 + 4] = 90;
    assert_eq!(served(&f, HILL), Some(raised.clone()));
    assert_eq!(served(&f, FAR), None, "the land it leaves alone");
    assert!(f.config().ddd.enable_dat_patching, "the retail client's");

    let theirs = f.dir.0.join("theirs/a/b/my-realm");
    copy_all(&author, &theirs);
    fs::remove_dir_all(&author).unwrap();
    let holds = |file: &Path| fs::read(file).unwrap().windows(30).any(|w| w == [7; 30]);
    assert!(holds(&f.dir.0.join("dats/last/cell.dat")));
    assert!(!files_in(&theirs).iter().any(|f| holds(f)));
    f.options.world = theirs.join("world.toml");
    f.options.out = f.dir.0.join("hosted-there");
    let text = fs::read_to_string(&f.options.world).unwrap();
    let text = text.replace("../../world/world.toml", "../../../../world/world.toml");
    fs::write(&f.options.world, text).unwrap();
    f.host("2000-03-mine").unwrap();
    assert_eq!(served(&f, HILL), Some(raised));
}

/// Every file in the folder `dir`, and in those in it.
fn files_in(dir: &Path) -> Vec<PathBuf> {
    let all = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    all.flat_map(|p| match p.is_dir() {
        true => files_in(&p),
        false => vec![p],
    })
    .collect()
}

/// Copies every file of the folder `from` into the new folder `to`.
fn copy_all(from: &Path, to: &Path) {
    for file in files_in(from) {
        let into = to.join(file.strip_prefix(from).unwrap());
        fs::create_dir_all(into.parent().unwrap()).unwrap();
        fs::copy(file, into).unwrap();
    }
}

#[test]
fn a_release_that_would_lose_what_the_world_brings_is_refused() {
    let f = Fixture::new("own-release");
    f.brings(None, PLAIN_SURFACE, OWN_LOCK);
    let out = f.dir.0.join("released");
    let args = ["--world", "", "--version", "v0.1.0", "--out", ""].map(str::to_owned);
    let mut args = args.to_vec();
    args[1] = f.options.world.to_str().unwrap().to_owned();
    args[5] = out.to_str().unwrap().to_owned();
    let said = crate::world::release::run(&args).unwrap_err();
    assert!(
        said.contains("textures, models, looks or land of its own"),
        "{said}"
    );
    assert!(said.contains("publish the world's folder"), "{said}");
    assert!(!out.exists());
}

/// A palette that only the month before the first one has, borrowed from it.
const LENT: &str = "[[borrowed]]\nname = \"gray\"\nfrom = \"base\"\nrecords = [0x04000010]\n";

/// Puts that month's capture on this computer: where it is, and the palette.
fn lends(f: &Fixture) -> (PathBuf, Vec<u8>) {
    const GRAY: u32 = 0x0400_0010;
    let gray: Vec<u8> = [GRAY, 2, 0xFF80_8080, 0xFF40_4040]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let lender = f.dir.0.join("captures/portal-1999-10-09");
    let records = [(SETUP, b"plain".to_vec()), (GRAY, gray.clone())];
    dat_of(&lender, "portal.dat", PORTAL_DATFILE, 3, &records);
    (lender, gray)
}

#[test]
fn what_a_world_borrows_is_looked_up_once_and_read_from_those_files_after() {
    let f = Fixture::new("own-borrows");
    let (lender, gray) = lends(&f);
    f.brings(None, LENT, "");
    let said = f.host(FIRST).unwrap_err();
    assert!(said.contains("world.lock doesn't say"), "{said}");

    let number = |with_files: bool| {
        let text = |p: &Path| p.to_str().unwrap().to_owned();
        let mut args = vec!["--world".to_owned(), text(&f.options.world)];
        if with_files {
            args.extend(["--dats".to_owned(), text(&f.places.dats[0])]);
            args.extend(["--captures".to_owned(), text(&f.places.captures[0])]);
        }
        let done = crate::world::own::run_number(&args);
        done.map(|_| fs::read_to_string(f.dir.0.join("world/world.lock")).unwrap())
    };
    let said = number(false).unwrap_err();
    assert!(said.contains("--captures"), "{said}");
    let lock = number(true).unwrap();
    assert!(lock.contains("[borrowed.\"fixes:gray\"]"), "{lock}");
    assert!(lock.contains("capture = \"portal-1999-10-09\""), "{lock}");
    // It is looked up once: numbering again needs no files.
    assert_eq!(number(false).unwrap(), lock);

    f.host(FIRST).unwrap();
    let id = lock.split("\"fixes:gray\" = 0x").nth(1).unwrap();
    let id = u32::from_str_radix(&id[..8], 16).unwrap();
    let (sent, _) = f.sent(id).expect("the palette it borrows");
    assert_eq!(sent[4..], gray[4..]);

    // The month has no capture of its own by that name: it is needed for this alone.
    f.played("");
    fs::remove_dir_all(&lender).unwrap();
    let said = f.host(FIRST).unwrap_err();
    assert!(
        said.contains("portal-1999-10-09 is not on this computer"),
        "{said}"
    );
}

#[test]
fn what_is_borrowed_and_not_saved_yet_is_hosted_from_the_lockfile_beside_it() {
    let mut f = Fixture::new("own-borrows-unsaved");
    let (lender, gray) = lends(&f);
    // The lockfile it has once it is numbered.
    f.brings(None, LENT, "");
    let text = |p: &Path| p.to_str().unwrap().to_owned();
    let args = [
        "--world".to_owned(),
        text(&f.options.world),
        "--dats".to_owned(),
        text(&f.places.dats[0]),
        "--captures".to_owned(),
        text(&f.places.captures[0]),
    ];
    crate::world::own::run_number(&args).unwrap();
    let saved = f.dir.0.join("world/world.lock");
    let lock = fs::read_to_string(&saved).unwrap();
    // The saved world knows nothing of it.
    f.brings(None, "", "");
    let unsaved = f.dir.0.join("unsaved");
    f.brings(Some(&unsaved), LENT, &lock);
    f.options.artwork = Some(unsaved.clone());
    f.host(FIRST).unwrap();
    let id = lock.split("\"fixes:gray\" = 0x").nth(1).unwrap();
    let id = u32::from_str_radix(&id[..8], 16).unwrap();
    let (sent, _) = f.sent(id).expect("the palette it borrows");
    assert_eq!(sent[4..], gray[4..]);
    assert!(fs::read(&saved).unwrap().is_empty());

    // One that nobody looked up is refused, and so is one whose files are gone.
    f.brings(Some(&unsaved), LENT, "");
    let said = f.host(FIRST).unwrap_err();
    assert!(said.contains("world.lock doesn't say"), "{said}");
    f.brings(Some(&unsaved), LENT, &lock);
    fs::remove_dir_all(&lender).unwrap();
    f.played("");
    let said = f.host(FIRST).unwrap_err();
    assert!(said.contains("portal-1999-10-09"), "{said}");
}

#[test]
fn a_month_that_isn_t_there_is_no_place_to_borrow_from() {
    let f = Fixture::new("own-borrows-nowhere");
    let row = "[[borrowed]]\nname = \"gray\"\nfrom = \"2010-06-shifting-gears\"\nrecords = [0x04000010]\n";
    f.brings(None, row, "");
    let text = |p: &Path| p.to_str().unwrap().to_owned();
    let args = [
        "--world".to_owned(),
        text(&f.options.world),
        "--dats".to_owned(),
        text(&f.places.dats[0]),
    ];
    let said = crate::world::own::run_number(&args).unwrap_err();
    assert!(
        said.contains("looks.toml:1") && said.contains("no month 2010-06-shifting-gears"),
        "{said}"
    );
}

/// A picture of one white pixel.
const WHITE: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f,
    0x00, 0x05, 0xfe, 0x02, 0xfe, 0x0d, 0xef, 0x46, 0xb8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

/// A model of one triangle that has a picture.
const SUIT: &str = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
    "nodes":[{"name":"suit","mesh":0}],
    "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":0}]}],
    "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],
    "textures":[{"source":0}],"images":[{"uri":"icon.png"}],
    "buffers":[{"uri":"suit.bin","byteLength":60}],
    "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36},
        {"buffer":0,"byteOffset":36,"byteLength":24}],
    "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
        "min":[0,0,0],"max":[1,1,0]},
        {"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}]}"#;

/// The ids of a color scheme's table, its palette and set, and the palette characters are drawn
/// with.
const DYES: u32 = 0x1000_0020;
const RED: u32 = 0x0400_0101;
const RED_SET: u32 = 0x0F00_0101;
const SKIN: u32 = 0x0400_007E;

/// The month's records with a table whose dye, 4, colors entries 320 to 511 of a palette, in the
/// layout of `era`.
fn with_dyes(era: EraId) -> Vec<(u32, Vec<u8>)> {
    use dereth_assets::motion::{PaletteEffect, PaletteRange, PaletteTemplate};
    use dereth_assets::{ClothingTable, Palette, PaletteSet};
    let colors = if era == EraId::Eor { 2048 } else { 256 };
    let palette = |id: u32, color: u32| {
        let colors_argb = vec![color; colors];
        let id = DataId(id);
        (id.raw(), Palette { id, colors_argb }.encode())
    };
    let set = PaletteSet {
        id: DataId(RED_SET),
        palette_ids: vec![DataId(RED)],
    };
    let red = PaletteTemplate {
        icon: DataId(0),
        subpalette_effects: vec![PaletteEffect {
            ranges: vec![PaletteRange {
                offset: 320,
                length: 192,
            }],
            palette_set: set.id,
        }],
    };
    let table = ClothingTable {
        id: DataId(DYES),
        clothing_base_buckets: 8,
        clothing_bases: BTreeMap::new(),
        palette_template_buckets: 32,
        palette_templates: BTreeMap::from([(4, red)]),
    };
    vec![
        (SETUP, b"plain".to_vec()),
        (ICON, b"plain".to_vec()),
        palette(SKIN, 0xFF80_8080),
        palette(RED, 0xFFC0_0000),
        (RED_SET, set.encode()),
        (DYES, table.encode_for(era).unwrap()),
    ]
}

/// The first patch brings a model, the second the clothing that wears it: on that one's pair as it
/// is, in the files of both layouts.
#[test]
fn a_hosted_month_serves_what_dyes_color_as_its_clothing_needs_it() {
    use dereth_assets::material::{PFID_INDEX16, PFID_P8};
    use dereth_assets::{ClothingTable, Decode as _, RenderSurface};
    for era in [EraId::Infiltration, EraId::Eor] {
        let f = Fixture::new(&format!("own-dyes-{era:?}"));
        let pair = f.dir.0.join("dats/pair");
        let (portal, cell) = (with_dyes(era), [(ROOM, b"plain".to_vec())]);
        if era == EraId::Eor {
            dat_of(&pair, "portal.dat", PORTAL_DATFILE, 5, &portal);
        } else {
            let older = dereth_dat::testing::classic_container;
            fs::write(pair.join("portal.dat"), older(0x400, 5, &portal)).unwrap();
            fs::write(pair.join("cell.dat"), older(0x100, 4, &cell)).unwrap();
        }
        let model = "[[model]]\nname = \"suit\"\nfile = \"art/suit.gltf\"\ndye = \"art/dye.png\"\n\
                     collision = \"none\"\n";
        f.brings(None, model, "");
        let patches = f.dir.0.join("world/patches");
        let art = patches.join(FIRST).join("packs/fixes/art");
        let places = [
            0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0,
        ];
        let bin: Vec<u8> = places.iter().flat_map(|v| v.to_le_bytes()).collect();
        fs::write(art.join("suit.gltf"), SUIT).unwrap();
        fs::write(art.join("suit.bin"), bin).unwrap();
        fs::write(art.join("dye.png"), WHITE).unwrap();
        let wear = patches.join(PLAIN);
        let text = fs::read_to_string(wear.join("patch.toml")).unwrap();
        let text = text.replace("packs = []", "packs = [\"wear\"]");
        fs::write(wear.join("patch.toml"), text).unwrap();
        fs::create_dir_all(wear.join("packs/wear/records")).unwrap();
        fs::write(
            wear.join("packs/wear/pack.toml"),
            "name = \"wear\"\nversion = \"1\"\n",
        )
        .unwrap();
        fs::write(
            wear.join("packs/wear/records/wear.toml"),
            "[[clothing]]\nname = \"suit\"\ndyes_like = 0x10000020\n[[clothing.body]]\n\
             setup = 0x02000001\nparts = [{ part = 9, model = \"fixes:suit-part-0-lod-0\" }]\n",
        )
        .unwrap();
        let args = ["--world".to_owned(), f.options.world.display().to_string()];
        crate::world::own::run_number(&args).unwrap();
        f.host(PLAIN).unwrap();

        let lock = dereth_artwork::own::WorldLock::read(&f.dir.0.join("world/world.lock")).unwrap();
        let id = |kind, name: &str| lock.get(kind, name).unwrap();
        let own = id(Kind::Palette, "fixes:suit-material-0.own");
        let set = id(Kind::PaletteSet, "fixes:suit-material-0.own");
        assert!(f.sent(own).is_some() && f.sent(set).is_some());
        let (kind, format, each) = match era {
            EraId::Eor => (Kind::RenderSurface, PFID_INDEX16, 1),
            _ => (Kind::SurfaceTexture, PFID_P8, 8),
        };
        let picture = DataId(id(kind, "fixes:suit-material-0"));
        let (bytes, _) = f.sent(picture.raw()).unwrap();
        let p = match era {
            EraId::Eor => RenderSurface::decode_payload(picture, &bytes),
            _ => RenderSurface::from_classic_texture(picture, &bytes),
        };
        let p = p.unwrap();
        assert_eq!(
            (p.format, p.default_palette_id),
            (format, Some(DataId(own)))
        );
        let entry = match *p.payload(&bytes).unwrap() {
            [lo, hi] => u32::from(u16::from_le_bytes([lo, hi])),
            [e] => u32::from(e) * each,
            _ => panic!("one pixel"),
        };
        assert!(
            (320..512).contains(&entry),
            "{entry} is none the dye colors"
        );
        let table = DataId(id(Kind::Clothing, "wear:suit"));
        let (bytes, _) = f.sent(table.raw()).unwrap();
        let table = ClothingTable::decode_payload_for(era, table, &bytes).unwrap();
        let schemes: Vec<u32> = table.palette_templates.into_keys().collect();
        assert_eq!(schemes, [0, 4], "its own colors, and the dye's");
    }
}
