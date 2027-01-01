//! The places of a world are called what leads to them says, month by month, and a question names
//! them.

use std::collections::{BTreeMap, BTreeSet};

use lyceum_annals::ask::When;
use lyceum_annals::nothing::{How, Near, Nothing};
use lyceum_annals::repository::lineage;
use lyceum_annals::stands::{said, Point};
use lyceum_annals::words::Spot;
use lyceum_annals::{Annals, Area, Ask, Asking, Atlas, Draft, Read, Schema, Val, View, What, Work};

use crate::changes::works::{at as act, set, turn, value};
use crate::scratch::Scratch;

/// A gate leads somewhere and says where to; a sign leads where a gate does. A trader trades where
/// one stands. Charms of the sorts 4 and 5 take whoever they are used on somewhere.
const SCHEMA: &str = r#"{
  "rows": {
    "thing": { "item": "thing {class}", "file": "thing/{class:03}.toml", "key": ["class"],
      "fields": { "class": "int", "sort": { "name": "Sort" }, "name": "text", "note": "text" },
      "maps": { "way": { "key": "text", "value": { "fields": {
        "room": "hex", "point": { "list": "float", "len": 3 } } } },
        "home": { "key": "text", "value": "int" } } },
    "spot": { "item": "spot {guid}", "file": "landblock/{cell >> 16:04X}.toml", "key": ["guid"],
      "fields": { "guid": "int", "cell": "hex", "class": "int",
                  "at": { "list": "float", "len": 3 } } },
    "sign": { "item": "sign {name:lower}", "file": "signs.toml", "key": ["name"],
      "fields": { "name": "text", "gate": "int" } },
    "door": { "item": "door {home} {room:#010X}", "file": "doors.toml", "key": ["home", "room"],
      "fields": { "home": "int", "room": "hex", "x": "float", "y": "float", "z": "float" } },
    "charm": { "item": "charm {id}", "file": "charms.toml", "key": ["id"],
      "fields": { "id": "int", "name": "text", "room": "hex", "x": "float", "y": "float" } }
  },
  "meanings": {
    "thing": [{ "path": "way.*.room", "names": ["block {value >> 16:04X}"], "point": "point" }],
    "door": [{ "path": "room", "names": ["block {value >> 16:04X}"], "point": ["x", "y", "z"] }],
    "sign": [{ "path": "gate", "names": ["thing {value}"] }]
  },
  "enums": { "Sort": { "1": "Trader", "2": "Guard", "3": "NightGuard" } },
  "titles": { "thing": ["{name}"], "charm": ["{name}"] },
  "stands": { "spot": { "cell": "cell", "at": "at", "what": "class" } },
  "places": {
    "thing": { "to": "way.Out", "cell": "room", "at": "point",
      "before": ["Gate to the", "Gate to"], "after": ["Gate"], "ways": ["Exit", "Surface"],
      "trades": [{ "field": "sort", "is": ["Trader"] }] },
    "sign": { "as": "gate" },
    "door": { "of": "home", "by": "home.Number", "cell": "room", "point": ["x", "y", "z"] },
    "charm": { "cell": "room", "point": ["x", "y", "z"], "sorts": [4, 5],
      "before": ["Into the"], "until": ["Charm from"], "after": ["Charm"],
      "ways": ["Thrown", "Charm"] }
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
    with(s, &[])
}

/// The same with the rows of `more`.
fn with(s: &Scratch, more: &[String]) -> Annals {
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
        "[[thing]]\nclass = 20\nname = \"Ada\"\nsort = \"Trader\"\n\
         note = \"I buy wax.\"\n"
            .to_owned(),
        "[[thing]]\nclass = 21\nname = \"Bo\"\nsort = \"Guard\"\n".to_owned(),
        "[[sign]]\nname = \"The Pit\"\ngate = 8\n".to_owned(),
        spot(1, 0x1111_0001, 20),
        spot(2, 0x0102_0001, 21),
        spot(3, 0x0101_0100, 21),
        spot(6, 0x0101_0001, 21),
        spot(4, 0x6060_0001, 7),
        spot(5, 0x6060_0001, 21),
    ];
    s.put("base/rows.toml", &(rows.concat() + &more.concat()));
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
    let moved = moved + "[[thing]]\nclass = 40\nname = \"Zed\"\n";
    s.put(&format!("{dir}/packs/own/rows.toml"), &moved);
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    let schema = Schema::of_text(SCHEMA).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

/// Every place of the world at `at`: its name, its cell and what it weighs.
fn told(view: &View<'_>, at: usize) -> Vec<(String, u32, u32)> {
    let atlas = Atlas::of(view, at, &BTreeMap::new());
    let all = atlas.sites().iter();
    all.map(|s| (s.name.clone(), s.cell, s.weight)).collect()
}

/// What `question` finds at `at`, by name.
fn found(view: &View<'_>, question: &str, at: usize) -> BTreeSet<String> {
    let ask = Ask::read(question, &view.annals.schema).unwrap();
    let out = ask.find(view, at).into_iter();
    out.map(|i| view.item_name(i).to_owned()).collect()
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
    let atlas = Atlas::of(&view, 0, &BTreeMap::new());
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
        ["there's no location called Oak in this month. Did you mean Oak Hill?"]
    );
    assert_eq!(
        slips("in:Camp", 0),
        ["there's no location called Camp in this month"]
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

fn names(all: &[&str]) -> BTreeSet<String> {
    all.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn a_class_stands_where_what_is_one_of_it_does() {
    let s = Scratch::new("places");
    let a = world(&s);
    let mut work = Work::default();
    // Ada goes to where Bo is, and Bo is given a name that says what he is.
    let moved = set("spot 1", &[("cell", Some("0x60600001"))]);
    let titled = set("thing 21", &[("name", Some("\"Trader Bo\""))]);
    for what in [moved, titled] {
        assert_eq!(work.act_on(&a, act("2001-01-new", what)), Ok(true));
    }
    let view = work.over(&a);
    for (question, at, all) in [
        // Asked nothing else, it is what stands there itself.
        ("in:6060", 0, &["spot 4", "spot 5"][..]),
        ("in:6060 is:new,changed,earlier", 0, &["spot 4", "spot 5"]),
        ("in:6060 kind:thing", 0, &["thing 21", "thing 7"]),
        ("in:6060 kind:spot", 0, &["spot 4", "spot 5"]),
        // Asked by words, by a type or by a field, what these are.
        ("in:6060 gate", 0, &["thing 7"]),
        ("in:6060 guard", 0, &["thing 21"]),
        ("in:6060 guards", 0, &["thing 21"]),
        ("in:6060 sort = guard", 0, &["thing 21"]),
        ("in:6060 trader", 0, &[]),
        ("in:\"Oak Hill\" trader", 0, &["thing 20"]),
        // By another month she is elsewhere, and a word is one of a name as well.
        ("in:6060 trader", 1, &["thing 20", "thing 21"]),
        ("in:1111 trader", 1, &[]),
        // In a cave, and on the land over it.
        ("in:\"Deep Cave\" guard", 0, &["thing 21"]),
        ("in:1010 -in:6060 sort = trader", 0, &[]),
        ("not in:6060 sort = trader", 0, &["thing 20"]),
        ("not in:6060 sort = trader", 1, &[]),
    ] {
        assert_eq!(found(&view, question, at), names(all), "{question} at {at}");
    }
    // Whoever comes later, or is gone, stands where it does then.
    let ask = |text: &str| Ask::read(text, &a.schema).unwrap();
    let looked = |text: &str, at: usize| ask(text).look(&view, at).len();
    assert_eq!((looked("in:6060 ada", 0), looked("in:6060 ada", 1)), (0, 1));
}

#[test]
fn a_word_is_also_the_type_a_thing_is_of() {
    let s = Scratch::new("places");
    let a = world(&s);
    let mut work = Work::default();
    let night = What::Make {
        item: "thing 30".into(),
        like: None,
        fields: vec![
            turn("name", Some(value("\"Cy\""))),
            turn("sort", Some(value("\"NightGuard\""))),
        ],
    };
    assert_eq!(work.act_on(&a, act("2001-01-new", night)), Ok(true));
    let view = work.over(&a);
    for (question, all) in [
        ("trader", &["thing 20"][..]),
        ("Traders", &["thing 20"]),
        ("guard", &["thing 21"]),
        // Only a type's whole name is one; several words are one when they are.
        ("trad", &[]),
        ("night guard", &["thing 30"]),
        ("night", &[]),
        ("night guards cy", &["thing 30"]),
        ("not guard ada", &["thing 20"]),
        ("not trader ada", &[]),
        // A number is one.
        ("2", &["thing 2"]),
    ] {
        assert_eq!(found(&view, question, 1), names(all), "{question}");
    }
}

#[test]
fn what_finds_nothing_says_which_part_does_and_what_would() {
    let s = Scratch::new("places");
    let a = world(&s);
    let view = View {
        annals: &a,
        draft: &Draft::default(),
    };
    let near = |text: &str, finds: usize, how: How| Near {
        text: text.to_owned(),
        finds,
        how,
    };
    let less = |text: &str, finds: usize| near(text, finds, How::Less);
    let says = |text: &str, finds: usize| near(text, finds, How::Says);
    for (text, at, part, but, others) in [
        (
            "in:6060 trader",
            0,
            "trader",
            Some(less("in:6060", 2)),
            vec![less("in:6060", 2), less("trader", 1)],
        ),
        (
            "trader in:6060",
            0,
            "in:6060",
            Some(less("trader", 1)),
            vec![less("trader", 1), less("in:6060", 2)],
        ),
        // Every part that leaves nothing is left out.
        (
            "sold in:6060 bow gate",
            0,
            "sold",
            Some(less("in:6060 gate", 1)),
            vec![less("in:6060 gate", 1)],
        ),
        ("nobody", 0, "nobody", None, vec![]),
        ("name = nobody", 0, "name = nobody", None, vec![]),
        // What nearly everything is isn't offered.
        ("nobody not ada", 0, "nobody", None, vec![]),
        (
            "trader is:new",
            1,
            "is:new",
            Some(less("trader", 1)),
            vec![less("trader", 1), less("is:new", 1)],
        ),
        // What nothing is called by may be said by someone, all of it or the one word.
        ("wax", 0, "wax", None, vec![says("says:wax", 1)]),
        ("buy wax", 0, "buy", None, vec![says("says:\"buy wax\"", 1)]),
        (
            "trader wax lots",
            0,
            "wax",
            Some(less("trader", 1)),
            vec![less("trader", 1)],
        ),
        (
            "ada wax",
            0,
            "wax",
            Some(less("ada", 1)),
            vec![says("ada says:wax", 1), less("ada", 1)],
        ),
        // What only another month has.
        (
            "zed",
            0,
            "",
            None,
            vec![near("is:later zed", 1, How::When(When::Later))],
        ),
        // Or it is what a thing names.
        (
            "pit deep cave",
            0,
            "deep",
            Some(less("pit", 1)),
            vec![
                near("pit uses:\"deep cave\"", 1, How::Uses),
                less("pit", 1),
                less("deep cave", 1),
            ],
        ),
    ] {
        let told = Nothing::of(text, &view, at, None);
        let part = part.to_owned();
        let near = others;
        assert_eq!(told, Nothing { part, but, near }, "{text}");
    }
    // What finds some leaves nothing to tell.
    assert_eq!(Nothing::of("trader", &view, 0, None), Nothing::default());
}

#[test]
fn places_are_offered_by_their_names() {
    let s = Scratch::new("places");
    let a = world(&s);
    let atlas = Atlas::of(&Work::default().over(&a), 0, &BTreeMap::new());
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
        [one("Deep Cave", "\"Deep Cave\"", "inside 0101")]
    );
    assert_eq!(offered("in:0101, mi"), [one("Mill", "Mill", "1110")]);
}

/// Three ruins of one name; and a house of two parts, one of them beneath the land.
fn ruins() -> Vec<String> {
    let house = "[[thing]]\nclass = 40\nname = \"Villa\"\nhome.Number = 831\n".to_owned();
    let door = |cell: u32| {
        format!("[[door]]\nhome = 831\nroom = {cell:#010X}\nx = 7.0\ny = 8.0\nz = 0.0\n")
    };
    vec![
        gate(31, "A Ruin", 0x0301_0100),
        gate(32, "A Ruin", 0x0311_0100),
        gate(33, "A Ruin", 0x0321_0100),
        gate(34, "Surface", 0x1010_0001),
        gate(35, "Up", 0x0301_0105),
        spot(31, 0x1010_0009, 31),
        spot(32, 0x6060_0001, 31),
        spot(34, 0x0301_0101, 34),
        spot(35, 0x0301_0102, 35),
        house,
        door(0x5A5A_0102),
        door(0x0400_0100),
        spot(40, 0x5A5A_0102, 40),
        spot(41, 0x0400_0101, 40),
        spot(42, 0x5A5A_0001, 21),
    ]
}

#[test]
fn a_dungeon_is_found_also_by_a_name_that_others_have() {
    let s = Scratch::new("places");
    let a = with(&s, &ruins());
    let work = Work::default();
    let view = work.over(&a);
    let atlas = Atlas::of(&view, 0, &BTreeMap::new());
    let ruins = atlas.like("a ruin", 9);
    let said: Vec<(String, String)> = ruins.iter().map(|s| (s.title(), s.asks())).collect();
    let one = |title: &str, asks: &str| (title.to_owned(), asks.to_owned());
    // The one that something stands to lead into comes first.
    let want = [
        one("A Ruin (0301)", "in:0301"),
        one("A Ruin (0311)", "in:0311"),
        one("A Ruin (0321)", "in:0321"),
    ];
    assert_eq!(said, want);
    assert_eq!(atlas.called("A Ruin"), None, "it is none's alone");
    assert_eq!(atlas.beneath(0x0311).unwrap().title(), "A Ruin (0311)");
    // The rooms beneath a house are the house's; its other part stands on the land and is no
    // place of its own.
    let villa = atlas.called("villa 831").unwrap();
    assert_eq!((villa.block(), villa.weight), (0x0400, 1));
    assert_eq!(villa.at, [7.0, 8.0, 0.0]);
    assert_eq!(atlas.beneath(0x5A5A), None);
}

#[test]
fn a_dungeon_knows_what_leads_into_it_and_out() {
    let s = Scratch::new("places");
    let a = with(&s, &ruins());
    let work = Work::default();
    let view = work.over(&a);
    let atlas = Atlas::of(&view, 0, &BTreeMap::new());
    let into = |block: u16| -> Vec<(String, Vec<String>)> {
        let name = |f: &(_, _)| view.item_name(f.0).to_owned();
        let all = atlas.ways_in(block);
        all.map(|p| (p.title.clone(), p.from.iter().map(name).collect()))
            .collect()
    };
    let out = |block: u16| -> Vec<(String, u32, String)> {
        let all = atlas.ways_out(block);
        all.map(|(p, by)| (p.title.clone(), p.to.cell, view.item_name(by).to_owned()))
            .collect()
    };
    let one = |title: &str, from: &[&str]| {
        let from = from.iter().map(|f| (*f).to_owned()).collect();
        (title.to_owned(), from)
    };
    // What only leads from one room of it to another is no way in.
    assert_eq!(into(0x0301), [one("A Ruin", &["spot 31", "spot 32"])]);
    assert_eq!(into(0x0311), [one("A Ruin", &[])]);
    assert_eq!(
        out(0x0301),
        [("Surface".into(), 0x1010_0001, "spot 34".into())]
    );
    assert_eq!(out(0x0311), []);
    // Each part of a house leads to the other.
    assert_eq!(into(0x0400), [one("Villa 831", &["spot 40"])]);
    assert_eq!(
        out(0x0400),
        [("Villa 831".into(), 0x5A5A_0102, "spot 41".into())]
    );
}

/// The charm `id` called `name`, to `room`.
fn charm(id: i64, name: &str, room: u32) -> String {
    format!("[[charm]]\nid = {id}\nname = \"{name}\"\nroom = {room:#010X}\nx = {id}.0\ny = 5.0\n")
}

#[test]
fn what_takes_one_there_names_a_dungeon_that_nothing_else_does() {
    let s = Scratch::new("places");
    let mut more = ruins();
    more.extend([
        charm(1, "Into the Old Well.", 0x0600_0100),
        charm(2, "Old Well Charm from Oak Hill", 0x0600_0101),
        charm(3, "Cellar", 0x0600_0102),
        // Of those said as often, the shortest.
        charm(9, "Greater Den Charm", 0x0601_0100),
        charm(10, "Den", 0x0601_0100),
        charm(11, "Thrown Out", 0x0602_0100),
        // A gate and a house say it already; and the land has a name by gates alone.
        charm(12, "Attic", 0x0101_0100),
        charm(13, "Attic", 0x0400_0100),
        charm(14, "Meadow", 0x0800_0001),
        // It leads somewhere, but is of a sort that doesn't take one there; the next one the files
        // haven't got.
        charm(15, "Shed", 0x0603_0100),
        charm(16, "Shed", 0x0603_0100),
        // The class of its number stands somewhere, which is none of its own.
        charm(31, "Barn", 0x0604_0100),
        // Where it leads isn't known, and the world says so: of the thing, or of its room alone.
        charm(17, "Far Tower", 0x0605_0100)
            + "prov = { from = \"authored\", by = \"us\", note = \"stand-in: nobody knows\" }\n",
        charm(18, "Far Tower", 0x0605_0100)
            + "[charm.prov]\nfrom = \"authored\"\nby = \"us\"\n[charm.prov.fields.room]\n\
               from = \"authored\"\nby = \"us\"\nnote = \"stand-in: nobody knows\"\n",
        // What it once stood in for doesn't matter.
        charm(19, "Mill", 0x0606_0100)
            + "prov = { from = \"authored\", by = \"us\", note = \"dated: was a stand-in: once\" }\n",
    ]);
    let a = with(&s, &more);
    let work = Work::default();
    let view = work.over(&a);
    let mut sorts: BTreeMap<i64, i64> = [1, 2, 3, 9, 10, 11, 12, 13, 14, 17, 18, 19, 31]
        .map(|id| (id, 4))
        .into();
    sorts.extend([(3, 5), (15, 1)]);
    let atlas = Atlas::of(&view, 0, &sorts);
    let called = |block: u16| atlas.beneath(block).map(lyceum_annals::Site::title);
    for (block, name) in [
        (0x0600, Some("Old Well (0600)")),
        (0x0601, Some("Den (0601)")),
        (0x0602, None),
        (0x0101, Some("Deep Cave")),
        (0x0400, Some("Villa 831 (0400)")),
        (0x0603, None),
        (0x0604, Some("Barn (0604)")),
        (0x0605, None),
        (0x0606, Some("Mill (0606)")),
    ] {
        assert_eq!(called(block).as_deref(), name, "{block:04X}");
    }
    // Each of its names finds it, and a question means it by its landblock.
    let cellar = atlas.called("cellar").unwrap();
    assert_eq!(
        (cellar.asks().as_str(), cellar.at),
        ("in:0600", [3.0, 5.0, 0.0])
    );
    assert_eq!(atlas.called("meadow"), None);
    let into = |block: u16| -> Vec<(&str, bool, usize)> {
        let all = atlas.ways_in(block);
        all.map(|p| (view.item_name(p.by), p.used, p.from.len()))
            .collect()
    };
    assert_eq!(
        into(0x0600),
        [
            ("charm 3", true, 0),
            ("charm 1", true, 0),
            ("charm 2", true, 0)
        ]
    );
    assert_eq!(into(0x0101), [("charm 12", true, 0), ("thing 8", false, 0)]);
    assert_eq!(into(0x0602), [("charm 11", true, 0)]);
    assert_eq!(
        (into(0x0603), into(0x0604), into(0x0605)),
        (vec![], vec![("charm 31", true, 0)], vec![])
    );
    // Without the files nobody knows which do.
    assert_eq!(Atlas::of(&view, 0, &BTreeMap::new()).beneath(0x0600), None);
}

#[test]
fn the_nearest_place_is_the_one_whose_ways_end_closest() {
    let s = Scratch::new("places");
    let a = world(&s);
    let atlas = Atlas::of(&Work::default().over(&a), 0, &BTreeMap::new());
    let near = |cell: u32, x: f64, y: f64| {
        let at = [x, y, 0.0];
        atlas.near(Point { cell, at }).map(|s| s.name.as_str())
    };
    // The hill matters more, and the mill begins one landblock to the east of it.
    assert_eq!(near(0x1010_0001, 90.0, 2.0), Some("Oak Hill"));
    assert_eq!(near(0x1010_0001, 110.0, 2.0), Some("Mill"));
    assert_eq!(near(0x0F0F_0001, 0.0, 0.0), Some("Oak Hill"));
    assert_eq!(near(0x1310_0001, 0.0, 0.0), None);
    // What is in rooms is near nothing on the land.
    assert_eq!(near(0x0101_0001, 0.0, 0.0), None);
}

#[test]
fn a_cell_says_the_point_beside_it() {
    let s = Scratch::new("places");
    let a = with(&s, &ruins());
    let work = Work::default();
    let view = work.over(&a);
    let point = |item: &str, field: &str, within: Option<&str>| -> Option<Point> {
        let item = view.item(item)?;
        let state = view.state(item, 0);
        let of = |f: &str| Some(view.value(state.get(view.name_id(f)?)?.value));
        let whole = Spot::whole(view.kind_of(item), field);
        let v = of(field)?;
        let (Some(name), Val::Table(t)) = (within, v) else {
            return said(&view, whole, v, &of);
        };
        let path = [name.to_owned()];
        let spot = Spot {
            path: &path,
            beside: Some(t),
            ..whole
        };
        said(&view, spot, t.get(name)?, &of)
    };
    let mill = Point {
        cell: 0x1110_0002,
        at: [7.0, 2.0, 3.5],
    };
    assert_eq!(point("thing 7", "way.Out", Some("room")), Some(mill));
    assert_eq!(point("thing 7", "way.Out", None), Some(mill), "all of it");
    assert_eq!(point("thing 7", "way.Out", Some("point")), None);
    assert_eq!(point("thing 7", "class", None), None);
    let below = Point {
        cell: 0x0400_0100,
        at: [7.0, 8.0, 0.0],
    };
    assert_eq!(point("door 831 0x04000100", "room", None), Some(below));
    assert_eq!(point("door 831 0x04000100", "x", None), None);
}
