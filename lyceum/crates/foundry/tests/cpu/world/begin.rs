//! Behaviour: none (tooling: a new world that begins at a month of another)
//! What is made for a world of one's own over a month of another one, and what isn't.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use lyceum_annals::repository::lineage;
use lyceum_foundry::begin::begin_at;

/// A folder of a test's own, gone when the test is.
struct Scratch(PathBuf);

impl Scratch {
    /// A world of three months, the last of them unfinished, in `other`.
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("lyceum-begin-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Self(dir);
        s.put(
            "other/world.toml",
            "key = \"other\"\ntitle = \"The Other\"\npacks = [\"base\"]\nlineage = [\"2003-06-heart\", \"2003-12-snow\", \"2004-01-late\"]\n[ids]\nclasses = [1000000, 1999999]\n[base]\ndate = \"1999-11-02\"\n",
        );
        s.put("other/LICENSE", "terms\n");
        s.put("other/.dereth-fetched.json", "{ \"release\": \"v0.3.0\" }");
        s.put("other/base/pack.toml", "name = \"base\"\n");
        let mut after = "";
        for (id, status) in [
            ("2003-06-heart", "written"),
            ("2003-12-snow", "written"),
            ("2004-01-late", "unwritten"),
        ] {
            let text = format!(
                "id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-19\"\nafter = \"{after}\"\nstatus = \"{status}\"\npacks = []\n",
                &id[..7]
            );
            s.put(&format!("other/patches/{id}/patch.toml"), &text);
            after = id;
        }
        s
    }

    fn put(&self, within: &str, text: &str) {
        let path = self.0.join(within);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn begin(&self, folder: &str, month: &str) -> Result<PathBuf, String> {
        let from = self.0.join("other/world.toml");
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_761_600);
        begin_at(&self.0.join(folder), &from, month, "My Realm", now)
    }

    /// The first update of the world in `folder`: its date, and the layer it is over.
    fn first(&self, folder: &str, id: &str) -> (String, String) {
        let path = format!("{folder}/patches/{id}/patch.toml");
        let t = table(&self.0.join(path));
        let of = |k: &str| t[k].as_str().unwrap().to_owned();
        (of("date"), of("after"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn table(path: &Path) -> toml::Table {
    std::fs::read_to_string(path).unwrap().parse().unwrap()
}

#[test]
fn a_new_world_names_the_month_it_begins_at_and_has_an_update_of_its_own() {
    let s = Scratch::new("made");
    let world = s.begin("mine", "2003-06").unwrap();
    assert_eq!(world, s.0.join("mine/world.toml"));
    let t = table(&world);
    assert_eq!(t["key"].as_str(), Some("mine"));
    assert_eq!(t["title"].as_str(), Some("My Realm"));
    let from = &t["from"];
    let other = s.0.join("other/world.toml");
    assert_eq!(from["world"].as_str().map(Path::new), Some(&*other));
    assert_eq!(from["month"].as_str(), Some("2003-06-heart"));
    assert_eq!(from["release"].as_str(), Some("v0.3.0"));
    let day = ("2003-07-01".to_owned(), "2003-06-heart".to_owned());
    assert_eq!(s.first("mine", "2003-07-first-update"), day);
    // Its own classes are none of the other world's.
    assert_eq!(t["ids"]["classes"][0].as_integer(), Some(3_000_000));
    let terms = std::fs::read_to_string(s.0.join("mine/LICENSE")).unwrap();
    assert_eq!(terms, "terms\n");
    let read = lineage(&world).unwrap();
    let ids: Vec<&str> = read.layers.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["base", "2003-06-heart", "2003-07-first-update"]);
}

#[test]
fn it_begins_at_a_month_by_its_id_at_the_first_one_and_across_a_year() {
    let s = Scratch::new("months");
    s.begin("snow", "2003-12-snow").unwrap();
    let day = ("2004-01-01".to_owned(), "2003-12-snow".to_owned());
    assert_eq!(s.first("snow", "2004-01-first-update"), day);
    s.begin("start", "base").unwrap();
    let day = ("1999-12-01".to_owned(), String::new());
    assert_eq!(s.first("start", "1999-12-first-update"), day);
    // Over a world that begins at a month itself, its classes come after that one's.
    let from = s.0.join("snow/world.toml");
    let to = s.0.join("over");
    let at = SystemTime::UNIX_EPOCH;
    let over = begin_at(&to, &from, "2004-01", "Over", at).unwrap();
    let first = table(&over)["ids"]["classes"][0].as_integer();
    assert_eq!(first, Some(4_000_000));
}

#[test]
fn a_month_that_isnt_there_or_finished_and_a_folder_in_use_are_refused_and_nothing_is_made() {
    let s = Scratch::new("refused");
    let why = |folder: &str, month: &str| s.begin(folder, month).unwrap_err();
    assert_eq!(why("mine", "2003-07"), "The Other has no month 2003-07");
    let late = "The Other hasn't finished 2004-01-late";
    assert_eq!(why("mine", "2004-01"), late);
    assert!(why("My Realm", "2003-06").contains("lowercase letters"));
    assert!(!s.0.join("mine").exists());
    s.put("used/notes.txt", "mine\n");
    assert!(why("used", "2003-06").contains("already has files in it"));
    assert!(!s.0.join("used/world.toml").exists());
}
