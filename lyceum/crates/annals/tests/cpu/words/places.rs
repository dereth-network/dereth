//! The places of a world are called what leads to them says, month by month, and a question names
//! them.

use std::collections::BTreeSet;

use lyceum_annals::repository::lineage;
use lyceum_annals::{Annals, Area, Ask, Asking, Atlas, Draft, Read, Schema, View, What, Work};

use crate::changes::works::{at as act, set, turn, value};
use crate::scratch::Scratch;

/// A gate leads somewhere and says where to; a sign leads where a gate does. A trader trades where
/// one stands.
const SCHEMA: &str = r#"{
  "rows": {
    "thing": { "item": "thing {class}", "file": "thing/{class:03}.toml", "key": ["class"],
      "fields": { "class": "int", "sort": "text", "name": "text" },
      "maps": { "way": { "key": "text", "value": { "fields": {
        "room": "hex", "point": { "list": "float", "len": 3 } } } } } },
    "spot": { "item": "spot {guid}", "file": "landblock/{cell >> 16:04X}.toml", "key": ["guid"],
      "fields": { "guid": "int", "cell": "hex", "class": "int",
                  "at": { "list": "float", "len": 3 } } },
    "sign": { "item": "sign {name:lower}", "file": "signs.toml", "key": ["name"],
      "fields": { "name": "text", "gate": "int" } }
  },
  "titles": { "thing": ["{name}"] },
  "stands": { "spot": { "cell": "cell", "at": "at", "what": "class" } },
  "places": {
    "thing": { "to": "way.Out", "cell": "room", "at": "point",
      "before": ["Gate to the", "Gate to"], "after": ["Gate"], "ways": ["Exit", "Surface"],
      "trades": [{ "field": "sort", "is": ["Trader"] }] },
    "sign": { "as": "gate" }
  }
}"#;

/// A gate of the class `class`, called `name`, to `cell`.
fn gate(class: i64, name: &str, cell: u32) -> String {
    format!(
        "[[thing]]\nclass = {class}\nname = \"{name}\"\n\
         way.Out = {{ room = {cell:#010X}, point = [{class}.0, 2.0, 3.5] }}\n"
    )
}

fn spot(guid: i64, cell: u32, class: i64) -> String {
    format!("[[spot]]\nguid = {guid}\ncell = {cell:#010X}\nclass = {class}\nat = [1.0, 1.0, 0.0]\n")
}

/// Two towns and a cave; and a month in which one of the towns is rebuilt elsewhere.
fn world(s: &Scratch) -> Annals {
    s.put(
        "world.toml",
        "format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = [\"2001-01-new\"]\n",
    );
    s.put("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
    let rows = [
        gate(1, "Oak Hill Gate", 0x1010_0001),
        gate(2, "Gate to Oak Hill", 0x1011_0001),
        gate(3, "OAK HILL", 0x1010_0005),
        // A long way off, and one who only says that it leads out.
        gate(4, "Oak Hill", 0x5050_0001),
        gate(5, "Exit to Oak Hill", 0x5050_0001),
        gate(6, "Surface", 0x1010_0001),
        gate(7, "Gate to the Mill", 0x1110_0002),
        gate(8, "Deep Cave", 0x0101_0100),
        // One name for three places is none's.
        gate(9, "Camp", 0x2020_0001),
        gate(10, "Camp", 0x3030_0001),
        gate(11, "Camp", 0x4040_0001),
        "[[thing]]\nclass = 20\nname = \"Ada\"\nsort = \"Trader\"\n".to_owned(),
        "[[thing]]\nclass = 21\nname = \"Bo\"\nsort = \"Guard\"\n".to_owned(),
        "[[sign]]\nname = \"The Pit\"\ngate = 8\n".to_owned(),
        spot(1, 0x1111_0001, 20),
        spot(2, 0x0102_0001, 21),
        spot(3, 0x0101_0100, 21),
        spot(6, 0x0101_0001, 21),
        spot(4, 0x6060_0001, 7),
        spot(5, 0x6060_0001, 21),
    ];
    s.put("base/rows.toml", &rows.concat());
    let dir = "patches/2001-01-new";
    s.put(
        &format!("{dir}/patch.toml"),
        "id = \"2001-01-new\"\ntitle = \"New\"\ndate = \"2001-01-15\"\nafter = \"\"\npacks = [\"own\"]\n",
    );
    s.put(
        &format!("{dir}/packs/own/pack.toml"),
        "name = \"own\"\nformat_version = 1\n",
    );
    let moved: String = (1..=3).map(|c| gate(c, "Oak Hill", 0x7070_0001)).collect();
    s.put(&format!("{dir}/packs/own/rows.toml"), &moved);
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    let schema = Schema::of_text(SCHEMA).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

/// Every place of the world at `at`: its name, its cell and what it weighs.
fn told(view: &View<'_>, at: usize) -> Vec<(String, u32, u32)> {
    let atlas = Atlas::of(view, at);
    let all = atlas.sites().iter();
    all.map(|s| (s.name.clone(), s.cell, s.weight)).collect()
}

/// What `question` finds at `at`, by the numbers of the spots.
fn found(view: &View<'_>, question: &str, at: usize) -> BTreeSet<String> {
    let ask = Ask::read(question, &view.annals.schema).unwrap();
    let out = ask.find(view, at).into_iter();
    let all = out.map(|i| view.item_name(i).to_owned());
    all.filter(|n| n.starts_with("spot")).collect()
}

#[test]
fn a_place_is_called_what_most_ways_to_it_say() {
    let s = Scratch::new("places");
    let a = world(&s);
    let draft = Draft::default();
    let view = View {
        annals: &a,
        draft: &draft,
    };
    let is = |all: &[(&str, u32, u32)]| -> Vec<(String, u32, u32)> {
        let own = |(name, cell, n): &(&str, u32, u32)| ((*name).to_owned(), *cell, *n);
        all.iter().map(own).collect()
    };
    // The hill and the mill are side by side, and who trades between them does so in the one more
    // ways lead to. The mill's one way stands somewhere.
    let want = [
        ("Oak Hill", 0x1010_0001, 13),
        ("Mill", 0x1110_0002, 2),
        ("Deep Cave", 0x0101_0100, 1),
        ("The Pit", 0x0101_0100, 1),
    ];
    assert_eq!(told(&view, 0), is(&want));
    // The hill is elsewhere from the month on, and nobody trades there.
    let want = [
        ("Mill", 0x1110_0002, 12),
        ("Oak Hill", 0x7070_0001, 3),
        ("Deep Cave", 0x0101_0100, 1),
        ("The Pit", 0x0101_0100, 1),
    ];
    assert_eq!(told(&view, 1), is(&want));
    let atlas = Atlas::of(&view, 0);
    let hill = atlas.called("oak hill").unwrap();
    assert_eq!(hill.at, [1.0, 2.0, 3.5]);
    assert_eq!((hill.land().len(), hill.is_inside()), (9, false));
    assert_eq!(atlas.beneath(0x0101).unwrap().name, "Deep Cave");
    assert_eq!(atlas.beneath(0x1010), None, "a town is no dungeon");
    let like = |typed: &str| -> Vec<&str> {
        let all = atlas.like(typed, 9).into_iter();
        all.map(|s| s.name.as_str()).collect()
    };
    assert_eq!(like("hil"), ["Oak Hill"]);
    assert_eq!(like("p"), ["The Pit"]);
    assert_eq!(like("").len(), 4);
}

#[test]
fn a_question_finds_what_stands_in_a_place() {
    let s = Scratch::new("places");
    let a = world(&s);
    let mut work = Work::default();
    let named = set("thing 7", &[("name", Some("\"Gate to Ada's Mill\""))]);
    let rock = What::Make {
        item: "thing 30".into(),
        like: Some("thing 7".into()),
        fields: vec![
            turn("name", Some(value("\"Far Rock\""))),
            turn(
                "way.Out",
                Some(value("{ room = 0x60600001, point = [0.0, 0.0, 0.0] }")),
            ),
        ],
    };
    for what in [named, rock] {
        assert_eq!(work.act_on(&a, act("2001-01-new", what)), Ok(true));
    }
    let view = work.over(&a);
    let of =
        |all: &[&str]| -> BTreeSet<String> { all.iter().map(|n| format!("spot {n}")).collect() };
    // The hill's own landblock and those around it; of a cave the rooms, and not the land over it.
    assert_eq!(found(&view, "in:\"oak hill\"", 0), of(&["1"]));
    assert_eq!(found(&view, "in:\"Deep Cave\"", 0), of(&["3"]));
    assert_eq!(
        found(&view, "in:\"The Pit\",Mill,6060", 0),
        of(&["1", "3", "4", "5"])
    );
    assert_eq!(
        found(&view, "in:\"oak hill\"", 1),
        of(&[]),
        "it is elsewhere by now"
    );
    // A change says so at once.
    assert_eq!(found(&view, "in:\"Ada's Mill\"", 1), of(&["1"]));
    assert_eq!(found(&view, "in:\"Far Rock\"", 1), of(&["4", "5"]));
    let slips = |text: &str, at: usize| {
        let ask = Ask::read(text, &a.schema).unwrap();
        ask.slips(&view, at)
    };
    assert_eq!(slips("in:Mill", 0), [""; 0]);
    assert_eq!(
        slips("in:Oak", 0),
        ["no place is called Oak in this month, but Oak Hill is"]
    );
    assert_eq!(
        slips("in:Camp", 0),
        ["no place is called Camp in this month"]
    );
    let area = |blocks: &[u16], rooms: &[u16]| {
        Some(Area {
            blocks: blocks.iter().copied().collect(),
            rooms: rooms.iter().copied().collect(),
        })
    };
    let land = |text: &str| Ask::read(text, &a.schema).unwrap().area(&view, 0);
    assert_eq!(land("kind:spot"), None);
    assert_eq!(land("-in:0101"), None);
    assert_eq!(land("in:\"Deep Cave\",0202"), area(&[0x0202], &[0x0101]));
    assert_eq!(land("in:Mill in:1111,2222"), area(&[0x1111], &[]));
    assert_eq!(land("in:\"Deep Cave\" in:0101"), area(&[], &[0x0101]));
    assert_eq!(land("in:\"Deep Cave\" in:Mill"), area(&[], &[]));
}

#[test]
fn places_are_offered_by_their_names() {
    let s = Scratch::new("places");
    let a = world(&s);
    let atlas = Atlas::of(&Work::default().over(&a), 0);
    let asking = Asking {
        read: &a,
        words: a.words(),
        at: 0,
        most: 12,
        counts: None,
        places: Some(&atlas),
    };
    let offered = |text: &str| -> Vec<(String, String, String)> {
        let all = asking.part(text, text.len()).meant.into_iter();
        all.map(|m| (m.text, m.plain, m.note)).collect()
    };
    let one = |text: &str, plain: &str, note: &str| (text.into(), plain.into(), note.into());
    assert_eq!(offered("in:oa"), [one("Oak Hill", "\"Oak Hill\"", "1010")]);
    assert_eq!(
        offered("in:\"dee"),
        [one("Deep Cave", "\"Deep Cave\"", "rooms of 0101")]
    );
    assert_eq!(offered("in:0101, mi"), [one("Mill", "Mill", "1110")]);
}
