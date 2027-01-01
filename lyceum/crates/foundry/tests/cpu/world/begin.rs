//! Behaviour: none (tooling: a new world that begins at a month of another)
//! What is made for a world of one's own over a month of another one, and what isn't.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use lyceum_annals::repository::lineage;
use lyceum_foundry::begin::{begin_at, copy_sample, Origins};

/// A folder of a test's own, gone when the test is.
struct Scratch(PathBuf);

/// Where this program's tests keep what each world started from.
fn origins() -> Origins {
    let name = format!("lyceum-begin-origins-{}.toml", std::process::id());
    Origins::stand_in(std::env::temp_dir().join(name))
}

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
        begin_at(
            &self.0.join(folder),
            &from,
            month,
            "My Realm",
            &origins(),
            now,
        )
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
    assert_eq!(from["key"].as_str(), Some("other"));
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

/// Every file in the folder `dir` and in those in it.
fn files(dir: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    let of = |p: PathBuf| if p.is_dir() { files(&p) } else { vec![p] };
    all.flat_map(of).collect()
}

#[test]
fn its_folder_names_no_folder_of_this_computer_and_opens_wherever_it_is_moved() {
    let s = Scratch::new("given");
    let world = s.begin("realm-to-give", "2003-06").unwrap();
    let here = s.0.file_name().unwrap().to_str().unwrap();
    for file in files(&s.0.join("realm-to-give")) {
        let text = std::fs::read_to_string(&file).unwrap();
        let named = text.contains(here) || text.contains("other/") || text.contains("world =");
        assert!(!named, "{}: {text}", file.display());
    }
    let other = s.0.join("other/world.toml");
    let of = |world: &Path| lineage(world).unwrap().begun.unwrap().world;
    assert_eq!(of(&world), other);
    let moved = s.0.join("elsewhere");
    std::fs::rename(world.parent().unwrap(), &moved).unwrap();
    assert_eq!(of(&moved.join("world.toml")), other);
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
    let over = begin_at(&to, &from, "2004-01", "Over", &origins(), at).unwrap();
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

/// One that can't be made whole leaves nothing in the way of the next try.
#[test]
fn a_world_that_couldnt_be_written_leaves_its_folder_as_it_was() {
    let s = Scratch::new("halfway");
    // Terms that can't be read stop it in the middle; so does a disk that is full.
    std::fs::write(s.0.join("other/LICENSE"), [0xff, 0xfe]).unwrap();
    std::fs::create_dir(s.0.join("empty")).unwrap();
    for folder in ["realm", "empty"] {
        let why = s.begin(folder, "2003-06").unwrap_err();
        assert!(why.contains("LICENSE"), "{why}");
    }
    assert!(!s.0.join("realm").exists());
    assert_eq!(files(&s.0.join("empty")), Vec::<PathBuf>::new());
    s.put("other/LICENSE", "terms\n");
    for folder in ["realm", "empty"] {
        s.begin(folder, "2003-06").unwrap();
    }
}

/// Lyceum's sample world is copied whole under the name it is given, and is a world of one's own
/// then: the months of the world it begins in and its own, whose records all have their ids.
#[test]
fn the_sample_world_is_copied_under_a_name_of_ones_own_and_reads() {
    let s = Scratch::new("sample");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sample/old-yalaini-plate");
    let (may, dereth) = ("2014-05-may-patch", s.0.join("dereth/world.toml"));
    let copy = |folder: &str, from: &Path| {
        copy_sample(&sample, &s.0.join(folder), from, " My Armor ", &origins())
    };
    // It begins in Dereth, and at that month.
    let why = copy("mine", &s.0.join("other/world.toml")).unwrap_err();
    assert!(why.ends_with("isn't Dereth"), "{why}");
    s.put(
        "dereth/world.toml",
        "key = \"empyrean-world\"\npacks = [\"base\"]\n[base]\ndate = \"1999-11-02\"\n",
    );
    s.put("dereth/base/pack.toml", "name = \"base\"\n");
    let why = copy("mine", &dereth).unwrap_err();
    assert_eq!(why, format!("Dereth has no month {may}"));
    assert!(!s.0.join("mine").exists());

    s.put(
        "dereth/world.toml",
        &format!("key = \"empyrean-world\"\npacks = [\"base\"]\nlineage = [\"{may}\"]\n[base]\ndate = \"1999-11-02\"\n"),
    );
    s.put(
        &format!("dereth/patches/{may}/patch.toml"),
        &format!("id = \"{may}\"\ntitle = \"May\"\ndate = \"2014-05-19\"\nafter = \"\"\nstatus = \"written\"\npacks = []\n"),
    );
    // One that can't be finished leaves nothing in the way of the next try.
    let nowhere = Origins::at(dereth.join("kept.toml"));
    let mine = s.0.join("mine");
    copy_sample(&sample, &mine, &dereth, "Mine", &nowhere).unwrap_err();
    assert!(!mine.exists());
    let world = copy("mine", &dereth).unwrap();
    let (its, made) = (table(&world), table(&sample.join("world.toml")));
    assert_eq!(its["key"].as_str(), Some("mine"));
    assert_eq!(its["title"].as_str(), Some("My Armor"));
    for same in ["lineage", "ids", "from"] {
        assert_eq!(its[same], made[same], "{same}");
    }
    let within = |root: &Path| {
        let all = files(root)
            .into_iter()
            .filter(|f| !f.ends_with("world.toml"));
        let mut all: Vec<_> = all
            .map(|f| {
                (
                    f.strip_prefix(root).unwrap().to_owned(),
                    std::fs::read(&f).unwrap(),
                )
            })
            .collect();
        all.sort();
        all
    };
    assert!(
        within(&s.0.join("mine")) == within(&sample),
        "every other file is as it was"
    );
    assert!(copy("mine", &dereth).is_err(), "never into a folder in use");

    let lineage = lineage(&world).unwrap();
    let last = lineage.layers.last().unwrap().id.clone();
    assert_eq!(last, "2014-06-first-update");
    let (mut own, wrong) = dereth_artwork::own::Own::of_world(&lineage, &world);
    assert!(wrong.is_empty(), "{wrong:?}");
    own.check(&last).unwrap();
    let before = own.lock.render();
    own.number_plain().unwrap();
    assert_eq!(own.lock.render(), before, "its ids are all given");
    assert!(!own.needs_files(&last));
}
