//! A world repository opened at all of its months at once ([`lyceum_annals`]): its rows in the
//! words of the server's import tool, the worlds on file that its checkpoints stand on, written
//! out by the same tool, and both kept, with the rows already read, in a folder of this
//! computer's, so that opening the world again takes a second.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use lyceum_annals::{repository, Annals, Far, Schema};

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

/// Every month of the world whose file is `world`; `far` tells how far it is meanwhile.
///
/// Where a world on file can't be made, its database not being on this computer, the months stop,
/// and [`Annals::stopped`] says which it is and why. [`get`] gets what is missing.
///
/// # Errors
/// A world that doesn't read, a tool that doesn't run, and a folder that can't be written.
pub fn open(world: &Path, ways: &Ways<'_>, far: &Far) -> Result<Annals, String> {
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
            made.unwrap_or_else(|_| Err("it stopped short".into()))
        };
        Annals::open_far(&lineage, schema(ways)?, Some(&rows), &|l| file(&l.id), far)
    })
}

/// Gets the databases that the worlds on file of the world whose file is `world` are made from,
/// those that aren't on this computer: the tool downloads them, and checks that each is the one
/// the world means.
///
/// # Errors
/// A world that doesn't read, and what keeps the tool from it: no connection, say.
pub fn get(world: &Path, ways: &Ways<'_>) -> Result<(), String> {
    let lineage = repository::lineage(world)?;
    let known = ways.kept.join("known");
    for l in lineage.layers.iter().filter(|l| l.is_checkpoint()) {
        if on_file(world, &l.id, &known, ways).is_ok() {
            continue;
        }
        let pin = l.checkpoint.as_ref();
        let which = pin.and_then(|p| Some((p.rest.get("world")?.as_str()?, &p.revision)));
        let (line, revision) =
            which.ok_or_else(|| format!("{} doesn't say which database it is made from", l.id))?;
        let mut args: Vec<OsString> = ["fetch", "--world", line, "--version", revision]
            .map(OsString::from)
            .to_vec();
        if let Some(d) = ways.databases {
            args.extend(["--dir".into(), d.into()]);
        }
        ways.import.run(&args)?;
    }
    Ok(())
}

/// What rows there are, as the tool says it.
fn schema(ways: &Ways<'_>) -> Result<Schema, String> {
    // Two programs may ask at once: each reads what it asked for.
    let out = ways
        .kept
        .join(format!("schema-{}.json", std::process::id()));
    let said = ways
        .import
        .run(&["schema".into(), "--out".into(), out.clone().into()])
        .and_then(|_| std::fs::read_to_string(&out).map_err(|e| format!("{}: {e}", out.display())));
    let _ = std::fs::remove_file(&out);
    Schema::of_text(&said?)
}

/// The folder of the rows of the world on file at checkpoint `id`, in `known`: written now, unless
/// it is there and still says what the checkpoint pins.
fn on_file(world: &Path, id: &str, known: &Path, ways: &Ways<'_>) -> Result<PathBuf, String> {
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
    ways.import.run(&args)?;
    Ok(known.join(id))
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
                return Ok(String::new());
            }
            let layer = after("--layer");
            if layer != "2005-02-first" && self.got.lock().unwrap().is_empty() {
                return Err("its database isn't on this computer".to_owned());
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

    #[test]
    fn a_world_opens_at_its_months_up_to_the_first_world_on_file_that_cant_be_made() {
        let dir = std::env::temp_dir().join(format!("lyceum-months-{}", std::process::id()));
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
        let kept = folder(&dir, &dir.join("world/world.toml"));
        let played = Played {
            asked: Mutex::default(),
            got: Mutex::default(),
        };
        let ways = Ways {
            import: &played,
            kept: &kept,
            databases: None,
        };
        let world = dir.join("world/world.toml");
        let far = Far::default();
        let opened = open(&world, &ways, &far);
        let got = get(&world, &ways);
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
            why: "its database isn't on this computer".to_owned(),
        };
        assert_eq!(a.stopped, Some(stopped));
        assert!(a.item("weenie 1").is_some());
        // The one file of rows there is, that of the world on file, had to be read.
        assert_eq!(far.files(), (1, 1));
        got.unwrap();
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
