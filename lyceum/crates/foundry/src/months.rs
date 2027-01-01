//! A world repository opened at all of its months at once ([`lyceum_annals`]): its rows in the
//! words of the server's import tool, the worlds on file that its checkpoints stand on, written
//! out by the same tool, and both kept, with the rows already read, in a folder of this
//! computer's, so that opening the world again takes a second.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use dereth_pack::store::DiskStore;
use dereth_pack::{begun, turns};
use lyceum_annals::{repository, Annals, Far, Lacks, Schema};
use serde::Deserialize;

use crate::export::Importer;

/// What a world is opened with.
#[derive(Clone, Copy)]
pub struct Ways<'a> {
    /// The server's import tool, `empyrean-import`.
    pub import: &'a (dyn Importer + Sync),
    /// Where what can be made again of the world is kept: [`folder`]'s, or any other of its own.
    pub kept: &'a Path,
    /// The folder of world databases, when it isn't the tool's own.
    pub databases: Option<&'a Path>,
}

impl std::fmt::Debug for Ways<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ways")
            .field("kept", &self.kept)
            .field("databases", &self.databases)
            .finish_non_exhaustive()
    }
}

/// The folder in the cache folder `cache` that is the world's whose file is `world`: named for
/// the folder the world is in and where that is, so two copies of one world each have their own.
#[must_use]
pub fn folder(cache: &Path, world: &Path) -> PathBuf {
    let whole = std::path::absolute(world).unwrap_or_else(|_| world.to_path_buf());
    let name = whole
        .parent()
        .and_then(Path::file_name)
        .map_or_else(|| "world".to_owned(), |n| n.to_string_lossy().into_owned());
    // FNV-1a of the path: the same folder for the same repository, run after run.
    let hash = whole
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    cache
        .join("lyceum-worlds")
        .join(format!("{name}-{:08x}", hash >> 32))
}

/// The folder of a person's changes to the world `world`, known as `key`, in the editor's settings
/// folder `settings`: named for the world's key, when that is one a folder can have, else for where
/// the world is.
#[must_use]
pub fn changes(settings: &Path, key: &str, world: &Path) -> PathBuf {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let all = settings.join("changes");
    if !key.is_empty() && key.len() <= 64 && key.chars().all(plain) {
        return all.join(key.to_ascii_lowercase());
    }
    let folder = folder(Path::new(""), world);
    all.join(folder.file_name().unwrap_or_default())
}

/// Every month of the world whose file is `world`; `far` tells how far it is meanwhile.
///
/// Where a world on file can't be made, its database not being on this computer or not to be read,
/// the months stop, and [`Annals::stopped`] says which it is and why. [`get`] gets what is missing.
///
/// # Errors
/// A world that doesn't read, a tool that doesn't run, and a folder that can't be written.
pub fn open(world: &Path, ways: &Ways<'_>, far: &Far) -> Result<Annals, String> {
    // So is the world it starts from, if it does.
    let text = std::fs::read_to_string(world).unwrap_or_default();
    let other = begun::start(&DiskStore, world, &text).and_then(|f| f.world);
    let folders = [Some(world), other.as_deref()];
    let mut folders = folders.into_iter().flatten().filter_map(Path::parent);
    if folders.any(turns::is_partly_updated) {
        // What is missing would read as if it had been taken out.
        return Err("an update of this world isn't finished. Open it from Dereth Network.".into());
    }
    let lineage = repository::lineage(world)?;
    std::fs::create_dir_all(ways.kept).map_err(|e| format!("{}: {e}", ways.kept.display()))?;
    let known = ways.kept.join("known");
    std::thread::scope(|s| {
        // The worlds on file are made while the months' own files are read.
        let files = lineage.layers.iter().filter(|l| l.is_checkpoint());
        let made: BTreeMap<&str, _> = files
            .map(|l| {
                let (id, known) = (l.id.as_str(), &known);
                (id, s.spawn(move || on_file(world, id, known, ways)))
            })
            .collect();
        let made = RefCell::new(made);
        let rows = ways.kept.join("rows");
        let file = |id: &str| {
            let made = made.borrow_mut().remove(id);
            let made = made.ok_or("it is no world on file")?.join();
            made.unwrap_or_else(|_| Err(Lacks::from("it stopped short")))
        };
        Annals::open_far(&lineage, schema(ways)?, Some(&rows), &|l| file(&l.id), far)
    })
}

/// How far the databases are that somebody waits for, who can stop it.
#[derive(Debug, Default)]
pub struct Getting {
    step: Mutex<Step>,
    stopped: AtomicBool,
}

/// What is done for whoever waits for a database.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    /// It is asked for.
    #[default]
    Asked,
    /// So many bytes of it are here, `of` all of them when it is known how many those are.
    Got { done: u64, of: Option<u64> },
    /// It is all here, and the world is read with it.
    Here,
}

impl Getting {
    /// How far it is.
    #[must_use]
    pub fn step(&self) -> Step {
        *self.step.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// It is so far now.
    pub fn tell(&self, step: Step) {
        *self.step.lock().unwrap_or_else(PoisonError::into_inner) = step;
    }

    /// Nobody waits for it any more.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// Whether nobody waits for it any more.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// Takes in a `line` of the tool's, which says how far a download is, or something else.
    fn hear(&self, line: &str) {
        #[derive(Deserialize)]
        struct Said {
            done: u64,
            total: Option<u64>,
        }
        if let Ok(Said { done, total: of }) = serde_json::from_str(line) {
            self.tell(Step::Got { done, of });
        }
    }
}

/// Gets the databases that the worlds on file of the world whose file is `world` are made from,
/// those that aren't on this computer: the tool downloads them, and checks that each is the one
/// the world means. One that is here and can't be read stays as it is, and the months stop there.
/// `getting` is told how far it is, and tells whether it is still wanted.
///
/// # Errors
/// A world that doesn't read, what keeps the tool from it: no connection, say; and when it was
/// stopped.
pub fn get(world: &Path, ways: &Ways<'_>, getting: &Getting) -> Result<(), String> {
    get_until(world, None, ways, getting)
}

/// [`get`], but only those that the months up to the one called `month` are made from.
///
/// # Errors
/// As [`get`].
pub fn get_until(
    world: &Path,
    month: Option<&str>,
    ways: &Ways<'_>,
    getting: &Getting,
) -> Result<(), String> {
    let lineage = repository::lineage(world)?;
    let known = ways.kept.join("known");
    let last = month.and_then(|m| lineage.layers.iter().rposition(|l| l.id.starts_with(m)));
    let layers = &lineage.layers[..last.map_or(lineage.layers.len(), |at| at + 1)];
    for l in layers.iter().filter(|l| l.is_checkpoint()) {
        match on_file(world, &l.id, &known, ways) {
            Ok(_) => continue,
            Err(lacks) if lacks.missing => {}
            Err(_) => return Ok(()),
        }
        let pin = l.checkpoint.as_ref();
        let which = pin.and_then(|p| Some((p.rest.get("world")?.as_str()?, &p.revision)));
        let (line, revision) =
            which.ok_or_else(|| format!("{} doesn't say which database it is made from", l.id))?;
        let fetch = ["fetch", "--world", line, "--version", revision];
        let mut args: Vec<OsString> = fetch.map(OsString::from).to_vec();
        args.push("--progress".into());
        if let Some(d) = ways.databases {
            args.extend(["--dir".into(), d.into()]);
        }
        if getting.is_stopped() {
            return Err("it was stopped".to_owned());
        }
        let mut hear = |line: &str| getting.hear(line);
        let got = ways
            .import
            .follow(&args, &mut hear, &|| getting.is_stopped());
        got.map_err(|why| not_got(&why))?;
        // It is here now, so what may still keep the month away is something else, which is told
        // when the world is opened.
        match on_file(world, &l.id, &known, ways) {
            Err(lacks) if lacks.missing => return Err(lacks.why),
            _ => {}
        }
    }
    Ok(())
}

/// What a person is told when a database couldn't be downloaded, of `why`, the tool's words for
/// whoever runs it by hand.
fn not_got(why: &str) -> String {
    if why.contains("could not reach") {
        "Could not reach GitHub. Check your internet connection and try again.".to_owned()
    } else if why.contains("(HTTP 403)") || why.contains("(HTTP 429)") {
        "GitHub is limiting requests from this network for now. Try again in an hour.".to_owned()
    } else {
        why.split("\n  By hand:").next().unwrap_or(why).to_owned()
    }
}

/// What rows there are, as the tool says it.
fn schema(ways: &Ways<'_>) -> Result<Schema, String> {
    Schema::of_text(&said(ways)?)
}

/// The names the tool has for what is in the rows: what files people share are read with
/// ([`crate::shared`]).
///
/// # Errors
/// The tool can't be run, or says something else.
pub fn names(ways: &Ways<'_>) -> Result<crate::content::Schema, String> {
    crate::content::Schema::read(&said(ways)?)
}

/// What the tool says of its rows.
fn said(ways: &Ways<'_>) -> Result<String, String> {
    // Two programs may ask at once: each reads what it asked for.
    let out = ways
        .kept
        .join(format!("schema-{}.json", std::process::id()));
    let said = ways
        .import
        .run(&["schema".into(), "--out".into(), out.clone().into()])
        .and_then(|_| std::fs::read_to_string(&out).map_err(|e| format!("{}: {e}", out.display())));
    let _ = std::fs::remove_file(&out);
    said
}

/// The folder of the rows of the world on file at checkpoint `id`, in `known`: written now, unless
/// it is there and still says what the checkpoint pins.
fn on_file(world: &Path, id: &str, known: &Path, ways: &Ways<'_>) -> Result<PathBuf, Lacks> {
    let mut args: Vec<OsString> = vec![
        "world".into(),
        "known".into(),
        "--world".into(),
        world.into(),
        "--out".into(),
        known.into(),
        "--layer".into(),
        id.into(),
    ];
    if let Some(d) = ways.databases {
        args.extend(["--dumps".into(), d.into()]);
    }
    ways.import.run(&args).map_err(|why| lacks(&why))?;
    Ok(known.join(id))
}

/// What keeps the rows of a world on file away, of `why`, the tool's words for it: its database isn't
/// where it is looked for; or it is there, and what is wrong with it is told.
fn lacks(why: &str) -> Lacks {
    let why = why.strip_prefix("empyrean-import world: ").unwrap_or(why);
    let missing = why.contains(".sql is not in ");
    // The names of the two are nothing to a person.
    let other = why.split_once(": its dataset id is ");
    let why = match other {
        Some((file, _)) => format!("{file} holds another version of it"),
        None => why.to_owned(),
    };
    Lacks { missing, why }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lyceum_annals::Stopped;
    use std::sync::Mutex;

    /// The tool as this test plays it: a schema of one kind, and one world on file of the two.
    struct Played {
        asked: Mutex<Vec<String>>,
        /// The databases that were got.
        got: Mutex<Vec<String>>,
        /// What is wrong with one that was got.
        broken: Option<&'static str>,
    }

    impl Importer for Played {
        fn run(&self, args: &[OsString]) -> Result<String, String> {
            let args: Vec<String> = args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            self.asked.lock().unwrap().push(args[..2].join(" "));
            let after = |name: &str| {
                let at = args.iter().position(|a| a == name).unwrap();
                args[at + 1].clone()
            };
            if args[0] == "schema" {
                std::fs::write(after("--out"), SCHEMA).unwrap();
                return Ok(String::new());
            }
            if args[0] == "fetch" {
                let got = format!("{} {}", after("--world"), after("--version"));
                self.got.lock().unwrap().push(got);
                assert!(args.iter().any(|a| a == "--progress"));
                return Ok(PROGRESS.to_owned());
            }
            let layer = after("--layer");
            if layer != "2005-02-first" {
                if self.got.lock().unwrap().is_empty() {
                    return Err(NOT_HERE.to_owned());
                }
                if let Some(why) = self.broken {
                    return Err(format!("empyrean-import world: {why}"));
                }
            }
            let dir = PathBuf::from(after("--out")).join(layer);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("weenie-000.toml"),
                "[[weenie]]\nclass = 1\nstring.Name = \"One\"\n",
            )
            .unwrap();
            Ok(String::new())
        }
    }

    const SCHEMA: &str = r#"{ "rows": { "weenie": { "item": "weenie {class}",
        "file": "weenie/{class:05}.toml", "key": ["class"], "fields": { "class": "int" },
        "maps": { "string": { "key": "text", "value": "text" } } } } }"#;

    /// What the tool says while it downloads one.
    const PROGRESS: &str = r#"{"step":"downloading","what":"the world","done":5,"total":null}
{"step":"downloading","what":"the world","done":12000000,"total":340000000}
{"step":"unpacking","what":"the world"}
C:\databases\known-v1.sql"#;

    /// What the tool says of a database that isn't there.
    const NOT_HERE: &str = "empyrean-import world: known-v1.sql is not in C:\\databases";

    #[test]
    fn a_database_that_cant_be_read_is_told_from_one_that_isnt_here() {
        let here = Lacks::missing("known-v1.sql is not in C:\\databases");
        assert_eq!(lacks(NOT_HERE), here);
        let cache = "known-v1.sql is not in the world-database cache: run `x`";
        assert!(lacks(cache).missing);
        for (why, said) in [
            ("C:/a/known-v1.sql: Access is denied.", None),
            (
                "C:/a/known-v1.sql: its dataset id is 12ab, and the pin names 34cd",
                Some("C:/a/known-v1.sql holds another version of it"),
            ),
        ] {
            let told = lacks(&format!("empyrean-import world: {why}"));
            assert_eq!(told, Lacks::from(said.unwrap_or(why)));
        }
    }

    #[test]
    fn a_database_that_wasnt_got_is_told_without_the_tools_own_instructions() {
        let by_hand = "\n  By hand: download the release's x.sql.zip and build with --sql <dump>";
        for (why, said) in [
            (
                "could not reach https://a.b: no route. Check the network",
                "Could not reach GitHub. Check your internet connection and try again.",
            ),
            (
                "GitHub refused https://a.b (HTTP 403), usually its hourly limit",
                "GitHub is limiting requests from this network for now. Try again in an hour.",
            ),
            ("the disk is full", "the disk is full"),
        ] {
            assert_eq!(not_got(&format!("{why}{by_hand}")), said);
        }
    }

    #[test]
    fn a_persons_changes_belong_to_the_world_wherever_its_folder_is() {
        let at = |key: &str, world: &str| {
            let folder = changes(Path::new("settings"), key, Path::new(world));
            assert_eq!(folder.parent(), Some(Path::new("settings/changes")));
            let name = folder.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        assert_eq!(at("empyrean-world", "a/world.toml"), "empyrean-world");
        assert_eq!(at("empyrean-world", "b/world.toml"), "empyrean-world");
        // One without a key is known by where it is.
        assert_ne!(at("", "a/w/world.toml"), at("", "b/w/world.toml"));
        // A key never leads out of the person's folder.
        let long = "k".repeat(65);
        for key in [
            "", "..", "../other", "a/b", "a\\b", "c:", "nul.", " ", "a b", ".", &long,
        ] {
            let name = at(key, "a/w/world.toml");
            assert!(name.starts_with("w-"), "{key:?} gives {name}");
        }
    }

    /// A world in the folder `name` of this test's own, two of whose months are worlds on file.
    fn toy(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lyceum-{name}-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let p = dir.join("world").join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write(
            "world.toml",
            "format_version = 2\nname = \"toy\"\nera = \"launch\"\npacks = [\"base\"]\nlineage = [\"2000-01-one\", \"2005-02-first\", \"2005-03-after\", \"2014-05-second\"]\n",
        );
        write("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
        let mut after = "";
        for (id, on_file) in [
            ("2000-01-one", false),
            ("2005-02-first", true),
            ("2005-03-after", false),
            ("2014-05-second", true),
        ] {
            let date = &id[..7];
            write(
                &format!("patches/{id}/patch.toml"),
                &format!(
                    "id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{date}-01\"\nafter = \"{after}\"\npacks = []\n"
                ),
            );
            if on_file {
                write(
                    &format!("patches/{id}/checkpoint.toml"),
                    "world = \"known\"\nsource = \"a known world\"\nrevision = \"v1\"\n",
                );
            }
            after = id;
        }
        dir
    }

    #[test]
    fn a_world_opens_at_its_months_up_to_the_first_world_on_file_that_cant_be_made() {
        let dir = toy("months");
        let kept = folder(&dir, &dir.join("world/world.toml"));
        let played = Played {
            asked: Mutex::default(),
            got: Mutex::default(),
            broken: None,
        };
        let ways = Ways {
            import: &played,
            kept: &kept,
            databases: None,
        };
        let world = dir.join("world/world.toml");
        let far = Far::default();
        let opened = open(&world, &ways, &far);
        let (getting, unwanted) = (Getting::default(), Getting::default());
        unwanted.stop();
        let not_got = get(&world, &ways, &unwanted);
        assert!(played.got.lock().unwrap().is_empty());
        let got = get(&world, &ways, &getting);
        let again = open(&world, &ways, &Far::default());
        let _ = std::fs::remove_dir_all(&dir);
        let a = opened.unwrap();
        let ids = |a: &Annals| a.layers.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
        assert_eq!(
            ids(&a),
            ["base", "2000-01-one", "2005-02-first", "2005-03-after"]
        );
        let stopped = Stopped {
            id: "2014-05-second".to_owned(),
            month: "May 2014".to_owned(),
            months: 1,
            own: 0,
            lacks: lacks(NOT_HERE),
        };
        assert_eq!(a.stopped, Some(stopped));
        assert!(a.item("weenie 1").is_some());
        // The one file of rows there is, that of the world on file, had to be read.
        assert_eq!(far.files(), (1, 1));
        assert!(not_got.is_err());
        got.unwrap();
        let all = Step::Got {
            done: 12_000_000,
            of: Some(340_000_000),
        };
        assert_eq!((getting.step(), unwanted.step()), (all, Step::Asked));
        let again = again.unwrap();
        assert_eq!((ids(&again).len(), again.stopped), (5, None));
        // Only the database that was missing was got.
        assert_eq!(*played.got.lock().unwrap(), ["known v1"]);
        let mut asked = played.asked.into_inner().unwrap();
        asked.sort();
        asked.dedup();
        assert_eq!(asked, ["fetch --world", "schema --out", "world known"]);
    }

    #[test]
    fn a_database_that_cant_be_read_is_told_and_not_got_again() {
        let dir = toy("unread");
        let played = Played {
            asked: Mutex::default(),
            got: Mutex::default(),
            broken: Some("known-v1.sql: Access is denied."),
        };
        let kept = dir.join("kept");
        let ways = Ways {
            import: &played,
            kept: &kept,
            databases: None,
        };
        let world = dir.join("world/world.toml");
        // It is got once, and then it is there.
        let got = [(); 2].map(|()| get(&world, &ways, &Getting::default()));
        let opened = open(&world, &ways, &Far::default());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got, [Ok(()), Ok(())]);
        assert_eq!(*played.got.lock().unwrap(), ["known v1"]);
        let stopped = opened.unwrap().stopped.expect("the last month isn't there");
        assert_eq!(stopped.id, "2014-05-second");
        assert_eq!(
            stopped.lacks,
            Lacks::from("known-v1.sql: Access is denied.")
        );
    }

    #[test]
    fn two_copies_of_one_world_are_kept_apart() {
        let cache = Path::new("cache");
        let one = folder(cache, Path::new("a/world/world.toml"));
        let other = folder(cache, Path::new("b/world/world.toml"));
        assert_ne!(one, other);
        assert_eq!(one, folder(cache, Path::new("a/world/world.toml")));
        let name = one.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("world-"), "{name}");
    }
}
