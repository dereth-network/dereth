//! Behaviour: none (tooling: the pack format's worlds that begin at a month of another)
//! A world that names another and one of its months in place of a base: whose each layer is, what it
//! has from the other, and what is said when the other isn't what it was.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dereth_pack::begun::{from_of, plain};
use dereth_pack::lineage::Lineage;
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
