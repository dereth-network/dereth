//! Where a thing is met in a month: at its own place, wherever one of its class stands, and where
//! what brings one forth does; and with a change, where that has it.

use lyceum_annals::repository::lineage;
use lyceum_annals::stands::{met, own, sources, Point};
use lyceum_annals::{Annals, Read, Schema, View, What, Work};

use crate::changes::works::{at as act, set};
use crate::scratch::Scratch;

/// Things bring others forth and sell others, and stand in spots.
const SCHEMA: &str = r#"{
  "rows": {
    "thing": { "item": "thing {class}", "file": "thing/{class:03}.toml", "key": ["class"],
      "fields": { "class": "int", "name": "text" },
      "lists": { "brings": { "fields": { "class": "int" } }, "sells": { "fields": { "class": "int" } } } },
    "spot": { "item": "spot {guid}", "file": "landblock/{cell >> 16:04X}.toml", "key": ["guid"],
      "fields": { "guid": "int", "cell": "hex", "class": "int", "at": { "list": "float", "len": 3 } } }
  },
  "titles": { "thing": ["{name}"] },
  "meanings": {
    "thing": [ { "path": "brings[].class", "names": ["thing {value}"], "gives": true },
               { "path": "sells[].class", "names": ["thing {value}"], "gives": true } ],
    "spot": [ { "path": "class", "names": ["thing {value}"], "gives": true } ]
  },
  "stands": { "spot": { "cell": "cell", "at": "at", "what": "class" } }
}"#;

/// A wolf stands by itself in one landblock, thrice in the next, and its den is in a third; the den
/// of dens is in a cave. A trader sells wolves. In the second month one of the three is gone, and
/// the den moves.
const BASE: &str = r#"
thing = [
  { class = 1, name = "Wolf" },
  { class = 2, name = "Den", brings = [{ class = 1 }] },
  { class = 3, name = "Den of dens", brings = [{ class = 2 }, { class = 3 }] },
  { class = 4, name = "Trader", sells = [{ class = 1 }] },
  { class = 5, name = "Nobody" },
]
spot = [
  { guid = 1, cell = 0x10100001, class = 1, at = [1.0, 2.0, 3.0] },
  { guid = 2, cell = 0x10110009, class = 1, at = [4.0, 5.0, 6.5] },
  { guid = 3, cell = 0x10110002, class = 1, at = [7.0, 8.0, 9.0] },
  { guid = 4, cell = 0x10110003, class = 1, at = [7.0, 9.0, 9.0] },
  { guid = 5, cell = 0x20200001, class = 2, at = [10.0, 11.0, 12.0] },
  { guid = 6, cell = 0x01010100, class = 3, at = [0.0, 0.0, -6.0] },
  { guid = 7, cell = 0x30300001, class = 4, at = [1.0, 1.0, 1.0] },
]
"#;
const LATER: &str = r#"
spot = [{ guid = 5, cell = 0x21210001 }]
[[remove]]
items = ["spot 2"]
"#;

fn world(s: &Scratch) -> Annals {
    s.put(
        "world.toml",
        "format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = [\"2001-01-new\"]\n",
    );
    let pack = |name: &str| format!("name = \"{name}\"\nformat_version = 1\n");
    s.put("base/pack.toml", &pack("base"));
    s.put("base/rows.toml", BASE);
    let dir = "patches/2001-01-new";
    let patch = "id = \"2001-01-new\"\ntitle = \"New\"\ndate = \"2001-01-15\"\nafter = \"\"\n";
    s.put(
        &format!("{dir}/patch.toml"),
        &format!("{patch}packs = [\"own\"]\n"),
    );
    s.put(&format!("{dir}/packs/own/pack.toml"), &pack("own"));
    s.put(&format!("{dir}/packs/own/rows.toml"), LATER);
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    let schema = Schema::of_text(SCHEMA).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

/// The cells `item` is met in, each with how often it is in the landblock.
fn cells(view: &View<'_>, item: &str, at: usize) -> Vec<(u32, usize)> {
    let refs = view.annals.refs().with(view);
    let item = view.item(item).unwrap();
    let all = met(view, &refs, "brings", item, at).into_iter();
    all.map(|(p, n)| (p.cell, n)).collect()
}

#[test]
fn a_class_is_met_where_one_stands_and_where_one_is_brought_forth() {
    let s = Scratch::new("stands");
    let a = world(&s);
    let none = Work::default();
    let view = none.over(&a);
    // Where the most are comes first, and of those the one whose name does.
    let all = [
        (0x1011_0009, 3),
        (0x0101_0100, 1),
        (0x1010_0001, 1),
        (0x2020_0001, 1),
    ];
    assert_eq!(cells(&view, "thing 1", 0), all);
    let later = [
        (0x1011_0002, 2),
        (0x0101_0100, 1),
        (0x1010_0001, 1),
        (0x2121_0001, 1),
    ];
    assert_eq!(cells(&view, "thing 1", 1), later);
    assert_eq!(cells(&view, "thing 4", 0), [(0x3030_0001, 1)]);
    assert!(cells(&view, "thing 5", 0).is_empty());
    // Who sells one doesn't bring it forth, and what brings itself forth is one all the same.
    let refs = a.refs();
    let names = |by: &str| -> Vec<String> {
        let from = vec![view.item("thing 1").unwrap()];
        let all = sources(&view, refs, by, from, 0).into_iter();
        all.map(|i| view.item_name(i).to_owned()).collect()
    };
    assert_eq!(names("brings"), ["thing 1", "thing 2", "thing 3"]);
    assert_eq!(names("nothing of the kind"), ["thing 1"]);
}

#[test]
fn what_stands_is_met_at_its_own_place_as_the_changes_have_it() {
    let s = Scratch::new("stands-own");
    let a = world(&s);
    let mut work = Work::default();
    let here = |work: &Work, item: &str, at: usize| {
        let view = work.over(&a);
        own(&view, view.item(item).unwrap(), at)
    };
    let was = Point {
        cell: 0x1011_0009,
        at: [4.0, 5.0, 6.5],
    };
    assert_eq!(here(&work, "spot 2", 0), Some(was));
    assert_eq!((was.block(), was.is_inside()), (0x1011, false));
    assert_eq!(cells(&work.over(&a), "spot 2", 0), [(0x1011_0009, 1)]);
    // It is gone then, and a class has no place of its own.
    assert_eq!(here(&work, "spot 2", 1), None);
    assert_eq!(here(&work, "thing 1", 0), None);
    let to = set(
        "spot 1",
        &[
            ("cell", Some("0x40400001")),
            ("at", Some("[9.0, 9.0, 9.0]")),
        ],
    );
    assert!(work.act_on(&a, act("2001-01-new", to)).unwrap());
    let out = What::TakeOut {
        item: "spot 6".into(),
    };
    assert!(work.act_on(&a, act("2001-01-new", out)).unwrap());
    assert_eq!(here(&work, "spot 1", 1).unwrap().at, [9.0; 3]);
    assert_eq!(here(&work, "spot 1", 0).unwrap().at, [1.0, 2.0, 3.0]);
    let all = [(0x1011_0002, 2), (0x2121_0001, 1), (0x4040_0001, 1)];
    assert_eq!(cells(&work.over(&a), "thing 1", 1), all);
}
