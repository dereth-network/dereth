//! A world that begins at a month of another one: read as a copy of that one would be, and written in
//! its own months alone.

use std::collections::BTreeMap;

use lyceum_annals::change::About;
use lyceum_annals::grounds::Landblock;
use lyceum_annals::repository::home;
use lyceum_annals::save::write;
use lyceum_annals::{Annals, Atlas, Work};

use super::drafts::open;
use crate::changes::works::{all, at, reads, set, small};
use crate::scratch::Scratch;

/// A new world over the small one's third month, and a whole copy of that one cut there.
fn begun() -> (Scratch, Scratch, Scratch) {
    let (other, _) = small();
    let own = Scratch::new("own");
    let copy = Scratch::new("copy");
    let text = |within: &str| std::fs::read_to_string(other.path().join(within)).unwrap();
    let head =
        text("world.toml").replace("name = \"small\"\n", "key = \"small\"\ntitle = \"Small\"\n");
    other.put("world.toml", &head);
    copy.put("world.toml", &head.replace("2001-04-d", "2001-04-mine"));
    copy.put("base/things.toml", &text("base/things.toml"));
    for id in ["2001-01-a", "2001-02-b", "2001-03-c"] {
        for file in ["patch.toml", "packs/rows/things.toml"] {
            let within = format!("patches/{id}/{file}");
            copy.put(&within, &text(&within));
        }
    }
    let link = toml::Value::from(other.path().join("world.toml").to_str().unwrap());
    own.put(
        "world.toml",
        &format!("format_version = 1\nkey = \"own\"\ntitle = \"Own\"\nlineage = [\"2001-04-mine\"]\n\n[from]\nworld = {link}\nkey = \"small\"\ntitle = \"Small\"\nmonth = \"2001-03-c\"\n"),
    );
    for s in [&own, &copy] {
        s.put(
            "patches/2001-04-mine/patch.toml",
            "id = \"2001-04-mine\"\ntitle = \"Mine\"\ndate = \"2001-04-01\"\nafter = \"2001-03-c\"\npacks = [\"rows\"]\n",
        );
        s.put(
            "patches/2001-04-mine/packs/rows/things.toml",
            "[[thing]]\nid = 2\nint.power = 99\n",
        );
    }
    (other, own, copy)
}

fn work(a: &Annals, month: &str) -> Result<Work, String> {
    let mut w = Work::default();
    w.act_on(a, at(month, set("thing 1", &[("price", Some("3.5"))])))?;
    Ok(w)
}

#[test]
fn it_reads_as_a_copy_of_the_other_world_would_in_every_month() {
    let (_other, own, copy) = begun();
    let (own, copy) = (open(&own), open(&copy));
    let ids = |a: &Annals| a.layers.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&own), ids(&copy));
    let none = Work::default();
    assert_eq!(all(&none.over(&own)), all(&none.over(&copy)));
    let others: Vec<bool> = own.layers.iter().map(|l| l.others).collect();
    assert_eq!(others, [true, true, true, true, false]);
    assert!(copy.layers.iter().all(|l| !l.others));
}

#[test]
fn a_change_goes_into_its_own_month_and_none_into_the_others() {
    let (other, own, _) = begun();
    let a = open(&own);
    let why = work(&a, "2001-03-c").unwrap_err();
    assert_eq!(
        why,
        "2001-03-c (March 2001) belongs to Small. Make the change in Mine (April 2001)"
    );
    let w = work(&a, "2001-04-mine").unwrap();
    let files = w.over(&a).files().unwrap();
    write(&files).unwrap();
    let b = open(&own);
    let none = Work::default();
    assert_eq!(
        reads(&none.over(&b), "thing 1", "price", 4).as_deref(),
        Some("3.5")
    );
    assert_eq!(
        reads(&none.over(&b), "thing 1", "price", 3).as_deref(),
        Some("12.5")
    );
    // The other world is as it was.
    let o = open(&other);
    assert_eq!(
        reads(&none.over(&o), "thing 1", "price", 4).as_deref(),
        Some("12.5")
    );
}

#[test]
fn it_is_known_by_its_own_name_and_credited_to_nobody_until_it_says_so() {
    let (other, own, _) = begun();
    other.put(
        "base/pack.toml",
        "name = \"base\"\nauthors = [\"The Others\"]\n",
    );
    // What its new pack says when a change makes one.
    let (month, patch) = ("2001-04-mine", "patches/2001-04-mine/patch.toml");
    let text = std::fs::read_to_string(own.path().join(patch)).unwrap();
    own.put(patch, &text.replace("[\"rows\"]", "[]"));
    let made = |a: &Annals| {
        let w = work(a, month).unwrap();
        let files = w.over(a).files().unwrap();
        let pack = files.iter().find(|f| f.0.ends_with("pack.toml"));
        pack.unwrap().1.clone().unwrap()
    };
    let a = open(&own);
    let said = made(&a);
    assert!(!said.contains("authors"), "{said}");
    let sent = About::default().sent(&home(&a.world));
    assert_eq!(sent.world, "own");
    let text = std::fs::read_to_string(own.path().join("world.toml")).unwrap();
    own.put("world.toml", &format!("authors = [\"Me\"]\n{text}"));
    let said = made(&open(&own));
    assert!(said.contains("authors = [\"Me\"]"), "{said}");
}

const PACK: &str = "patches/2001-04-mine/packs/rows";

#[test]
fn land_that_another_program_saves_is_told_and_leaves_what_was_read_as_it_was() {
    let (_other, own, _) = begun();
    own.put("world.lock", "[clothing]\nhat = 0x10000001\n");
    let a = open(&own);
    let before = a.land();
    assert_eq!((a.land(), a.outgrown()), (before, None));
    let hill = "[[vertex]]\nat = [1, 1]\nheight = 9\n";
    own.put(&format!("{PACK}/edits/landblocks/A9B4.toml"), hill);
    // A new room of the land gets its number.
    own.put(
        "world.lock",
        "[clothing]\nhat = 0x10000001\n[cell]\n\"rows/hall\" = 0xA9B40100\n",
    );
    let after = a.land();
    assert_ne!(before, after);
    assert!(a.is_as_read() && a.outgrown().is_none());
    // What changes the annals' own numbers is another world.
    own.put("world.lock", "[clothing]\nhat = 0x10000002\n");
    assert!(!a.is_as_read());
    own.put("world.lock", "[clothing]\nhat = 0x10000001\n");
    assert!(a.is_as_read());
    own.put(
        &format!("{PACK}/edits/scenery/000000.toml"),
        "[[point]]\nat = [1, 1]\nkind = \"none\"\n",
    );
    assert_ne!(a.land(), after);
}

#[test]
fn a_row_a_model_or_a_pack_that_another_program_adds_is_told_and_another_worlds_is_not() {
    let (other, own, _) = begun();
    let a = open(&own);
    other.put("patches/2001-02-b/patch.toml", "id = \"2001-02-b\"\n");
    assert!(!a.is_as_read());
    assert_eq!(a.outgrown(), None);
    own.put(
        &format!("{PACK}/things.toml"),
        "[[thing]]\nid = 2\nint.power = 98\n",
    );
    let row = a.outgrown();
    assert!(row.is_some());
    own.put(&format!("{PACK}/art/stone.glb"), "stone");
    let model = a.outgrown();
    assert!(model.is_some() && model != row);
    let patch = "patches/2001-04-mine/patch.toml";
    let text = std::fs::read_to_string(own.path().join(patch)).unwrap();
    own.put(patch, &text.replace("[\"rows\"]", "[\"rows\", \"land\"]"));
    assert!(a.outgrown().is_some() && a.outgrown() != model);
}

#[test]
fn the_landblocks_an_update_of_its_own_changes_are_listed_with_its_dungeons() {
    let (other, own, _) = begun();
    let others = "patches/2001-02-b/packs/rows/edits/landblocks/0101.toml";
    other.put(others, "");
    let file = |name: &str| format!("{PACK}/edits/landblocks/{name}");
    own.put(&file("A9B4.toml"), "[[vertex]]\nat = [1, 1]\nheight = 9\n");
    own.put(&file("019E.toml"), "[dungeon]\nname = \"Deep Hall\"\n");
    own.put(&file("0202.toml"), "this isn't toml");
    own.put(&file("notes.txt"), "");
    own.put(&file("A9B4B.toml"), "");
    let a = open(&own);
    let of = |block, dungeon: Option<&str>| Landblock {
        block,
        dungeon: dungeon.map(str::to_owned),
    };
    let all = [
        of(0x019E, Some("Deep Hall")),
        of(0x0202, None),
        of(0xA9B4, None),
    ];
    assert_eq!(a.landblocks(4), all);
    assert_eq!((a.landblocks(2), a.landblocks(9)), (Vec::new(), Vec::new()));
}

#[test]
fn a_dungeon_an_update_builds_is_known_by_its_name_from_that_month_on() {
    let (_other, own, _) = begun();
    let file = format!("{PACK}/edits/landblocks/019E.toml");
    own.put(&file, "[dungeon]\nname = \"Deep Hall\"\n");
    let a = open(&own);
    let none = Work::default();
    let atlas = |at| Atlas::of(&none.over(&a), at, &BTreeMap::new());
    let (before, after) = (atlas(3), atlas(4));
    assert!(before.beneath(0x019E).is_none() && !before.is_dungeon(0x019E));
    let site = after.beneath(0x019E).expect("it has a name");
    assert_eq!(site.title(), "Deep Hall");
    assert!(after.is_dungeon(0x019E));
    assert_eq!(after.called("deep hall").map(|s| s.block()), Some(0x019E));
}
