//! Behaviour: none (tooling: an update added at the end of a world)
//! What is written for a new update of a world, and what isn't when it can't be.

use std::path::{Path, PathBuf};

use lyceum_annals::repository::lineage;
use lyceum_foundry::update::{add, month_after, plain};

/// A folder of a test's own, gone when the test is.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("lyceum-update-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn put(&self, within: &str, text: &str) {
        let path = self.0.join(within);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, within: &str) -> String {
        std::fs::read_to_string(self.0.join(within)).unwrap()
    }

    /// A world whose packs are all its own, with an update late in January 2027.
    fn whole(&self) -> PathBuf {
        self.put(
            "world.toml",
            "# My world.\nkey = \"mine\"\npacks = [\"base\"]\n\n# Oldest first.\nlineage = [\n  \"2027-01-first\", # the start\n]\n\n[base]\ndate = \"2026-12-01\"\n",
        );
        self.put(
            "base/pack.toml",
            "name = \"base\"\ngame = \"ac1\"\nlicense = \"AGPL-3.0\"\n",
        );
        self.put(
            "patches/2027-01-first/patch.toml",
            "id = \"2027-01-first\"\ntitle = \"First\"\ndate = \"2027-01-20\"\nafter = \"\"\npacks = [\"main\"]\n",
        );
        self.put(
            "patches/2027-01-first/packs/main/pack.toml",
            "name = \"main\"\n",
        );
        self.0.join("world.toml")
    }

    /// One that starts from the January of that one, with a first update in February.
    fn begun(&self) -> PathBuf {
        let _ = self.whole();
        self.put(
            "mine/world.toml",
            "key = \"over\"\nlineage = [\"2027-02-first-update\"]\n[from]\nworld = \"../world.toml\"\nkey = \"mine\"\ntitle = \"Mine\"\nmonth = \"2027-01-first\"\n",
        );
        self.put(
            "mine/patches/2027-02-first-update/patch.toml",
            "id = \"2027-02-first-update\"\ntitle = \"First Update\"\ndate = \"2027-02-01\"\nafter = \"2027-01-first\"\nstatus = \"written\"\npacks = []\n",
        );
        self.0.join("mine/world.toml")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The ids of a world's layers.
fn ids(world: &Path) -> Vec<String> {
    let layers = lineage(world).unwrap().layers;
    layers.into_iter().map(|l| l.id).collect()
}

/// Every file and folder in `dir`.
fn all(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(all(&path));
        }
        out.push(path);
    }
    out.sort();
    out
}

#[test]
fn an_update_comes_after_the_last_and_the_world_file_keeps_what_it_says() {
    let s = Scratch::new("after");
    let world = s.whole();
    assert_eq!(
        add(&world, " Frozen Valley ", "2027-02").unwrap(),
        "2027-02-frozen-valley"
    );
    let made = lineage(&world).unwrap();
    let last = made.layers.last().unwrap();
    let patch = last.patch.as_ref().unwrap();
    assert_eq!(
        (&*last.id, &*patch.title, &*patch.date, &*patch.after),
        (
            "2027-02-frozen-valley",
            "Frozen Valley",
            "2027-02-01",
            "2027-01-first"
        )
    );
    assert!(patch.written);
    let text = s.read("world.toml");
    for said in [
        "# My world.",
        "# Oldest first.",
        "\"2027-01-first\", # the start\n  \"2027-02-frozen-valley\",\n]",
        "[base]",
    ] {
        assert!(text.contains(said), "{said}: {text}");
    }
}

#[test]
fn a_world_of_ones_own_packs_gets_one_to_write_in_under_its_bases_terms() {
    let s = Scratch::new("pack");
    let world = s.whole();
    // The pack of the first update is called so already.
    let id = add(&world, "Main", "2027-02").unwrap();
    let pack = s.read(&format!("patches/{id}/packs/main-2/pack.toml"));
    assert!(pack.contains("name = \"main-2\"") && pack.contains("license = \"AGPL-3.0\""));
    assert_eq!(s.read(&format!("patches/{id}/NOTES.md")), "# Main\n");
    assert_eq!(lineage(&world).unwrap().layers[2].packs.len(), 1);
}

#[test]
fn a_world_that_starts_from_a_month_gets_an_update_like_its_first() {
    let s = Scratch::new("begun");
    let world = s.begun();
    let first = s.read("mine/patches/2027-02-first-update/patch.toml");
    let id = add(&world, "Second Update", "2027-03").unwrap();
    let is = first
        .replace(
            "after = \"2027-01-first\"",
            "after = \"2027-02-first-update\"",
        )
        .replace(
            "2027-02-first-update\"\ntitle = \"First",
            "2027-03-second-update\"\ntitle = \"Second",
        )
        .replace("2027-02-01", "2027-03-01");
    assert_eq!(s.read(&format!("mine/patches/{id}/patch.toml")), is);
    let dir = world.with_file_name("patches").join(&id);
    assert_eq!(all(&dir), [dir.join("patch.toml")]);
    assert_eq!(
        ids(&world),
        [
            "base",
            "2027-01-first",
            "2027-02-first-update",
            "2027-03-second-update"
        ]
    );
}

#[test]
fn a_month_before_the_last_is_refused_and_one_in_the_same_comes_after_it() {
    let s = Scratch::new("early");
    let world = s.whole();
    let before = all(&s.0);
    let why = add(&world, "Early", "2026-12").unwrap_err();
    assert_eq!(
        why,
        "December 2026 is before the last update, in January 2027"
    );
    for title in ["", " "] {
        let why = add(&world, title, "2027-02").unwrap_err();
        assert_eq!(why, "an update needs a name");
    }
    for month in ["2027-13", "2027-2", "2027-02-01", ""] {
        let why = add(&world, "A", month).unwrap_err();
        assert!(why.contains("isn't a month"), "{month:?}: {why}");
    }
    assert_eq!(all(&s.0), before);
    let id = add(&world, "Same", "2027-01").unwrap();
    let text = s.read(&format!("patches/{id}/patch.toml"));
    assert!(text.contains("date = \"2027-01-20\""), "{text}");
}

#[test]
fn a_name_that_is_there_already_is_numbered_also_one_left_in_the_folder() {
    let s = Scratch::new("same");
    let world = s.whole();
    assert_eq!(add(&world, "First!", "2027-01").unwrap(), "2027-01-first-2");
    s.put("patches/2027-02-snow/left.txt", "mine");
    assert_eq!(add(&world, "Snow", "2027-02").unwrap(), "2027-02-snow-2");
    assert_eq!(s.read("patches/2027-02-snow/left.txt"), "mine");
}

#[test]
fn when_it_cant_be_written_nothing_of_it_is_there() {
    let s = Scratch::new("none");
    let world = s.begun();
    // Where the new text of the world file is first, a folder is in the way.
    s.put("mine/world.toml.part/in the way", "");
    let (before, was) = (all(&s.0), s.read("mine/world.toml"));
    assert!(add(&world, "Second", "2027-03").is_err());
    assert_eq!((all(&s.0), s.read("mine/world.toml")), (before, was));
}

#[test]
fn while_another_program_writes_in_the_world_it_waits_for_another_try() {
    let s = Scratch::new("busy");
    let world = s.whole();
    let held = dereth_pack::turns::hold(&s.0).unwrap();
    assert!(held.is_some() && add(&world, "Second", "2027-02").is_err());
    drop(held);
    assert!(add(&world, "Second", "2027-02").is_ok());
}

#[test]
fn an_updates_folder_is_called_as_it_is_in_small_letters_and_hyphens() {
    for (title, is) in [
        ("Frozen Valley", "frozen-valley"),
        ("  A Change of Heart!  ", "a-change-of-heart"),
        ("Patch #3: Fixes", "patch-3-fixes"),
        ("冬", "update"),
    ] {
        assert_eq!(plain(title), is);
    }
    assert!(plain(&"long ".repeat(40)).len() <= 40);
    assert_eq!(month_after("2003-12-31").as_deref(), Some("2004-01"));
}
