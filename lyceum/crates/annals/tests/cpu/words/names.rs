//! What names what, what things are called and what a change makes wrong, in worlds made by chance:
//! the same as every item read in every month and searched by hand says.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use dereth_pack::lineage::LayerDef;
use lyceum_annals::repository::lineage;
use lyceum_annals::typing::Sort;
use lyceum_annals::value::Val;
use lyceum_annals::words::Spot;
use lyceum_annals::{
    Annals, Ask, Checked, Draft, Fault, Hand, ItemId, Months, Read, Refs, Schema, View, Words,
    Wrong,
};
use toml::Value;

use crate::scratch::Scratch;
use crate::toy::{self, Chance};

/// The toy game's rows and what they say. A spot holds a thing, and links to another in its own
/// landblock. A thing's wares are things, or, when its `c` is 1, the spot of the number where there
/// is one; its `a` is a craft, of which one goes when the new ones come; its `b` is a thing it gives
/// while there is trade, and is what it looks like too. What it does sets a number of those. One with
/// the craft 1 needs a `c`, and one like the third a number of any sort.
pub const SCHEMA: &str = r#"{
  "rows": {
    "rules": { "item": "rules", "file": "rules.toml", "key": [], "fields": {},
               "tables": { "features": { "new_crafts": "bool", "trade": "bool" } } },
    "spot": { "item": "spot {guid:#06X}", "file": "landblock/{cell >> 16:04X}.toml", "key": ["guid"],
              "fields": { "guid": "hex", "cell": "hex", "class": "int", "link": "int", "at": "list" } },
    "thing": { "item": "thing {id}", "file": "thing/{id:03}.toml", "key": ["id"],
               "fields": { "id": "int", "name": "text", "price": "float", "like": "int" },
               "maps": { "int": { "key": { "property": "int" }, "value": "int" },
                         "skill": { "key": "text", "fields": { "sac": "int", "level": "int" } } },
               "lists": { "wares": { "fields": { "class": "int" } },
                          "does": { "fields": { "stat": "int", "to": "int" } } } }
  },
  "rules": { "profiles": {
    "old": { "features": { "new_crafts": false, "trade": true } },
    "new": { "features": { "new_crafts": true, "trade": false } }
  } },
  "properties": { "int": { "1": "a", "2": "b", "3": "c" } },
  "enums": { "Craft": { "0": "Undef", "1": "OldCraft", "2": "NewCraft" } },
  "words": { "Craft": { "1": "Smithing" } },
  "exists": { "Craft": { "1": { "without": "new_crafts" }, "2": { "with": "new_crafts" } } },
  "meanings": {
    "spot": [
      { "path": "cell", "names": ["landblock {value >> 16:04X}"] },
      { "path": "class", "names": ["thing {value}"], "gives": true, "refused": true },
      { "path": "link", "names": ["spot {value:#06X}"], "gives": true, "alike": "{cell >> 16:04X}" }
    ],
    "thing": [
      { "path": "wares[].class", "names": ["spot {value:#06X}", "thing {value}"], "gives": true,
        "when": [{ "row": "int.c", "is": [1] }] },
      { "path": "wares[].class", "names": ["thing {value}"], "gives": true, "refused": true },
      { "path": "int.a", "enum": "Craft" },
      { "path": "int.b", "names": ["thing {value}"], "gives": true, "loose": true,
        "when": [{ "rule": "features.trade", "is": [true] }] },
      { "path": "like", "names": ["thing {value}"] },
      { "path": "does[].stat", "property": "int" },
      { "path": "does[].to", "value_of": "int", "in": "stat" }
    ]
  },
  "titles": { "thing": ["{name}"], "spot": ["{class:title} in {cell >> 16:04X}"] },
  "given": { "thing": [], "spot": [{ "field": "class", "is": [2] }] },
  "bodies": { "thing": "int.b" },
  "needs": { "thing": [
    { "field": "int.c", "is": [1, 2], "when": [{ "field": "int.a", "is": [1] }],
      "unless": { "int.b": [0] },
      "says": ["can't be sold until its {field} is set", "can't be sold until their {field} is set"] },
    { "table": "int", "when": [{ "field": "like", "is": [3] }],
      "says": ["breaks until it has numbers", "break until they have numbers"] }
  ] },
  "made": { "thing {value}": [3] },
  "echoes": { "thing": [{ "field": "name", "of": "like", "apart": ["Name"],
                          "when": [{ "field": "int.c", "is": [2] }] }] },
  "stands": { "spot": { "cell": "cell", "at": "at", "what": "class",
                        "unless": [{ "field": "int.a", "is": [2] }] } }
}"#;

/// Things that name a mix by its number: a world may have one of its own, and the server has some.
const MIXES: &str = r#"{
  "rows": {
    "thing": { "item": "thing {id}", "file": "thing/{id:03}.toml", "key": ["id"],
               "fields": { "id": "int", "mix": "int" } },
    "mix": { "item": "mix {id}", "file": "mix/{id:03}.toml", "key": ["id"],
             "fields": { "id": "int", "name": "text" } }
  },
  "enums": { "Mixes": { "0": "0", "1": "1", "2": "2" } },
  "words": { "Mixes": { "0": "nothing", "1": "apples", "2": "60% pears, 40% plums" } },
  "meanings": { "thing": [
    { "path": "mix", "names": ["mix {value}"], "gives": true, "loose": true, "own": "Mixes" }
  ] },
  "titles": { "mix": ["{name}"], "thing": ["Thing {id}"] }
}"#;

#[test]
fn what_the_server_has_of_its_own_is_said_where_the_world_has_no_such_item() {
    let own = "[[mix]]\nid = 2\nname = \"The world's own\"\n";
    let things: String = (0..=3)
        .map(|n| format!("[[thing]]\nid = {}\nmix = {n}\n", n + 1))
        .collect();
    let s = Scratch::new("own-mixes");
    s.put("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
    s.put("base/rows.toml", &things);
    let patch = "id = \"2000-01-one\"\ntitle = \"One\"\ndate = \"2000-01-10\"\nafter = \"\"\n\
                 packs = [\"own\"]\n";
    s.put("patches/2000-01-one/patch.toml", patch);
    let pack = "name = \"one-own\"\nformat_version = 1\n";
    s.put("patches/2000-01-one/packs/own/pack.toml", pack);
    s.put("patches/2000-01-one/packs/own/rows.toml", own);
    let world =
        "format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = [\"2000-01-one\"]\n";
    s.put("world.toml", world);
    let annals_of = |s: &Scratch| {
        let schema = Schema::of_text(MIXES).unwrap();
        let lineage = lineage(&s.path().join("world.toml")).unwrap();
        let annals = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
        assert!(annals.problems.is_empty(), "{:?}", annals.problems);
        annals
    };
    let annals = annals_of(&s);
    let words = Words::of(&annals);
    let kind = annals.schema.kind("thing").unwrap();
    let said = |mix: i64, at: usize| {
        let spot = Spot::whole(kind, "mix");
        words.value(&annals, spot, Val::Int(mix), &|_| None, at)
    };
    let text = |mix, at| said(mix, at).map(|w| (w.text, w.item.is_some()));
    assert_eq!(text(1, 0), Some(("apples".to_owned(), false)));
    // A world's own mix stands in the place of the server's.
    assert_eq!(text(2, 1), Some(("The world's own".to_owned(), true)));
    // A number neither has says no more than itself.
    assert_eq!(text(3, 1), Some(("3".to_owned(), false)));
    // It is found by its words.
    let meaning = &annals.schema.meaning;
    assert_eq!(meaning.number(kind, "mix", "Apples"), Some(1));
    // In a world with mixes of its own what is named is a thing, and in one without it a word.
    let is_word = |annals: &Annals| {
        let words = Words::of(annals);
        matches!(
            words.sort(annals, Spot::whole(kind, "mix"), &|_| None),
            Sort::Word(_)
        )
    };
    assert!(!is_word(&annals));
    s.put(
        "patches/2000-01-one/packs/own/rows.toml",
        "[[thing]]\nid = 9\n",
    );
    assert!(is_word(&annals_of(&s)));
}

const SYSTEMS: [&str; 2] = ["new_crafts", "trade"];

/// Every item a toy world or a change of one can name.
fn items() -> Vec<String> {
    let own = (1..=7).map(|n| format!("thing {n}"));
    let own = own.chain((1..=5).map(|n| format!("spot {n:#06X}")));
    own.chain(["rules".to_owned()]).collect()
}

/// `n` of the kind `kind`, as rows name it.
fn called(kind: &str, n: i64) -> String {
    match kind {
        "spot" => format!("spot {n:#06X}"),
        _ => format!("{kind} {n}"),
    }
}

/// More said in the rows of the files under `dir`, after the first line of each. The files are
/// taken in the order of their names: a seed is the same world on every machine.
fn say_more(c: &mut Chance, dir: &Path) {
    let there = std::fs::read_dir(dir).unwrap();
    let mut there: Vec<_> = there.map(|e| e.unwrap().path()).collect();
    there.sort();
    for path in there {
        if path.is_dir() {
            say_more(c, &path);
        } else if path.ends_with("rows.toml") {
            let mut out = String::new();
            for line in std::fs::read_to_string(&path).unwrap().lines() {
                writeln!(out, "{line}").unwrap();
                let more: &[&str] = match line {
                    "[[spot]]" => &["link", "at"],
                    "[[thing]]" => &["like", "does"],
                    _ => &[],
                };
                for f in more {
                    if c.once_in(2) {
                        writeln!(out, "{f} = {}", some(c, f)).unwrap();
                    }
                }
            }
            if c.once_in(6) {
                let system = SYSTEMS[c.below(2)];
                let on = c.once_in(2);
                writeln!(out, "[[rules]]\nfeatures = {{ {system} = {on} }}").unwrap();
            }
            std::fs::write(&path, out).unwrap();
        }
    }
}

/// A value the field `field` may have.
fn some(c: &mut Chance, field: &str) -> Value {
    let table = |all: &[(&str, i64)]| {
        let all = all.iter().map(|(k, v)| ((*k).to_owned(), (*v).into()));
        Value::Table(all.collect())
    };
    let mut below = |n: usize| i64::try_from(c.below(n)).unwrap();
    match field {
        "at" => {
            let x = [0.0, 0.2, 0.4][usize::try_from(below(3)).unwrap()];
            Value::Array(vec![x.into(), 0.5.into(), 0.0.into()])
        }
        "cell" => ((below(2) + 1) << 16 | below(2)).into(),
        "name" => format!("name {}", below(3)).into(),
        "wares" => {
            let all =
                (0..below(4)).map(|_| [0, 1, 2, 4, 5, 7, 9][usize::try_from(below(7)).unwrap()]);
            let all: Vec<i64> = all.collect();
            Value::Array(all.into_iter().map(|n| table(&[("class", n)])).collect())
        }
        "does" => {
            let all: Vec<(i64, i64)> = (0..=below(2)).map(|_| (below(5), below(4))).collect();
            let all = all
                .iter()
                .map(|(stat, to)| table(&[("stat", *stat), ("to", *to)]));
            Value::Array(all.collect())
        }
        "link" => below(6).into(),
        "like" => below(8).into(),
        "features.new_crafts" | "features.trade" => (below(2) == 1).into(),
        _ => below(3).into(),
    }
}

/// The game's systems a world's patches turn on and off, as they were written.
#[derive(Debug, Default)]
pub struct Switches {
    eras: Vec<(usize, &'static str)>,
    of: Vec<(usize, &'static str, bool)>,
}

impl Switches {
    /// Whether `system` is on in the month at `at`, when the world itself doesn't say.
    pub fn on(&self, system: &str, at: usize) -> bool {
        let era = |at: usize| {
            let era = self.eras.iter().rev().find(|e| e.0 <= at);
            era.is_some_and(|e| (e.1 == "new") == (system == "new_crafts"))
        };
        let mut said = self.of.iter().filter(|s| s.1 == system).peekable();
        if said.peek().is_none() {
            return era(at);
        }
        // A system a patch names is what the patches make of it.
        let last = said.rfind(|s| s.0 <= at);
        last.map_or_else(|| era(0), |s| s.2)
    }
}

/// A world by chance, of which its rows say more than the toy's own do.
pub fn made(seed: u64, s: &Scratch) -> (Annals, Switches) {
    const LAYERS: usize = 6;
    toy::world(seed, LAYERS, s);
    let mut c = Chance::new(seed ^ 0x55AA);
    say_more(&mut c, s.path());
    let mut switches = Switches::default();
    let file = s.path().join("world.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    if !c.once_in(4) {
        std::fs::write(&file, format!("era = \"old\"\n{text}")).unwrap();
        switches.eras.push((0, "old"));
    }
    for n in 1..=LAYERS {
        let mut said = String::new();
        for system in SYSTEMS {
            if c.once_in(5) {
                let on = c.once_in(2);
                let how = if on { "on" } else { "off" };
                writeln!(said, "features_{how} = [\"{system}\"]").unwrap();
                switches.of.push((n, system, on));
                break;
            }
        }
        if c.once_in(6) {
            let era = ["old", "new"][c.below(2)];
            writeln!(said, "era = \"{era}\"").unwrap();
            switches.eras.push((n, era));
        }
        if !said.is_empty() {
            s.put(&format!("patches/2001-{n:02}-patch/features.toml"), &said);
        }
    }
    let schema = Schema::of_text(SCHEMA).unwrap();
    let lineage = lyceum_annals::repository::lineage(&file).unwrap();
    let known = |l: &LayerDef| Ok(s.path().join("known").join(&l.id));
    let a = Annals::open(&lineage, schema, None, &known).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    (a, switches)
}

/// A row as it reads in a month.
type Fields = BTreeMap<String, Value>;

fn number(row: &Fields, field: &str) -> i64 {
    row.get(field).and_then(Value::as_integer).unwrap_or(0)
}

/// The entries of the list `field`, each with the number each of its names has.
fn entries(row: &Fields, field: &str) -> Vec<BTreeMap<String, i64>> {
    let all = row.get(field).and_then(Value::as_array);
    let entry = |e: &Value| {
        let e = e.as_table().unwrap().iter();
        e.map(|(k, v)| (k.clone(), v.as_integer().unwrap()))
            .collect()
    };
    all.into_iter().flatten().map(entry).collect()
}

/// Something a row names.
#[derive(Clone, Debug)]
struct Says {
    field: &'static str,
    path: String,
    /// It is the first of these the world has.
    names: Vec<String>,
    gives: bool,
    needed: bool,
}

/// Something wrong: of an item, in a field or none, and what.
type Key = (String, String, String);

/// A world read whole, one month after another.
struct Whole<'a> {
    months: Vec<BTreeMap<String, Fields>>,
    switches: &'a Switches,
}

impl<'a> Whole<'a> {
    fn of(read: &impl Read, switches: &'a Switches) -> Self {
        let read_all = |at: usize| {
            let there = |name: String| {
                let kind = read.annals().schema.kind(name.split(' ').next()?)?;
                let s = read.state(read.find_item(kind, &name)?, at);
                let fields = s.fields.iter().map(|f| {
                    let v = read.value(f.value).to_toml();
                    (read.name(f.name).to_owned(), v)
                });
                s.present.then(|| (name, fields.collect()))
            };
            items().into_iter().filter_map(there).collect()
        };
        Self {
            months: (0..read.annals().layers.len()).map(read_all).collect(),
            switches,
        }
    }

    fn on(&self, system: &str, at: usize) -> bool {
        let own = self.months[at].get("rules");
        let own = own.and_then(|r| r.get(&format!("features.{system}"))?.as_bool());
        own.unwrap_or_else(|| self.switches.on(system, at))
    }

    fn there(&self, item: &str, at: usize) -> bool {
        self.months[at].contains_key(item)
    }

    /// What `item` names in the month at `at`.
    fn says(&self, item: &str, at: usize) -> Vec<Says> {
        let mut out = Vec::new();
        let Some(row) = self.months[at].get(item) else {
            return out;
        };
        let mut say = |field, path: String, names: Vec<String>, gives, needed| {
            out.push(Says {
                field,
                path,
                names,
                gives,
                needed,
            });
        };
        let whole = |field: &'static str| (field, field.to_owned());
        if item.starts_with("spot") {
            if row.contains_key("cell") {
                let (field, path) = whole("cell");
                let block = format!("landblock {:04X}", number(row, "cell") >> 16);
                say(field, path, vec![block], false, false);
            }
            for (f, kind) in [("class", "thing"), ("link", "spot")] {
                if number(row, f) != 0 {
                    say(
                        f,
                        f.to_owned(),
                        vec![called(kind, number(row, f))],
                        true,
                        true,
                    );
                }
            }
        } else if item.starts_with("thing") {
            for (i, e) in entries(row, "wares").iter().enumerate() {
                let n = e["class"];
                let mut names = vec![called("thing", n)];
                if number(row, "int.c") == 1 {
                    names.insert(0, called("spot", n));
                }
                if n != 0 {
                    say("wares", format!("wares[{i}].class"), names, true, true);
                }
            }
            let trade = self.on("trade", at);
            if trade && number(row, "int.b") != 0 {
                let (field, path) = whole("int.b");
                say(
                    field,
                    path,
                    vec![called("thing", number(row, "int.b"))],
                    true,
                    false,
                );
            }
            for (i, e) in entries(row, "does").iter().enumerate() {
                if trade && e["stat"] == 2 && e["to"] != 0 {
                    let names = vec![called("thing", e["to"])];
                    say("does", format!("does[{i}].to"), names, true, false);
                }
            }
            if number(row, "like") != 0 {
                let (field, path) = whole("like");
                say(
                    field,
                    path,
                    vec![called("thing", number(row, "like"))],
                    false,
                    true,
                );
            }
        }
        out
    }

    /// The one of `names` a value says in the month at `at`, and whether the world has it.
    fn which<'n>(&self, names: &'n [String], at: usize) -> (&'n str, bool) {
        let has = names.iter().find(|n| self.there(n, at));
        has.map_or((&names[0], false), |n| (n, true))
    }

    /// The things named in the month at `at` that are had from `item`.
    fn gives(&self, item: &str, at: usize) -> BTreeSet<String> {
        let all = self.says(item, at);
        let gives = all
            .iter()
            .filter(|s| s.gives)
            .map(|s| self.which(&s.names, at));
        let there = gives.filter(|(n, there)| *there && *n != item);
        there.map(|(n, _)| n.to_owned()).collect()
    }

    /// `item` as it is in the month at `at`, or next is, or last was.
    fn known(&self, item: &str, at: usize) -> Option<&Fields> {
        let has = |m: &usize| self.there(item, *m);
        let next = (at..self.months.len()).find(has);
        let m = next.or_else(|| (0..at).rev().find(has))?;
        self.months[m].get(item)
    }

    /// What a person calls `item` in the month at `at`.
    fn title(&self, item: &str, at: usize) -> String {
        let Some(row) = self.known(item, at) else {
            return item.to_owned();
        };
        if let Some(name) = row.get("name").and_then(Value::as_str) {
            return name.to_owned();
        }
        if number(row, "class") != 0 && row.contains_key("cell") {
            let thing = self.title(&called("thing", number(row, "class")), at);
            return format!("{thing} in {:04X}", number(row, "cell") >> 16);
        }
        item.to_owned()
    }

    /// The crafts `item` says, each with its field and the way to it.
    fn crafts(&self, item: &str, at: usize) -> Vec<(&'static str, String, i64)> {
        let Some(row) = self.months[at].get(item) else {
            return Vec::new();
        };
        let own = row.contains_key("int.a");
        let own = own.then(|| ("int.a", "int.a".to_owned(), number(row, "int.a")));
        let does = entries(row, "does");
        let does = does.iter().enumerate().filter(|(_, e)| e["stat"] == 1);
        let does = does.map(|(i, e)| ("does", format!("does[{i}].to"), e["to"]));
        own.into_iter().chain(does).collect()
    }

    /// Whether two spots are one too many in the month at `at`.
    fn twice(&self, a: &str, b: &str, at: usize) -> bool {
        let (Some(x), Some(y)) = (self.months[at].get(a), self.months[at].get(b)) else {
            return false;
        };
        let thing = |row: &Fields| called("thing", number(row, "class"));
        let shares = |row: &Fields| {
            let t = self.known(&thing(row), at);
            t.is_some_and(|t| number(t, "int.a") == 2)
        };
        let point = |row: &Fields| {
            let p = row.get("at")?.as_array()?.iter();
            Some(p.map(|v| v.as_float().unwrap()).collect::<Vec<f64>>())
        };
        let near = match (point(x), point(y)) {
            (Some(p), Some(q)) => (p[0] - q[0]).abs() <= 0.25,
            (p, q) => p == q,
        };
        let (m, n) = (number(x, "class"), number(y, "class"));
        near && number(x, "cell") == number(y, "cell")
            && (m != 0 && n != 0)
            && (m == n || self.title(&thing(x), at) == self.title(&thing(y), at))
            && !shares(x)
            && !shares(y)
    }

    /// Everything wrong in the month at `at`, each with the ways to it.
    fn wrong(&self, at: usize) -> BTreeMap<Key, BTreeSet<String>> {
        let mut out: BTreeMap<Key, BTreeSet<String>> = BTreeMap::new();
        let mut add = |item: &str, field: &str, what: String, path: String| {
            let key = (item.to_owned(), field.to_owned(), what);
            out.entry(key).or_default().insert(path);
        };
        let given: BTreeSet<String> = items().iter().flat_map(|i| self.gives(i, at)).collect();
        for (item, row) in &self.months[at] {
            for s in self.says(item, at) {
                let (name, there) = self.which(&s.names, at);
                if s.needed && !there {
                    add(item, s.field, format!("no {name}"), s.path.clone());
                }
                let block = |i: &str| number(&self.months[at][i], "cell") >> 16;
                if s.field == "link" && there && block(name) != block(item) {
                    add(item, s.field, format!("apart {name}"), s.path);
                }
            }
            for (field, path, craft) in self.crafts(item, at) {
                let new = self.on("new_crafts", at);
                if (craft == 1 && new) || (craft == 2 && !new) {
                    add(item, field, format!("Craft {craft}"), path);
                }
            }
            let like = called("thing", number(row, "like"));
            if number(row, "int.c") == 2 && self.there(&like, at) {
                if let Some(name) = row.get("name").and_then(Value::as_str) {
                    let apart = |t: &str| t.replace("name", "").replace(' ', "");
                    if apart(name) != apart(&self.title(&like, at)) {
                        add(item, "name", format!("misnamed {like}"), "name".to_owned());
                    }
                }
            }
            for other in self.months[at].keys().filter(|o| *o != item) {
                if self.twice(item, other, at) {
                    add(item, "", format!("twice {other}"), String::new());
                }
            }
            if item.starts_with("thing ") && number(row, "int.b") == 0 {
                add(item, "int.b", "modelless".to_owned(), "int.b".to_owned());
            }
            // Only a 0 that is written spares it.
            let spared = row.contains_key("int.b") && number(row, "int.b") == 0;
            let lacks = !spared && ![1, 2].contains(&number(row, "int.c"));
            if number(row, "int.a") == 1 && lacks {
                add(item, "int.c", "lacks 0".to_owned(), "int.c".to_owned());
            }
            if number(row, "like") == 3 && !row.keys().any(|f| f.starts_with("int.")) {
                add(item, "", "lacks 1".to_owned(), "int".to_owned());
            }
            let must = match item.split(' ').next().unwrap() {
                "thing" => item != "thing 3",
                "spot" => number(row, "class") == 2,
                _ => false,
            };
            if must && !given.contains(item) {
                add(item, "", "ungiven".to_owned(), String::new());
            }
        }
        out
    }

    /// Everything ever wrong, with the ways to it in each month it is.
    fn faults(&self) -> BTreeMap<Key, BTreeMap<usize, BTreeSet<String>>> {
        let mut out: BTreeMap<Key, BTreeMap<usize, BTreeSet<String>>> = BTreeMap::new();
        for at in 0..self.months.len() {
            for (key, paths) in self.wrong(at) {
                out.entry(key).or_default().insert(at, paths);
            }
        }
        out
    }
}

/// The months of `m`, one by one.
fn months(m: &Months) -> BTreeSet<usize> {
    let runs = m.runs().flat_map(|(from, until)| from..until);
    runs.map(usize::from).collect()
}

/// `f`, as [`Whole`] has it.
fn key(read: &impl Read, f: &Fault) -> Key {
    let what = match &f.wrong {
        Wrong::NotThere { name, .. } => format!("no {name}"),
        Wrong::NotInGame { of, value } => format!("{of} {value}"),
        Wrong::Apart { to } => format!("apart {}", read.item_name(*to)),
        Wrong::Misnamed { of } => format!("misnamed {}", read.item_name(*of)),
        Wrong::Twice { with } => format!("twice {}", read.item_name(*with)),
        Wrong::NotInFiles { record, .. } => format!("{record:?}"),
        Wrong::Ungiven => "ungiven".to_owned(),
        Wrong::NoModel => "modelless".to_owned(),
        Wrong::Unfinished { need } => format!("lacks {need}"),
    };
    let field = f.field.map_or("", |n| read.name(n));
    (read.item_name(f.item).to_owned(), field.to_owned(), what)
}

/// What names what in `read` and what things are called, looked up and by hand.
fn alike(read: &impl Read, refs: &Refs, words: &Words, whole: &Whole<'_>, said: &str) {
    let find = |name: &str| {
        let kind = read.annals().schema.kind(name.split(' ').next()?)?;
        read.find_item(kind, name)
    };
    for (at, text) in (0..whole.months.len()).zip(["name 1", "2", " 0002", "thing", "NAME 0 in"]) {
        found(read, words, whole, at, text, said);
    }
    let mut names: Vec<String> = items();
    // And names no item has.
    let more = [
        "thing 9",
        "spot 0x0007",
        "spot 0x0009",
        "landblock 0001",
        "landblock 0002",
    ];
    names.extend(more.map(str::to_owned));
    for at in 0..whole.months.len() {
        // By name, the fields of the items that say it, and whether it is had from there.
        let mut uses: BTreeMap<&str, BTreeMap<(String, &str), bool>> = BTreeMap::new();
        let all: Vec<(String, Vec<Says>)> = items()
            .into_iter()
            .map(|i| (i.clone(), whole.says(&i, at)))
            .collect();
        for (by, says) in &all {
            for s in says {
                let of = uses.entry(whole.which(&s.names, at).0).or_default();
                *of.entry((by.clone(), s.field)).or_default() |= s.gives;
            }
            let Some(item) = find(by) else { continue };
            assert_eq!(
                words.title(read, item, at),
                whole.title(by, at),
                "{said}: {by} at {at}"
            );
            let mut own = refs.names(read, words, item, at);
            own.sort_by(|a, b| a.path.cmp(&b.path));
            let mut hand = says.clone();
            hand.sort_by(|a, b| a.path.cmp(&b.path));
            assert_eq!(
                own.len(),
                hand.len(),
                "{said}: {by} at {at}: {own:?}, {hand:?}"
            );
            for (n, h) in own.iter().zip(&hand) {
                let (name, there) = whole.which(&h.names, at);
                let title = whole.title(name, at);
                assert_eq!(
                    (
                        read.name(n.field),
                        &*n.path,
                        &*n.name,
                        n.there,
                        n.needed,
                        n.gives,
                        &*n.title
                    ),
                    (h.field, &*h.path, name, there, h.needed, h.gives, &*title),
                    "{said}: {by} at {at}"
                );
                assert_eq!(n.item, find(name), "{said}: {name} at {at}");
            }
        }
        for name in &names {
            let hand = uses.remove(name.as_str()).unwrap_or_default();
            let found = refs.uses_of(read, name, at);
            if let Some(item) = find(name) {
                assert_eq!(refs.uses(read, item, at), found, "{said}: {name} at {at}");
                assert_eq!(
                    refs.there(item).has(at),
                    whole.there(name, at),
                    "{said}: {name} at {at}"
                );
            }
            for u in &found {
                let by = read.item_name(u.item);
                let of = whole.says(by, at);
                let of = of.iter().filter(|s| s.field == read.name(u.field));
                let of = of.filter(|s| whole.which(&s.names, at).0 == name);
                let ways: Vec<String> = of.map(|s| s.path.clone()).collect();
                assert_eq!(
                    refs.ways(read, u, name, at),
                    ways,
                    "{said}: {name} at {at} by {by}"
                );
            }
            let found: BTreeMap<(String, &str), bool> = found
                .iter()
                .map(|u| {
                    (
                        (read.item_name(u.item).to_owned(), read.name(u.field)),
                        u.gives,
                    )
                })
                .collect();
            assert_eq!(found, hand, "{said}: {name} at {at}");
        }
        assert!(uses.is_empty(), "{said}: {uses:?} at {at}");
        // What says a craft, in whatever field.
        for craft in 0..3 {
            let found = refs.saying(read, "Craft", craft, at);
            let found: Vec<(&str, &str)> = found
                .iter()
                .map(|u| (read.item_name(u.item), read.name(u.field)))
                .collect();
            let hand: BTreeSet<(String, &str)> = items()
                .iter()
                .flat_map(|i| whole.crafts(i, at).into_iter().map(|c| (i.clone(), c)))
                .filter(|(_, c)| c.2 == craft)
                .map(|(i, c)| (i, c.0))
                .collect();
            let hand: Vec<(&str, &str)> = hand.iter().map(|(i, f)| (i.as_str(), *f)).collect();
            let mut sorted = found.clone();
            sorted.sort_unstable();
            assert_eq!(sorted, hand, "{said}: craft {craft} at {at}");
        }
    }
}

/// The things a person may mean by `text`, found and by hand.
fn found(read: &impl Read, words: &Words, whole: &Whole<'_>, at: usize, text: &str, said: &str) {
    let sought = text.trim().to_lowercase();
    let number = i64::from_str_radix(&sought, 16).ok();
    for kinds in [&["thing"][..], &["spot"], &["thing", "spot"]] {
        let places = kinds.iter().map(|k| read.annals().schema.kind(k).unwrap());
        let places: Vec<u8> = places.collect();
        let mut hand = Vec::new();
        let ever = |name: &&String| (0..whole.months.len()).any(|m| whole.there(name, m));
        let own = |name: &&String| kinds.iter().any(|k| name.starts_with(k));
        for name in items().iter().filter(own).filter(ever) {
            let item = places
                .iter()
                .find_map(|p| read.find_item(*p, name))
                .unwrap();
            let is = |n: i64| kinds.iter().any(|k| called(k, n) == *name);
            let title = whole.title(name, at).to_lowercase();
            let words: Vec<&str> = title.split(' ').collect();
            let mut ends = (0..words.len()).map(|n| words[n..].join(" "));
            let rank = if number.is_some_and(is) {
                0
            } else if title == sought {
                1
            } else if title.starts_with(&sought) {
                2
            } else if ends.any(|e| e.starts_with(&sought)) {
                3
            } else if title.contains(&sought) {
                4
            } else {
                continue;
            };
            // What the month hasn't got comes after all it has, but for the one of that number.
            let away = rank > 0 && !whole.there(name, at);
            hand.push((away, rank, title.len(), item));
        }
        hand.sort_unstable();
        let hand: Vec<ItemId> = hand.into_iter().map(|h| h.3).collect();
        let found = words.find(read, &places, text, at, usize::MAX);
        assert_eq!(found, hand, "{said}: {kinds:?} {text:?} at {at}");
        let one = words.find(read, &places, text, at, 1);
        assert_eq!(one.as_slice(), &hand[..hand.len().min(1)]);
    }
}

/// `faults`, one of each, against those by hand, `hand` and in which months.
fn same_faults(
    read: &impl Read,
    faults: &[Fault],
    hand: &BTreeMap<Key, BTreeSet<usize>>,
    ways: &BTreeMap<Key, BTreeMap<usize, BTreeSet<String>>>,
    said: &str,
) {
    let mut found = BTreeMap::new();
    for f in faults {
        let key = key(read, f);
        let first = usize::from(f.months.first().unwrap());
        assert!(
            ways[&key][&first].contains(&f.path),
            "{said}: {key:?} {:?}",
            f.path
        );
        let twice = found.insert(key, months(&f.months));
        assert_eq!(twice, None, "{said}: {f:?}");
    }
    assert_eq!(&found, hand, "{said}");
}

/// The things a question asked in words finds, and by hand.
fn asked(view: &View<'_>, whole: &Whole<'_>, seen: &mut Seen, said: &str) {
    type Is<'a> = Box<dyn Fn(&str, &Fields) -> bool + 'a>;
    for (at, month) in whole.months.iter().enumerate() {
        // The title of what one of `names` says.
        let title = |names: &[String]| {
            let ever = |n: &&String| whole.known(n, at).is_some();
            let (name, there) = whole.which(names, at);
            let name = if there {
                Some(name)
            } else {
                names.iter().find(ever).map(String::as_str)
            };
            name.map(|n| whole.title(n, at))
        };
        let craft = |row: &Fields, is: &[i64]| {
            row.contains_key("int.a") && is.contains(&number(row, "int.a"))
        };
        let says = |item: &str, field: &str, is: &str| {
            let all = whole.says(item, at);
            let mut own = all.iter().filter(|s| s.field == field);
            own.any(|s| title(&s.names).as_deref() == Some(is))
        };
        let uses = |item: &str, name: &str| {
            let all = whole.says(item, at);
            all.iter().any(|s| whole.which(&s.names, at).0 == name)
        };
        let asks: [(&str, Is<'_>); 12] = [
            ("A = smithing", Box::new(|_, r| craft(r, &[1]))),
            ("a = New Craft, UNDEF", Box::new(|_, r| craft(r, &[0, 2]))),
            ("a != newcraft", Box::new(|_, r| craft(r, &[0, 1]))),
            ("a ~ craft", Box::new(|_, r| craft(r, &[2]))),
            (
                "does.to = smithing",
                Box::new(|i, _| {
                    let all = whole.crafts(i, at);
                    all.iter().any(|(f, _, c)| *f == "does" && *c == 1)
                }),
            ),
            (
                "kind:spots class = \"Name 1\"",
                Box::new(|i, _| i.starts_with("spot") && says(i, "class", "name 1")),
            ),
            (
                "wares.class = \"name 1\"",
                Box::new(|i, _| says(i, "wares", "name 1")),
            ),
            ("uses:\"thing 2\"", Box::new(|i, _| uses(i, "thing 2"))),
            (
                "uses:\"name 1\"",
                Box::new(|i, _| {
                    let of = |n: &&String| whole.there(n, at) && whole.title(n, at) == "name 1";
                    items().iter().filter(of).any(|n| uses(i, n))
                }),
            ),
            (
                "uses:\"craft smithing\"",
                Box::new(|i, _| whole.crafts(i, at).iter().any(|c| c.2 == 1)),
            ),
            (
                "in:0001",
                Box::new(|i, r| i.starts_with("spot") && number(r, "cell") >> 16 == 1),
            ),
            (
                "-says:\"AME 1\" kind:thing",
                Box::new(|i, r| {
                    let name = r.get("name").and_then(Value::as_str);
                    i.starts_with("thing") && name != Some("name 1")
                }),
            ),
        ];
        for (question, is) in &asks {
            let ask = Ask::read(question, &view.annals.schema).unwrap();
            let found: BTreeSet<String> = ask
                .find(view, at)
                .iter()
                .map(|i| view.item_name(*i).to_owned())
                .collect();
            let hand: BTreeSet<String> = month
                .iter()
                .filter(|(i, r)| is(i, r))
                .map(|(i, _)| i.clone())
                .collect();
            assert_eq!(found, hand, "{said}, {at}: {question}");
            *seen.entry((*question).to_owned()).or_default() += hand.len();
        }
    }
}

/// How often each thing that can be wrong was seen, and what became of it.
type Seen = BTreeMap<String, usize>;

/// What a change is found to make wrong, against every item of both worlds read by hand.
fn same_check(
    view: &View<'_>,
    refs: &Refs,
    words: &Words,
    (was, now): (&Whole<'_>, &Whole<'_>),
    seen: &mut Seen,
    said: &str,
) {
    let touched = view.draft.items();
    let Checked { new, mended } = refs.check(view, words, &touched);
    let touched: BTreeSet<&str> = touched.iter().map(|i| view.item_name(*i)).collect();
    let (before, after) = (was.faults(), now.faults());
    let less = |a: &BTreeMap<Key, BTreeMap<usize, BTreeSet<String>>>,
                b: &BTreeMap<Key, BTreeMap<usize, BTreeSet<String>>>| {
        let mut out: BTreeMap<Key, BTreeSet<usize>> = BTreeMap::new();
        for (key, at) in a {
            let had = b.get(key);
            let left = at
                .keys()
                .filter(|m| !had.is_some_and(|h| h.contains_key(m)));
            let left: BTreeSet<usize> = left.copied().collect();
            if !left.is_empty() {
                out.insert(key.clone(), left);
            }
        }
        out
    };
    // Of two on one spot, one says so: whichever, here the first.
    let once = |faults: &mut Vec<Fault>| {
        for f in faults {
            if let Wrong::Twice { with } = f.wrong {
                if view.item_name(with) < view.item_name(f.item) {
                    (f.item, f.wrong) = (with, Wrong::Twice { with: f.item });
                }
            }
        }
    };
    let first = |(item, _, what): &Key| {
        let with = what.strip_prefix("twice ");
        with.is_none_or(|with| item.as_str() < with)
    };
    // One that loses what gave it lost nothing when each that did gives another of its name.
    let lost = |x: &str| {
        items().iter().any(|g| {
            let all = 0..now.months.len();
            let gave = all.clone().filter(|m| was.gives(g, *m).contains(x));
            let left: Vec<usize> = gave.filter(|m| !now.gives(g, *m).contains(x)).collect();
            let Some(from) = left.first() else {
                return false;
            };
            let kind = x.split(' ').next();
            let stead = |y: &String| {
                y != x && y.split(' ').next() == kind && now.title(y, *from) == now.title(x, *from)
            };
            left.iter().any(|m| !now.gives(g, *m).iter().any(stead))
        })
    };
    let mut hand = less(&after, &before);
    hand.retain(|k, _| first(k) && (k.2 != "ungiven" || touched.contains(&*k.0) || lost(&k.0)));
    let mut healed = less(&before, &after);
    healed.retain(|k, _| first(k));
    for (faults, hand, ways, how) in [
        (new, hand, &after, "new"),
        (mended, healed, &before, "mended"),
    ] {
        let mut faults = faults;
        for f in &faults {
            // It says so in words.
            let text = f.say(view, refs, words);
            assert!(text.len() > 10 && !text.contains("  "), "{said}: {text:?}");
        }
        once(&mut faults);
        for key in hand.keys() {
            let what = key.2.split(' ').next().unwrap();
            *seen.entry(format!("{how} {what}")).or_default() += 1;
            if !touched.contains(&*key.0) {
                *seen.entry(format!("{how} {what}, elsewhere")).or_default() += 1;
            }
        }
        same_faults(view, &faults, &hand, ways, &format!("{said}, {how}"));
    }
}

/// One edit by chance, often of one of the things that stand somewhere: the first two.
fn edit(c: &mut Chance, a: &Annals, d: &mut Draft) {
    let all = items();
    let of = if c.once_in(3) { 2 } else { all.len() };
    let name = &all[c.below(of)];
    let item = d.item(a, name).unwrap();
    let at = c.below(a.layers.len());
    let hand = Hand::default();
    // What the world's files forbid is refused, and is nothing to these tests.
    match c.below(7) {
        0..=3 => {
            let n = name.rsplit([' ', 'x']).next().unwrap();
            let n = i64::from_str_radix(n, 16).unwrap_or(0);
            let (keys, fields): (&[&str], &[&str]) = match name.split(' ').next().unwrap() {
                "thing" => (
                    &["id"],
                    &["name", "wares", "int.a", "int.b", "int.c", "like", "does"],
                ),
                "spot" => (&["guid"], &["class", "link", "at", "cell"]),
                _ => (&[], &["features.new_crafts", "features.trade"]),
            };
            let mut want: Vec<(&str, Option<Value>)> =
                keys.iter().map(|k| (*k, Some(n.into()))).collect();
            for f in fields {
                if *f == "cell" || c.once_in(2) {
                    let v = some(c, f);
                    want.push((f, (*f == "cell" || !c.once_in(5)).then_some(v)));
                }
            }
            let _ = d.set(a, item, at, &want, hand);
        }
        4 => {
            let _ = d.remove(a, item, at, hand);
        }
        5 => d.forget(a, item, at),
        _ => {
            let _ = d.bring(a, item, at, hand);
        }
    }
}

#[test]
fn a_question_in_words_finds_what_reading_every_row_does() {
    let mut seen = Seen::new();
    for seed in 1..=60 {
        let s = Scratch::new("asked");
        let (a, switches) = made(seed, &s);
        let mut c = Chance::new(seed ^ 0x3C3C);
        let mut draft = Draft::default();
        for n in 0..3 {
            let view = View {
                annals: &a,
                draft: &draft,
            };
            let whole = Whole::of(&view, &switches);
            asked(
                &view,
                &whole,
                &mut seen,
                &format!("seed {seed}, change {n}"),
            );
            for _ in 0..3 {
                edit(&mut c, &a, &mut draft);
            }
        }
    }
    assert!(seen.values().all(|n| *n > 100), "{seen:?}");
}

#[test]
fn the_schema_says_what_stands_somewhere_and_what_a_number_is_called() {
    let schema = Schema::of_text(SCHEMA).unwrap();
    let [rules, spot, thing] = ["rules", "spot", "thing"].map(|k| schema.kind(k).unwrap());
    assert_eq!(schema.stands(spot), Some(["cell", "at", "class"]));
    assert_eq!(schema.stands(thing), None);
    assert_eq!(schema.numbered(spot, 10).as_deref(), Some("spot 0x000A"));
    assert_eq!(schema.numbered(thing, 10).as_deref(), Some("thing 10"));
    assert_eq!(schema.numbered(rules, 10), None);
}

#[test]
fn a_question_that_names_nothing_says_so() {
    let s = Scratch::new("slips");
    let (a, _) = made(1, &s);
    let view = View {
        annals: &a,
        draft: &Draft::default(),
    };
    for (question, slips) in [
        ("a = smithing uses:\"thing 1\" has:skill", &[][..]),
        ("quality > 3", &["there's no field called quality"]),
        ("thing 1, 2", &[]),
        ("thing 1, 99, 98", &["there's nothing called thing 99"]),
        // One another kind has is none here, but for a thing's own number.
        ("kind:spot a > 3", &["a spot has no field called a"]),
        ("kind:spot,thing a > 3 number = 1", &[]),
        (
            "no:qualm uses:wizardry light",
            &[
                "there's no field called qualm",
                "there's nothing called wizardry",
            ],
        ),
    ] {
        let ask = Ask::read(question, &a.schema).unwrap();
        let mut found = ask.slips(&view, 0);
        // The toy has no skills in every world.
        found.retain(|f| !f.contains("skill"));
        assert_eq!(found, slips, "{question}");
    }
}

fn one(seed: u64, seen: &mut Seen) {
    let s = Scratch::new("names");
    let (a, switches) = made(seed, &s);
    let (refs, words) = (Refs::of(&a), Words::of(&a));
    let was = Whole::of(&a, &switches);
    let said = format!("seed {seed}");
    alike(&a, &refs, &words, &was, &said);
    let ever = |whole: &Whole<'_>| -> BTreeMap<Key, BTreeSet<usize>> {
        let all = whole.faults().into_iter();
        all.map(|(k, at)| (k, at.into_keys().collect())).collect()
    };
    let faults = refs.all_faults(&a, &words);
    same_faults(&a, &faults, &ever(&was), &was.faults(), &said);

    let mut c = Chance::new(seed ^ 0xC3C3);
    let mut draft = Draft::default();
    for n in 0..4 {
        for _ in 0..=c.below(4) {
            edit(&mut c, &a, &mut draft);
        }
        if c.once_in(4) {
            draft.undo();
        }
        let view = View {
            annals: &a,
            draft: &draft,
        };
        let said = format!("seed {seed}, change {n}");
        let (refs, words) = (refs.with(&view), words.with(&view));
        let now = Whole::of(&view, &switches);
        alike(&view, &refs, &words, &now, &said);
        same_check(&view, &refs, &words, (&was, &now), seen, &said);
        let faults = refs.all_faults(&view, &words);
        same_faults(&view, &faults, &ever(&now), &now.faults(), &said);
    }
}

#[test]
fn what_names_what_and_what_a_change_breaks_is_what_reading_everything_says() {
    let seen: Vec<Seen> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..8)
            .map(|t| {
                s.spawn(move || {
                    let mut seen = Seen::new();
                    (0..40).for_each(|n| one(1 + t + n * 8, &mut seen));
                    seen
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let mut all = Seen::new();
    for (what, n) in seen.into_iter().flatten() {
        *all.entry(what).or_default() += n;
    }
    // Each thing that can go wrong did, and was put right, with what changed and beside it.
    for how in ["new", "mended"] {
        for what in ["no", "Craft", "apart", "misnamed", "twice", "ungiven"] {
            for of in ["", ", elsewhere"] {
                let what = format!("{how} {what}{of}");
                assert!(all.contains_key(&what), "{what}: {all:?}");
            }
        }
        // What one looks like and lives by is its own affair alone.
        for what in ["modelless", "lacks"] {
            let what = format!("{how} {what}");
            assert!(all.contains_key(&what), "{all:?}");
            let what = format!("{what}, elsewhere");
            assert!(!all.contains_key(&what), "{all:?}");
        }
    }
}

#[test]
fn what_only_comes_with_another_is_told_apart_from_what_nobody_gives() {
    let mut told = BTreeSet::new();
    for seed in 1..=20 {
        let s = Scratch::new("alone");
        let (a, _) = made(seed, &s);
        let (refs, words) = (Refs::of(&a), Words::of(&a));
        let all = refs.all_faults(&a, &words).into_iter();
        for f in all.filter(|f| f.wrong == Wrong::Ungiven) {
            let kind = a.item_name(f.item).split(' ').next().unwrap().to_owned();
            told.insert((kind, f.say(&a, &refs, &words)));
        }
    }
    let told: Vec<_> = told.iter().map(|(k, w)| (k.as_str(), w.as_str())).collect();
    let spot = "it only appears when something links to it, and nothing does";
    let thing = "nothing gives, sells, drops, crafts or places it";
    assert_eq!(told, [("spot", spot), ("thing", thing)]);
}

/// Behaviour: none (tooling: what the editor calls wrong).
#[test]
fn a_field_that_works_without_its_system_is_not_told_as_out_of_the_game() {
    let kept = SCHEMA.replacen(
        "\"meanings\":",
        "\"kept\": { \"thing\": [\"int.a\"] }, \"meanings\":",
        1,
    );
    let s = Scratch::new("kept");
    s.put("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
    let rows = "[[rules]]\nfeatures = { new_crafts = true }\n[[thing]]\nid = 1\nint = { a = 1 }\n";
    s.put("base/rows.toml", rows);
    let world = "format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = []\n";
    s.put("world.toml", world);
    let told = |schema: &str| {
        let lineage = lineage(&s.path().join("world.toml")).unwrap();
        let schema = Schema::of_text(schema).unwrap();
        let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
        assert!(a.problems.is_empty(), "{:?}", a.problems);
        let all = a.refs().all_faults(&a, a.words());
        all.iter()
            .filter(|f| matches!(f.wrong, Wrong::NotInGame { .. }))
            .count()
    };
    assert_eq!([told(SCHEMA), told(&kept)], [1, 0]);
}

/// Behaviour: none (tooling: how what is wrong with several things is said).
#[test]
fn several_things_nobody_gives_are_told_as_several() {
    let s = Scratch::new("unused");
    let a = on_file(&s, "[[thing]]\nid = 1\n[[thing]]\nid = 2\n", "", "", &[]);
    let all = a.refs().all_faults(&a, a.words()).into_iter();
    let all: Vec<Fault> = all.filter(|f| f.wrong == Wrong::Ungiven).collect();
    let draft = Draft::default();
    let view = View {
        annals: &a,
        draft: &draft,
    };
    let said = |all: &[Fault]| lyceum_annals::wrongs::said(&view, a.refs(), a.words(), all).0;
    let nothing = "nothing gives, sells, drops, crafts or places";
    assert_eq!(said(&all), format!("2 things: {nothing} them"));
    assert_eq!(said(&all[..1]), format!("thing 1: {nothing} it"));
}

/// A world of two months, of which the second stands on a known world: the rows of the base, those
/// the first month brings, and those of the known world. What is `kept` stays past that as it was.
fn on_file(s: &Scratch, base: &str, dated: &str, known: &str, kept: &[&str]) -> Annals {
    const A: &str = "2001-01-one";
    const B: &str = "2001-02-two";
    s.put(
        "world.toml",
        &format!(
            "format_version = 1\nname = \"w\"\npacks = [\"base\"]\nlineage = [\"{A}\", \"{B}\"]\n"
        ),
    );
    for (id, after, packs) in [(A, "", "\"dated\""), (B, A, "")] {
        s.put(
            &format!("patches/{id}/patch.toml"),
            &format!("format_version = 1\nid = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\npacks = [{packs}]\n", &id[..7]),
        );
    }
    s.put("base/rows.toml", base);
    s.put(&format!("patches/{A}/packs/dated/rows.toml"), dated);
    s.put(
        &format!("patches/{B}/checkpoint.toml"),
        "source = \"KNOWN\"\nrevision = \"1\"\n",
    );
    let kept = kept.iter();
    let kept: String = kept
        .map(|k| format!("[[drift]]\nitem = \"{k}\"\ntake = \"keep\"\n"))
        .collect();
    s.put(&format!("patches/{B}/drift.toml"), &kept);
    s.put(&format!("known/{B}/rows.toml"), known);
    let schema = Schema::of_text(SCHEMA).unwrap();
    let lineage = lyceum_annals::repository::lineage(&s.path().join("world.toml")).unwrap();
    let known = |l: &LayerDef| Ok(s.path().join("known").join(&l.id));
    let a = Annals::open(&lineage, schema, None, &known).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

/// The faults of `a` of the kind `word`: whose, when, and the known worlds that have them too.
fn told<'a>(a: &'a Annals, word: &str) -> Vec<(&'a str, BTreeSet<usize>, Vec<usize>)> {
    let all = a.refs().all_faults(a, a.words());
    let all = all.iter().filter(|f| f.wrong.word() == word);
    let mut told: Vec<_> = all
        .map(|f| {
            let first = usize::from(f.months.first().unwrap());
            (a.item_name(f.item), months(&f.months), a.on_file(f, first))
        })
        .collect();
    told.sort();
    told
}

/// Behaviour: none (tooling: which faults of a world are its known worlds' own).
#[test]
fn a_fault_is_a_world_on_files_too_when_that_says_the_same_then() {
    let s = Scratch::new("on-file");
    // Thing 9 there never is, and thing 8 comes with the known world.
    let a = on_file(
        &s,
        "[[thing]]\nid = 1\nwares = [{ class = 9 }]\n[[thing]]\nid = 2\nlike = 9\n[[thing]]\nid = 5\nlike = 1\n",
        "[[thing]]\nid = 3\nwares = [{ class = 1 }, { class = 9 }]\n[[thing]]\nid = 4\nlike = 8\n[[thing]]\nid = 5\nlike = 9\n",
        "[[thing]]\nid = 1\nwares = [{ class = 9 }]\n[[thing]]\nid = 2\nlike = 1\n[[thing]]\nid = 3\nwares = [{ class = 9 }]\n[[thing]]\nid = 4\nlike = 8\n[[thing]]\nid = 5\nlike = 1\n[[thing]]\nid = 8\n",
        &["thing 5", "thing 3"],
    );
    assert_eq!(
        told(&a, "missing"),
        [
            // In both known worlds from the start.
            ("thing 1", BTreeSet::from([0, 1, 2]), vec![0, 2]),
            // The later known world mends it.
            ("thing 2", BTreeSet::from([0, 1]), vec![0]),
            // The known world has the ware too, at another place of the list.
            ("thing 3", BTreeSet::from([1, 2]), vec![2]),
            // What it names is there with the known world, which has the same of it.
            ("thing 4", BTreeSet::from([1]), Vec::new()),
            // Kept past a known world that says otherwise.
            ("thing 5", BTreeSet::from([1, 2]), Vec::new()),
        ]
    );
}

/// Behaviour: none (tooling: what is told of a thing nobody could see).
#[test]
fn a_thing_without_a_model_is_told_until_it_has_one() {
    let s = Scratch::new("no-model");
    let a = on_file(
        &s,
        "[[thing]]\nid = 1\n[[thing]]\nid = 2\nint.b = 1\n[[thing]]\nid = 3\nint.b = 0\n[[thing]]\nid = 4\nint.b = 1\n[[thing]]\nid = 5\n",
        "[[thing]]\nid = 1\nint.b = 2\n[[thing]]\nid = 4\nint.b = 0\n",
        "[[thing]]\nid = 1\nint.b = 2\n[[thing]]\nid = 2\nint.b = 1\n[[thing]]\nid = 3\nint.b = 0\n[[thing]]\nid = 4\nint.b = 1\n[[thing]]\nid = 5\n",
        &["thing 4"],
    );
    assert_eq!(
        told(&a, "no-model"),
        [
            // The first month gives it one.
            ("thing 1", BTreeSet::from([0]), vec![0]),
            // The number 0 is none.
            ("thing 3", BTreeSet::from([0, 1, 2]), vec![0, 2]),
            // The first month takes it, and that is kept past a known world that has it.
            ("thing 4", BTreeSet::from([1, 2]), Vec::new()),
            ("thing 5", BTreeSet::from([0, 1, 2]), vec![0, 2]),
        ]
    );
    let all = a.refs().all_faults(&a, a.words());
    let all = all.into_iter().filter(|f| f.wrong == Wrong::NoModel);
    let (one, several): (Vec<_>, Vec<_>) = all.partition(|f| a.item_name(f.item) == "thing 1");
    let draft = Draft::default();
    let view = View {
        annals: &a,
        draft: &draft,
    };
    let said = |all: &[Fault]| lyceum_annals::wrongs::said(&view, a.refs(), a.words(), all).0;
    assert_eq!(
        said(&one),
        "thing 1: no model, so it can't appear in the game until its Int: b is set"
    );
    assert_eq!(
        said(&several),
        "3 things: no model, so they can't appear in the game until their Int: b is set"
    );
}

/// Behaviour: none (tooling: what is told of a thing that is only half made).
#[test]
fn a_thing_is_told_to_be_unfinished_while_it_lacks_what_one_like_it_needs() {
    let s = Scratch::new("unfinished");
    let known = "[[thing]]\nid = 1\nint.a = 1\n[[thing]]\nid = 2\nint.a = 1\nint.c = 2\n[[thing]]\nid = 3\nint.a = 1\nint.b = 0\n[[thing]]\nid = 4\nlike = 3\n[[thing]]\nid = 5\nlike = 3\nskill.x = { sac = 1 }\n[[thing]]\nid = 6\nint.a = 1\n";
    let a = on_file(
        &s,
        known,
        "[[thing]]\nid = 1\nint.c = 1\n[[thing]]\nid = 4\nint.b = 1\n",
        known,
        &[],
    );
    assert_eq!(
        told(&a, "unfinished"),
        [
            // The first month gives it what it needs; one that is written to be spared needs
            // nothing, and it isn't.
            ("thing 1", BTreeSet::from([0]), vec![0]),
            ("thing 4", BTreeSet::from([0]), vec![0]),
            // An entry of another table won't do.
            ("thing 5", BTreeSet::from([0, 1, 2]), vec![0, 2]),
            ("thing 6", BTreeSet::from([0, 1, 2]), vec![0, 2]),
        ]
    );
    let all = a.refs().all_faults(&a, a.words()).into_iter();
    let all: Vec<_> = all.filter(|f| f.wrong.word() == "unfinished").collect();
    let draft = Draft::default();
    let view = View {
        annals: &a,
        draft: &draft,
    };
    let said = |things: &[&str]| {
        let these = all.iter().filter(|f| things.contains(&a.item_name(f.item)));
        let these: Vec<_> = these.cloned().collect();
        lyceum_annals::wrongs::said(&view, a.refs(), a.words(), &these).0
    };
    assert_eq!(
        said(&["thing 1"]),
        "thing 1: can't be sold until its Int: c is set"
    );
    assert_eq!(
        said(&["thing 1", "thing 6"]),
        "2 things: can't be sold until their Int: c is set"
    );
    assert_eq!(
        said(&["thing 4", "thing 5"]),
        "2 things: break until they have numbers"
    );
}
