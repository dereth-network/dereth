//! Behaviour: none (tooling: the pack format's worlds that begin at a month of another)
//! A world that names another and one of its months in place of a base: whose each layer is, what it
//! has from the other, and what is said when the other isn't what it was.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_pack::begun::{from_of, plain, start};
use dereth_pack::lineage::Lineage;
use dereth_pack::origins::Origins;
use dereth_pack::store::{MemoryStore, SourceStore};
use dereth_pack::Error;

use super::Toy;

fn at(rel: &str) -> PathBuf {
    rel.split('/').collect()
}

fn put(s: &MemoryStore, rel: &str, text: &str) {
    let (path, temp) = (at(rel), at("temp"));
    s.replace(&path, &temp, text.as_bytes()).unwrap();
}

fn patch(s: &MemoryStore, world: &str, id: &str, after: &str, more: &str) {
    let text = format!(
        "id = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\npacks = [\"rows\"]\n{more}",
        &id[..7]
    );
    put(s, &format!("{world}/patches/{id}/patch.toml"), &text);
}

const FROM: &str = "[from]\nworld = \"../other/world.toml\"\nkey = \"other\"\ntitle = \"The Other\"\nrelease = \"v1.0.0\"\nmonth = \"2000-02-two\"\n";

/// `other` has three patches, and `own` one of its own over the second.
fn store() -> MemoryStore {
    let s = MemoryStore::default();
    put(
        &s,
        "other/world.toml",
        "key = \"other\"\ngame = \"toy\"\npacks = [\"seed\"]\nlineage = [\"2000-01-one\", \"2000-02-two\", \"2000-03-three\"]\n",
    );
    put(
        &s,
        "other/.dereth-fetched.json",
        "{ \"release\": \"v1.0.0\" }",
    );
    patch(&s, "other", "2000-01-one", "", "");
    let files = "portal_iteration = 112\ncell_iteration = 70\n";
    patch(&s, "other", "2000-02-two", "2000-01-one", files);
    patch(&s, "other", "2000-03-three", "2000-02-two", "");
    let own = format!("key = \"own\"\ngame = \"toy\"\nlineage = [\"2000-03-mine\"]\n{FROM}");
    put(&s, "own/world.toml", &own);
    patch(&s, "own", "2000-03-mine", "2000-02-two", "");
    s
}

fn read(s: &MemoryStore) -> Result<Lineage, Error> {
    Lineage::read_world_file::<Toy>(s, &at("own/world.toml"))
}

/// What reading `s` says is wrong.
fn wrong(s: &MemoryStore) -> String {
    read(s).unwrap_err().to_string()
}

#[test]
fn it_has_the_others_layers_up_to_the_month_then_its_own_each_known_by_its_world() {
    let l = read(&store()).unwrap();
    let ids: Vec<&str> = l.layers.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["base", "2000-01-one", "2000-02-two", "2000-03-mine"]);
    let tidy = |p: &Path| p.components().collect::<PathBuf>();
    let others: Vec<bool> = l.layers.iter().map(|l| l.world != at("own")).collect();
    assert_eq!(others, [true, true, true, false]);
    assert!(tidy(&l.base_file).ends_with(at("other/world.toml")));
    let begun = l.begun.unwrap();
    assert_eq!(
        (begun.at.clone(), begun.moved()),
        (at("own/world.toml"), None)
    );
}

#[test]
fn a_patch_of_its_own_that_names_no_data_files_has_those_of_the_layer_below() {
    let s = store();
    let files = |s: &MemoryStore| {
        let l = read(s).unwrap();
        l.layers[3].patch.as_ref().unwrap().iterations.clone()
    };
    let of = |portal, cell| BTreeMap::from([("cell".into(), cell), ("portal".into(), portal)]);
    assert_eq!(files(&s), of(112, 70));
    let below = at("other/patches/2000-02-two");
    assert_eq!(read(&s).unwrap().layers[3].files, below);
    let own = "portal_iteration = 200\ncell_iteration = 80\n";
    patch(&s, "own", "2000-03-mine", "2000-02-two", own);
    assert_eq!(files(&s), of(200, 80));
    let mine = at("own/patches/2000-03-mine");
    assert_eq!(read(&s).unwrap().layers[3].files, mine);
}

#[test]
fn what_is_wrong_with_the_other_world_is_said_in_a_line() {
    let s = store();
    let own = |text: &str| put(&s, "own/world.toml", text);
    let good = format!("key = \"own\"\ngame = \"toy\"\nlineage = [\"2000-03-mine\"]\n{FROM}");
    own(&good.replace("../other/", "../gone/"));
    let said = wrong(&s);
    let whole = "this world starts from The Other, 2000-02-two, which isn't in";
    assert!(said.contains(whole) && !said.contains('\n'), "{said}");
    own(&good.replace("key = \"other\"", "key = \"another\""));
    let said = wrong(&s);
    assert!(said.contains("but another world is in"), "{said}");
    own(&good.replace("2000-02-two", "2000-09-nine"));
    let said = wrong(&s);
    assert!(said.contains("2000-09-nine"), "{said}");
    // One that begins in itself is told, not read for ever.
    own(&good
        .replace("../other/", "../own/")
        .replace("key = \"other\"", "key = \"own\""));
    wrong(&s);
}

#[test]
fn it_opens_over_another_release_of_the_other_world_and_says_so() {
    let s = store();
    let moved = |s: &MemoryStore| read(s).unwrap().begun.unwrap().moved();
    put(
        &s,
        "other/.dereth-fetched.json",
        "{ \"release\": \"v1.1.0\" }",
    );
    let words = "This world was started from The Other v1.0.0, which is now v1.1.0.";
    assert_eq!(moved(&s).as_deref(), Some(words));
    // A folder that says no release isn't known to be another.
    put(&s, "other/.dereth-fetched.json", "{}");
    assert_eq!(moved(&s), None);
}

#[test]
fn where_it_begins_is_read_of_its_file_alone() {
    let from = from_of(&format!("key = \"own\"\n{FROM}")).unwrap();
    assert_eq!(
        (
            from.key.as_str(),
            from.month.as_str(),
            from.release.as_deref()
        ),
        ("other", "2000-02-two", Some("v1.0.0"))
    );
    assert_eq!(from_of("key = \"own\"\npacks = [\"base\"]\n"), None);
    assert_eq!(from_of("key = "), None);
}

/// A world from a stranger can't have this computer look at one that is theirs.
#[test]
fn a_world_on_another_computer_is_not_looked_at() {
    let s = store();
    let good = format!("key = \"own\"\ngame = \"toy\"\nlineage = [\"2000-03-mine\"]\n{FROM}");
    for there in [
        "//far/share/",
        "\\\\\\\\far\\\\share\\\\",
        "\\\\\\\\.\\\\pipe\\\\x/",
    ] {
        let text = good.replace("../other/", there);
        put(&s, "own/world.toml", &text);
        assert!(wrong(&s).contains("on another computer"), "{there}");
        assert_eq!(from_of(&text), None, "{there}");
        let packs = format!("key = \"own\"\ngame = \"toy\"\npacks = [\"{there}pack\"]\n");
        put(&s, "own/world.toml", &packs);
        assert!(wrong(&s).contains("on another computer"), "{there}");
    }
}

/// The files of [`store`], of a user who has their worlds' origins in a file.
struct Theirs(MemoryStore, Origins);

impl SourceStore for Theirs {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.0.read(path)
    }
    fn is_file(&self, path: &Path) -> bool {
        self.0.is_file(path)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.0.create_new(path, bytes)
    }
    fn replace(&self, path: &Path, temp: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.0.replace(path, temp, bytes)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.0.write(path, bytes)
    }
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        self.0.remove(path)
    }
    fn origin(&self, world: &Path, key: &str, of: &str) -> Option<PathBuf> {
        self.1.find(world, key, of)
    }
}

/// A file for a test's origins, gone when the test is.
struct File(PathBuf);

impl File {
    fn new(tag: &str) -> Self {
        let name = format!("dereth-origins-{tag}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
    fn origins(&self) -> Origins {
        Origins::at(self.0.join("not there yet/origins.toml"))
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_world_that_doesnt_say_where_the_other_is_finds_it_by_what_the_user_keeps() {
    let file = File::new("found");
    let (s, origins) = (Theirs(store(), file.origins()), file.origins());
    let read = || Lineage::read_world_file::<Toy>(&s, &at("own/world.toml"));
    let silent = FROM.replace("world = \"../other/world.toml\"\n", "");
    let good = format!("key = \"own\"\ngame = \"toy\"\nlineage = [\"2000-03-mine\"]\n{silent}");
    put(&s.0, "own/world.toml", &good);
    let why = read().unwrap_err().to_string();
    assert!(why.contains("nothing says where that is"), "{why}");

    let whole = |rel: &str| std::path::absolute(at(rel)).unwrap();
    for name in ["world.toml", ".dereth-fetched.json"] {
        let from = at("other").join(name);
        let bytes = s.read(&from).unwrap();
        s.write(&whole("other").join(name), &bytes).unwrap();
    }
    for id in ["2000-01-one", "2000-02-two", "2000-03-three"] {
        let rel = at("other/patches").join(id).join("patch.toml");
        let bytes = s.read(&rel).unwrap();
        s.write(&std::path::absolute(&rel).unwrap(), &bytes)
            .unwrap();
    }
    let (own, other) = (at("own/world.toml"), whole("other/world.toml"));
    origins.keep(&own, "own", "other", &other).unwrap();
    assert_eq!(read().unwrap().begun.unwrap().world, other);

    // What the world says itself comes first, when it is there.
    put(
        &s.0,
        "own/world.toml",
        &good.replace("[from]\n", "[from]\nworld = \"../other/world.toml\"\n"),
    );
    assert_eq!(read().unwrap().begun.unwrap().world, at("other/world.toml"));
    let gone = good.replace(
        "[from]\n",
        "[from]\nworld = \"/home/somebody/world.toml\"\n",
    );
    put(&s.0, "own/world.toml", &gone);
    assert_eq!(read().unwrap().begun.unwrap().world, other);
    // When neither is there, the one the world says is named.
    s.0.remove(&other).unwrap();
    let why = read().unwrap_err().to_string();
    assert!(why.contains("somebody"), "{why}");
    // One on another computer is refused, whatever is kept.
    let far = gone.replace("/home/", "//home/");
    put(&s.0, "own/world.toml", &far);
    let why = read().unwrap_err().to_string();
    assert!(why.contains("on another computer"), "{why}");
    assert_eq!(start(&s, &own, &far), None);
}

#[test]
fn a_world_is_known_by_where_it_is_then_by_its_key() {
    let file = File::new("kept");
    let o = file.origins();
    let here = |rel: &str| file.0.join(at(rel));
    let keep = |own: &str, key: &str, from: &str| o.keep(&here(own), key, "other", &here(from));
    let find = |own: &str, key: &str| o.find(&here(own), key, "other");
    std::fs::create_dir_all(here("a")).unwrap();
    std::fs::write(here("a/world.toml"), "").unwrap();
    keep("a/world.toml", "mine", "one/world.toml").unwrap();
    keep("b/world.toml", "mine", "two/world.toml").unwrap();
    assert_eq!(
        find("a/x/../world.toml", "mine"),
        Some(here("one/world.toml"))
    );
    assert_eq!(find("b/world.toml", "mine"), Some(here("two/world.toml")));
    // Its folder was renamed: the last one of its key. Another world, and another origin, have none.
    assert_eq!(find("c/world.toml", "mine"), Some(here("two/world.toml")));
    assert_eq!(find("c/world.toml", "yours"), None);
    assert_eq!(o.find(&here("a/world.toml"), "mine", "another"), None);
    // Written again where it is now, the place it isn't at any more is let go.
    keep("c/world.toml", "mine", "three/world.toml").unwrap();
    let text = std::fs::read_to_string(here("not there yet/origins.toml")).unwrap();
    assert_eq!(text.matches("[[world]]").count(), 2, "{text}");
    assert_eq!(find("a/world.toml", "mine"), Some(here("one/world.toml")));
}

/// The places in `file` that `o` still gives for the worlds `0..of`.
fn given(file: &File, o: &Origins, of: usize) -> usize {
    let world = |i: usize| file.0.join(format!("w{i}/world.toml"));
    let is = |i: &usize| {
        let from = o.find(&world(*i), &format!("w{i}"), "other");
        from == Some(file.0.join(format!("from{i}/world.toml")))
    };
    (0..of).filter(is).count()
}

fn keep_one(file: &File, o: &Origins, i: usize) -> Result<(), String> {
    let (world, from) = (format!("w{i}/world.toml"), format!("from{i}/world.toml"));
    o.keep(
        &file.0.join(world),
        &format!("w{i}"),
        "other",
        &file.0.join(from),
    )
}

/// Run by the test below as the other program.
#[test]
#[ignore = "another test's second program"]
fn the_other_program_that_keeps_places() {
    let Some(dir) = std::env::var_os("DERETH_TEST_ORIGINS") else {
        return;
    };
    let file = std::mem::ManuallyDrop::new(File(dir.into()));
    for i in 50..100 {
        keep_one(&file, &file.origins(), i).unwrap();
    }
}

#[test]
fn what_two_programs_keep_at_once_is_all_kept() {
    let file = File::new("two");
    let mut other = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["the_other_program_that_keeps_places", "--ignored"])
        .env("DERETH_TEST_ORIGINS", &file.0)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    for i in 0..50 {
        keep_one(&file, &file.origins(), i).unwrap();
    }
    assert!(other.wait().unwrap().success());
    assert_eq!(given(&file, &file.origins(), 100), 100);
}

/// One spoiled by hand still gives every place that reads, and the file as it was isn't lost when
/// the next one is kept.
#[test]
fn a_file_spoiled_by_hand_keeps_the_places_that_read() {
    let file = File::new("spoiled");
    let o = file.origins();
    for i in 0..3 {
        keep_one(&file, &o, i).unwrap();
    }
    let path = file.0.join("not there yet/origins.toml");
    let whole = std::fs::read_to_string(&path).unwrap();
    let spoiled = whole.replacen("key = \"w1\"", "key = \"w1", 1);
    std::fs::write(&path, &spoiled).unwrap();
    let there =
        |o: &Origins| [0, 2].map(|i| o.find(&file.0.join(format!("w{i}/world.toml")), "", "other"));
    assert!(there(&o).iter().all(Option::is_some), "{:?}", there(&o));
    keep_one(&file, &o, 3).unwrap();
    assert!(there(&o).iter().all(Option::is_some), "{:?}", there(&o));
    assert_eq!(given(&file, &o, 4), 3, "but for the spoiled one");
    let aside = file.0.join("not there yet/origins.toml.bad");
    assert_eq!(std::fs::read_to_string(&aside).unwrap(), spoiled);

    // Not even text: nothing reads, and a place can still be kept.
    std::fs::write(&path, [0xff, 0xfe, b'#', 0]).unwrap();
    assert_eq!(given(&file, &o, 4), 0);
    keep_one(&file, &o, 1).unwrap();
    assert_eq!(given(&file, &o, 4), 1);
}

#[test]
fn a_kept_place_on_another_computer_is_neither_taken_nor_given() {
    let file = File::new("far");
    let o = file.origins();
    let far = Path::new("//far/share/world.toml");
    let why = o.keep(Path::new("own/world.toml"), "own", "other", far);
    assert!(why.unwrap_err().contains("on another computer"));
    let text = "[[world]]\nworld = \"own/world.toml\"\nkey = \"own\"\nof = \"other\"\nfrom = \"//far/share/world.toml\"\n";
    std::fs::create_dir_all(file.0.join("not there yet")).unwrap();
    std::fs::write(file.0.join("not there yet/origins.toml"), text).unwrap();
    assert_eq!(o.find(Path::new("own/world.toml"), "own", "other"), None);
}

#[test]
fn the_users_file_is_in_their_own_folder_of_this_computer() {
    let home = std::env::temp_dir();
    let of = |names: &[&str]| {
        Origins::of(&|name| names.contains(&name).then(|| home.clone().into_os_string()))
    };
    let all = ["LOCALAPPDATA", "HOME", "XDG_DATA_HOME"];
    assert!(of(&all).is_some());
    assert_eq!(of(&["APPDATA"]), None);
    assert_eq!(Origins::of(&|_| Some("a/relative/one".into())), None);
}

#[test]
fn a_path_is_said_without_the_folders_it_only_passes_through() {
    for (path, said) in [
        ("a/b/../c", "a/c"),
        ("a/./b", "a/b"),
        ("../a/../../b", "../../b"),
    ] {
        assert_eq!(plain(&at(path)), at(said), "{path}");
    }
}
