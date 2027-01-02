//! A small world to work in, and the workspace open on it.

// Each test binary uses its own part of it.
#![allow(dead_code)]

use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Key, Modifiers};
use lyceum_annals::repository::lineage;
use lyceum_annals::{Annals, Far, Lacks, Read, Schema};
use lyceum_desk::{Desk, Inside, Opening, Page, Places, Room};
use lyceum_foundry::dresser::Dresser;
use lyceum_window::{At, Gpu, Offscreen};

pub type Window = Offscreen<Desk>;

/// A folder of a test's own, gone when the test is.
#[derive(Debug)]
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "lyceum-desk-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("a folder for the test");
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// `text` written to the file `within` the folder.
    pub fn put(&self, within: &str, text: &str) {
        let path = self.0.join(within);
        std::fs::create_dir_all(path.parent().expect("a file in a folder")).expect("its folder");
        std::fs::write(path, text).expect("its file");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Things are of a type, made with a craft, of some of three metals; and stand in places, where
/// some spawn others. A smith has wares, and says and does things when something happens. Some lead
/// to a place and are called what it is, and charms of the sort 8 take one there.
const SCHEMA: &str = r#"{
  "spell_pages": { "two": 0.02, "below": 0.01 },
  "noted": ["used"],
  "rows": {
    "thing": { "item": "thing {class}", "file": "thing/{class:03}.toml", "key": ["class"],
      "fields": { "class": "int", "type": { "name": "ThingType" }, "last_modified": "time" },
      "maps": { "int": { "key": { "property": "int" }, "value": "int" },
                "bool": { "key": { "property": "bool" }, "value": "bool" },
                "did": { "key": { "property": "did" }, "value": "hex" },
                "string": { "key": { "property": "string" }, "value": "text" },
                "way": { "key": { "name": "Way" }, "value": { "fields": {
                  "cell": "hex", "at": { "list": "float", "len": 3 } } } },
                "trait": { "key": { "name": "Trait" }, "value": { "fields": { "own": "int" } } },
                "pool": { "key": { "name": "Pool" }, "value": { "fields": { "own": "int", "now": "int" } } },
                "attribute": { "key": { "name": "Attribute" }, "value": { "fields": { "own": "int" } } },
                "skill": { "key": { "name": "Skill" }, "value": { "fields": { "own": "int", "sac": "int", "used": "float" } } },
                "spell_book": { "key": "int", "value": "float" } },
      "lists": {
        "wares": { "fields": { "class": "int", "many": "int" } },
        "generator": { "fields": { "class": "int", "many": "int" } },
        "spawns": { "fields": { "class": "int", "many": "int", "upto": "float" } },
        "drops": { "fields": { "class": "int", "often": "float", "bits": "int" } },
        "talk": { "fields": { "when": { "name": "Moment" }, "gift": "int", "about": "text" },
          "lists": { "does": { "fields": { "deed": { "name": "Deed" }, "class": "int",
            "words": "text", "pause": "float" } } } } } },
    "spot": { "item": "spot {guid:#06X}", "file": "landblock/{cell >> 16:04X}.toml", "key": ["guid"],
      "fields": { "guid": "hex", "cell": "hex", "class": "int", "guards": "hex",
                  "at": { "list": "float", "len": 3 }, "rotation": { "list": "float", "len": 4 } } },
    "charm": { "item": "charm {id}", "file": "charms.toml", "key": ["id"],
      "fields": { "id": "int", "name": "text", "cell": "hex", "at": { "list": "float", "len": 3 } } },
    "loot": { "item": "loot {id}", "file": "loot.toml", "key": ["id"],
      "fields": { "id": "int", "often": "int", "least": "int", "most": "int" } },
    "chest": { "item": "chest {id}", "file": "chests.toml", "key": ["id"], "fields": { "id": "int" },
      "lists": { "entry": { "fields": { "class": "int", "weight": "int" } } } },
    "saying": { "item": "saying {name:lower}", "file": "sayings.toml", "key": ["name"],
      "fields": { "name": "text", "often": "int" } },
    "rules": { "item": "rules", "file": "rules.toml", "key": [],
      "fields": { "most_wares": "int", "start": { "name": "CharacterStart" } },
      "tables": { "features": { "trade": "bool", "new_crafts": "bool" },
                  "formulas": { "haggling": { "name": "Haggling" } },
                  "properties": { "greeting": "text" } } }
  },
  "rules": {
    "profiles": { "old": { "most_wares": 10, "features": { "trade": false, "new_crafts": false },
                           "formulas": { "haggling": "none" } } },
    "properties": { "greeting": "Hail!" }
  },
  "about": { "rules": { "features.trade": "People give each other things." } },
  "words": { "Haggling": { "0": "No haggling", "1": "Hard haggling" } },
  "properties": {
    "int": { "1": "Value", "2": "WeaponSkill", "3": "Damage", "4": "MaterialBits",
             "5": "ItemType", "6": "EncumbranceVal" },
    "bool": { "1": "Attackable", "2": "Visibility", "3": "Stuck" },
    "did": { "1": "Setup", "8": "Icon", "50": "IconOverlay" },
    "string": { "1": "Name", "2": "LongDesc" }
  },
  "enums": { "Moment": { "1": "Greeted", "2": "Given", "3": "Alone", "4": "Yes", "5": "No" },
             "Deed": { "1": "Say", "2": "Give", "3": "TurnAround", "4": "Ask" },
             "Way": { "1": "Out" }, "Trait": { "1": "Might", "2": "Grit" }, "Pool": { "1": "MostLife" },
             "Attribute": { "0": "Undef", "3": "Quickness", "4": "Coordination" },
             "Skill": { "6": "MeleeDefense", "15": "MagicDefense", "24": "Run", "31": "CreatureEnchantment" },
             "ThingType": { "1": "Blade", "2": "Smith" },
             "Craft": { "1": "Axe", "2": "Sword", "3": "HeavyWeapons" },
             "Haggling": { "0": "none", "1": "hard" }, "CharacterStart": { "0": "chargen", "1": "world" },
             "Metal": { "1": "Iron", "2": "Copper", "4": "FineSilver" } },
  "flags": ["Metal"],
  "called": { "pool.MostLife": "life" },
  "scores": { "thing": [
    { "path": "trait.*", "in": "own" },
    { "path": "attribute.*", "in": "own" },
    { "path": "skill.*", "in": "own", "new": { "sac": 3 } },
    { "path": "pool.MostLife", "in": "own", "also": "now", "from": { "field": "trait.Grit", "over": 2 } } ] },
  "meanings": {
    "thing": [
      { "path": "type", "enum": "ThingType" },
      { "path": "int.WeaponSkill", "enum": "Craft" },
      { "path": "int.MaterialBits", "enum": "Metal" },
      { "path": "way.*.cell", "names": ["landblock {value >> 16:04X}"], "point": "at" },
      { "path": "wares[].class", "names": ["thing {value}"], "gives": true, "refused": true },
      { "path": "generator[].class", "names": ["thing {value}"], "gives": true },
      { "path": "spawns[].class", "names": ["thing {value}"], "gives": true },
      { "path": "drops[].class", "names": ["thing {value}"], "gives": true },
      { "path": "talk[].gift", "names": ["thing {value}"], "when": [{ "field": "when", "is": ["Given"] }] },
      { "path": "talk[].about", "names": ["saying {value:lower}"], "loose": true,
        "when": [{ "field": "when", "is": ["Yes", "No"] }] },
      { "path": "talk[].does[].class", "names": ["thing {value}"], "gives": true,
        "when": [{ "field": "deed", "is": ["Give"] }] }
    ],
    "spot": [ { "path": "class", "names": ["thing {value}"], "gives": true },
      { "path": "cell", "names": ["landblock {value >> 16:04X}"], "point": "at" },
      { "path": "guards", "names": ["spot {value:#06X}"] } ],
    "chest": [ { "path": "entry[].class", "names": ["thing {value}"], "gives": true } ],
    "rules": [ { "path": "formulas.haggling", "enum": "Haggling" }, { "path": "start", "enum": "CharacterStart" } ]
  },
  "titles": { "rules": ["The world's rules"], "thing": ["{string.Name}"], "charm": ["{name}"], "spot": ["{class:title} in {cell >> 16:04X}"] },
  "odds": { "thing": {
      "spawns": { "in": "upto", "as": "totals", "with": ["many"] },
      "drops": { "in": "often", "as": "sets", "makes": "class",
        "when": [{ "row": "type", "is": ["Smith"] }, { "field": "bits", "has": 8 }] } },
    "chest": { "entry": { "in": "weight", "as": "weights" } } },
  "rolls": { "loot": { "gives": [
      { "chance": "often", "least": "least", "most": "most", "what": ["blade", "blades"] }] },
    "chest": { "after": "loot" } },
  "talks": { "thing": { "in": "talk", "quests": "saying" } },
  "stands": { "spot": { "cell": "cell", "at": "at", "what": "class" } },
  "places": { "thing": { "to": "way.Out", "cell": "cell", "at": "at",
    "after": ["Gate"], "ways": ["Exit"], "trades": [{ "field": "type", "is": ["Smith"] }] },
    "charm": { "cell": "cell", "point": "at", "sorts": [8], "before": ["To the"] } }
}"#;

const BASE: &str = r#"
[[thing]]
class = 1
type = "Blade"
string.Name = "Short Axe"
int.Value = 10
int.WeaponSkill = 1
int.Damage = 4
[[thing]]
class = 2
type = "Blade"
string.Name = "Long Sword"
int.Value = 30
int.WeaponSkill = 2
int.Damage = 9
int.MaterialBits = 5
[[thing]]
class = 3
type = "Smith"
string.Name = "Ada the Smith"
bool.Attackable = false
wares = [{ class = 1, many = 5 }, { class = 2, many = 1 }]
talk = [
  { when = "Given", gift = 1, does = [
    { deed = "Say", words = "Who made this?" }, { deed = "Give", class = 2 }] },
  { when = "Greeted", does = [{ deed = "Say", words = "Good day.", pause = 2.0 }] },
]
[[spot]]
guid = 1
cell = 0x00010001
class = 3
"#;

/// The smith is a person: as strong and as tough as this, and tougher from the forge on. Half of how
/// tough one is they have in life besides their own.
pub fn alive(s: &Scratch) {
    let own = "trait.Might = { own = 60 }\ntrait.Grit = { own = 50 }\n\
               pool.MostLife = { own = 5, now = 30 }\nwares = [";
    s.put("small/base/rows.toml", &BASE.replace("wares = [", own));
    let rows = format!(
        "{FORGE}[[thing]]\nclass = 3\ntrait.Grit = {{ own = 70 }}\n\
                        pool.MostLife = {{ own = 15, now = 50 }}\n"
    );
    s.put("small/patches/2001-01-forge/packs/own/rows.toml", &rows);
}

/// The month brings a blade, changes one and takes none out.
pub const FORGE: &str = r#"
[[thing]]
class = 4
type = "Blade"
string.Name = "Broad Axe"
int.Value = 55
int.WeaponSkill = 1
int.Damage = 14
[[thing]]
class = 1
int.Damage = 6
"#;

/// The month takes a blade out and says a value again.
const HARVEST: &str = r#"
[[thing]]
class = 2
int.Value = 35
[[remove]]
items = ["thing 4"]
"#;

/// The harvest brings trade, and its own rows say how people haggle from then on. Before it the world
/// has a row of rules of its own only when `own`.
pub fn ruled(s: &Scratch, own: bool) {
    let at = "small/patches/2001-02-harvest";
    s.put(
        &format!("{at}/features.toml"),
        "features_on = [\"trade\"]\n",
    );
    let known =
        "[[feature]]\nname = \"trade\"\npatch = \"2001-02-harvest\"\nconfidence = \"dated\"\n\
                 evidence = \"https://example.org/harvest\"\nnotes = \"The market opens.\"\n";
    s.put("small/FEATURES.toml", known);
    let rows = format!("{HARVEST}[[rules]]\nformulas.haggling = \"hard\"\n");
    s.put(&format!("{at}/packs/own/rows.toml"), &rows);
    let world = s.path().join("small/world.toml");
    let text = std::fs::read_to_string(&world).expect("the world");
    s.put("small/world.toml", &format!("era = \"old\"\n{text}"));
    if own {
        let rows = format!("{BASE}[[rules]]\nmost_wares = 12\n");
        s.put("small/base/rows.toml", &rows);
    }
}

/// The world as a database has it that was made before the harvest.
const KNOWN: &str = r#"
[[thing]]
class = 1
type = "Blade"
string.Name = "Short Axe"
int.Value = 10
int.WeaponSkill = 1
int.Damage = 6
[[thing]]
class = 2
type = "Blade"
string.Name = "Long Sword"
int.Value = 30
int.WeaponSkill = 2
int.Damage = 9
int.MaterialBits = 5
[[thing]]
class = 3
type = "Smith"
string.Name = "Ada the Smith"
bool.Attackable = false
wares = [{ class = 1, many = 5 }, { class = 2, many = 1 }]
[[thing]]
class = 4
type = "Blade"
string.Name = "Broad Axe"
int.Value = 55
int.WeaponSkill = 1
int.Damage = 14
[[spot]]
guid = 1
cell = 0x00010001
class = 3
"#;

/// The months of the world, by their places.
pub const FORGED: usize = 1;
pub const HARVESTED: usize = 2;

/// The world written into `s`, read; every file of it.
pub fn read(s: &Scratch, far: &Far) -> Result<Annals, String> {
    let a = read_some(s, far)?;
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    Ok(a)
}

/// The same, also when some of its files can't be read.
pub fn read_some(s: &Scratch, far: &Far) -> Result<Annals, String> {
    read_at(&s.path().join("small/world.toml"), far)
}

/// The world whose file is `world`, with the databases beside its folder.
pub fn read_at(world: &Path, far: &Far) -> Result<Annals, String> {
    read_by(SCHEMA, world, far)
}

fn read_by(schema: &str, world: &Path, far: &Far) -> Result<Annals, String> {
    let schema = Schema::of_text(schema)?;
    let lineage = lineage(world)?;
    let known = world.ancestors().nth(2).ok_or("it is in no folder")?;
    let known = known.join("known");
    let on_file = |_: &_| match std::fs::read_to_string(known.join(SPOILT)) {
        Ok(why) => Err(why.into()),
        Err(_) if known.is_dir() => Ok(known.clone()),
        Err(_) => Err(Lacks::missing("its database isn't on this computer")),
    };
    Annals::open_far(&lineage, schema, None, &on_file, far)
}

/// Has the harvest stand on a database, which isn't on this computer until it was [`got`].
pub fn on_file(s: &Scratch) {
    s.put(
        "small/patches/2001-02-harvest/checkpoint.toml",
        "world = \"known\"\nsource = \"a known world\"\nrevision = \"v1\"\n",
    );
}

/// The database the harvest stands on is there.
pub fn got(s: &Scratch) {
    s.put("known/rows.toml", KNOWN);
}

/// The file beside the database that says what is wrong with it, when something is.
const SPOILT: &str = "spoilt";

/// The database the harvest stands on is there and can't be read, and `why`.
pub fn spoilt(s: &Scratch, why: &str) {
    s.put(&format!("known/{SPOILT}"), why);
}

/// The smith spawns three things and drops some, and there are tables of loot: 7 and 8, and two
/// chests, one of which has the number of a table.
pub fn chances(s: &Scratch) {
    let own =
        "spawns = [{ class = 1, many = 2, upto = 0.2 }, { class = 2, many = 1, upto = 0.5 },\n\
               { class = 1, many = 1, upto = 1.0 }]\n\
               drops = [{ class = 1, often = 0.25, bits = 8 }, { often = 0.75, bits = 8 },\n\
               { class = 2, often = 0.5, bits = 1 }]\nwares = [";
    let more = "[[loot]]\nid = 7\noften = 50\nleast = 1\nmost = 3\n\
                [[chest]]\nid = 7\nentry = [{ class = 1, weight = 1 }]\n\
                [[chest]]\nid = 9\nentry = [{ class = 1, weight = 30 }, { class = 2, weight = 10 }]\n";
    let rows = format!("{}{more}", BASE.replace("wares = [", own));
    s.put("small/base/rows.toml", &rows);
}

/// A guard, who asks after a pass and has three sets about it.
pub fn asking(s: &Scratch) {
    let guard = r#"
[[thing]]
class = 5
type = "Smith"
string.Name = "Guard"
talk = [
  { when = "Greeted", does = [{ deed = "Ask", words = "Pass" }, { deed = "Ask", words = "Toll" }] },
  { when = "Yes", about = "Pass", does = [{ deed = "Say", words = "Go on." }] },
  { when = "No", about = "pass", does = [{ deed = "Say", words = "Halt!" }] },
  { when = "Yes", about = "Toll", does = [{ deed = "Give", class = 1, words = "PASS" }] },
]
"#;
    s.put("small/base/rows.toml", &format!("{BASE}{guard}"));
}

/// The world has taken in that the short axe does 7 damage in the month of the forge.
pub fn take_in(s: &Scratch) {
    let rows = FORGE.replace("int.Damage = 6", "int.Damage = 7");
    s.put("small/patches/2001-01-forge/packs/own/rows.toml", &rows);
}

/// The data files every month had, by their iterations.
pub const FILES: &str = "portal_iteration = 40\ncell_iteration = 30\n";

pub fn write(s: &Scratch) {
    let ids = ["2001-01-forge", "2001-02-harvest", "2001-03-quiet"];
    let list = ids.map(|i| format!("\"{i}\"")).join(", ");
    s.put(
        "small/world.toml",
        &format!("format_version = 1\nname = \"small\"\npacks = [\"base\"]\nlineage = [{list}]\n"),
    );
    s.put(
        "small/base/pack.toml",
        "name = \"base\"\nformat_version = 1\n",
    );
    s.put("small/base/rows.toml", BASE);
    s.put("small/patch.toml", FILES);
    let titles = ["The Forge", "Harvest", "A Quiet Month"];
    let rows = [FORGE, HARVEST, ""];
    for (n, id) in ids.iter().enumerate() {
        let after = n.checked_sub(1).map_or("", |b| ids[b]);
        let packs = if rows[n].is_empty() { "" } else { "\"own\"" };
        s.put(
            &format!("small/patches/{id}/patch.toml"),
            &format!(
                "id = \"{id}\"\ntitle = \"{}\"\ndate = \"{}-15\"\nafter = \"{after}\"\npacks = [{packs}]\n{FILES}",
                titles[n],
                &id[..7]
            ),
        );
        if !rows[n].is_empty() {
            let dir = format!("small/patches/{id}/packs/own");
            s.put(
                &format!("{dir}/pack.toml"),
                "name = \"own\"\nformat_version = 1\n",
            );
            s.put(&format!("{dir}/rows.toml"), rows[n]);
        }
    }
}

impl Scratch {
    /// The same folder, which someone else sees to.
    pub fn lent(&self) -> ManuallyDrop<Self> {
        ManuallyDrop::new(Self(self.0.clone()))
    }
}

/// How the world in `s` is opened, whose person's own files are in `s` too.
pub fn opening(s: &Scratch) -> Opening {
    let from = s.lent();
    Opening {
        name: "small".into(),
        open: Arc::new(move |far| read(&from, far)),
        others: Arc::new(read_at),
        gets: None,
        files: None,
        root: s.path().join("small"),
        folder: Some(s.path().join("own")),
        tries: std::time::Duration::from_millis(20),
        // What would be shown is kept: no other program is started here.
        reveal: Some(Arc::new(|file| {
            std::fs::write(file.with_extension("shown"), "").map_err(|e| e.to_string())
        })),
        file: None,
        looks: vec![s.path().join("came")],
        dresser: Arc::new(Dresser::wearing_all()),
        shared: None,
        play: None,
        asked: None,
        lands: None,
        watches: std::time::Duration::from_millis(5),
    }
}

/// How the same is opened where a thing is seen by its model, which its field Setup says, the
/// game finds one by its long description, and a blade needs a value, a trait and something that
/// gives it.
pub fn opening_seen(s: &Scratch) -> Opening {
    let from = s.path().join("small/world.toml");
    let more = r#"{ "bodies": { "thing": "did.Setup" }, "own_names": { "thing": "string.LongDesc" },
      "given": { "thing": [{ "field": "type", "is": ["Blade"] }] },
      "needs": { "thing": [
        { "field": "int.Value", "when": [{ "field": "type", "is": ["Blade"] }],
          "says": ["can't be sold until its {field} is set", "can't be sold until their {field} is set"] },
        { "table": "trait", "when": [{ "field": "type", "is": ["Blade"] }],
          "says": ["breaks until it has a trait", "break until they have a trait"] } ] },"#;
    let schema = SCHEMA.replacen('{', more, 1);
    Opening {
        open: Arc::new(move |far| read_by(&schema, &from, far)),
        ..opening(s)
    }
}

/// How the same is opened where the game makes players' characters from the thing it finds as the
/// short axe and those of the staff from the long sword, and who is stuck has powers.
pub fn opening_characters(s: &Scratch) -> Opening {
    let from = s.path().join("small/world.toml");
    let more = r#"{ "own_names": { "thing": "string.Name" },
      "characters": { "thing": { "players": ["short axe"], "staff": ["long sword"],
        "powers": ["bool.Stuck"] } },"#;
    let schema = SCHEMA.replacen('{', more, 1);
    Opening {
        open: Arc::new(move |far| read_by(&schema, &from, far)),
        ..opening(s)
    }
}

/// How the same is opened where a thing's own number is its WCID, and what names a thing by that
/// number is called Weenie.
pub fn opening_named(s: &Scratch) -> Opening {
    let from = s.path().join("small/world.toml");
    let own = r#""called": { "class": "weenie", "thing": { "class": "WCID" }, "#;
    let schema = SCHEMA.replacen(r#""called": { "#, own, 1);
    Opening {
        open: Arc::new(move |far| read_by(&schema, &from, far)),
        ..opening(s)
    }
}

/// How the same is opened where a thing has clothes on its model, in one of a few colors, and
/// someone wears others.
pub fn opening_dressed(s: &Scratch) -> Opening {
    let from = s.path().join("small/world.toml");
    let mut schema = SCHEMA.to_owned();
    for (was, is) in [
        (
            r#""string": { "key""#,
            r#""float": { "key": { "property": "float" }, "value": "float" }, "string": { "key""#,
        ),
        (
            r#""wares": {"#,
            r#""create_list": { "fields": { "destination_type": "int", "weenie_class_id": "int",
                 "palette": "int", "shade": "float" } }, "wares": {"#,
        ),
        (
            r#""6": "EncumbranceVal" }"#,
            r#""6": "EncumbranceVal", "7": "PaletteTemplate", "8": "ClothingPriority",
               "9": "ValidLocations" }, "float": { "12": "Shade" }"#,
        ),
        (
            r#""8": "Icon""#,
            r#""2": "MotionTable", "6": "PaletteBase", "7": "ClothingBase", "8": "Icon""#,
        ),
        (
            r#"{ "1": "Blade", "2": "Smith" }"#,
            r#"{ "1": "Blade", "2": "Coat", "3": "Smith", "10": "Person" },
               "Dye": { "1": "Gold", "2": "DeepSea", "3": "Ash" }"#,
        ),
        (
            r#"{ "path": "int.WeaponSkill""#,
            r#"{ "path": "int.PaletteTemplate", "enum": "Dye" }, { "path": "int.WeaponSkill""#,
        ),
    ] {
        assert!(schema.contains(was), "{was}");
        schema = schema.replacen(was, is, 1);
    }
    Opening {
        open: Arc::new(move |far| read_by(&schema, &from, far)),
        ..opening(s)
    }
}

/// A window in which a world is being opened.
pub fn window(opening: Opening) -> Window {
    window_on(&nothing(), opening)
}

/// A graphics device that draws nothing.
pub fn nothing() -> Gpu {
    Gpu::imaginary().expect("a device that draws nothing is always there")
}

pub fn window_on(gpu: &Gpu, opening: Opening) -> Window {
    Offscreen::new(gpu, [1500, 900], 1.0, |setup| Desk::new(setup, opening)).expect("a window")
}

/// The workspace, open on the world in `s`.
pub fn open(s: &Scratch) -> Window {
    open_as(opening(s))
}

/// The same, with the data files of its months.
pub fn open_on(s: &Scratch, files: Option<Places>) -> Window {
    open_with(&nothing(), s, files)
}

/// The same, on the graphics device `gpu`.
pub fn open_with(gpu: &Gpu, s: &Scratch, files: Option<Places>) -> Window {
    let mut opening = opening(s);
    opening.files = files;
    opened(window_on(gpu, opening))
}

/// The workspace, open on a world.
pub fn open_as(opening: Opening) -> Window {
    opened(window(opening))
}

/// The world a window opens, open.
pub fn opened(mut window: Window) -> Window {
    window.wait_for("the world to be read", |d| {
        assert_eq!(d.failed(), None);
        d.room().is_some()
    });
    rest(&mut window);
    window
}

/// Waits until everything that was asked for is done and shown.
pub fn rest(window: &mut Window) {
    window.wake();
    window.wait_for("the work to be done", |d| {
        !d.is_waiting() && d.room().is_some_and(Room::is_done)
    });
}

/// How many changes there are.
pub fn acts(w: &Window) -> usize {
    let room = w.app().room().expect("the world is open");
    room.picture().work.acts().len()
}

/// Works in the month at `month`, on `page`.
pub fn at(window: &mut Window, month: usize, page: &Page) {
    let room = window.app_mut().room_mut().expect("the world is open");
    room.go_to(month);
    room.open(page);
    rest(window);
}

/// Types `text` in the box over the page in the place of what is there, and is done with it.
pub fn asks(w: &mut Window, text: &str) {
    w.key_with(Modifiers::COMMAND, Key::F);
    w.type_text(text).key(Key::Enter);
    rest(w);
}

/// What the field `field` of `item` reads in the month at `at`, with the changes in.
pub fn reads(window: &Window, item: &str, field: &str, at: usize) -> Option<toml::Value> {
    let room = window.app().room().expect("the world is open");
    let view = room.picture().view();
    let state = view.state(view.item(item)?, at);
    let s = state.get(view.name_id(field)?)?;
    Some(view.value(s.value).to_toml())
}

/// The smith's list `field` as the months from `at` on have it, in as few letters as it can be.
pub fn list(w: &Window, field: &str, at: usize) -> String {
    let all = reads(w, "thing 3", field, at).map_or_else(String::new, |v| v.to_string());
    all.replace(['{', '}', '"', ' '], "").replace("class=", "")
}

/// Shows the list `field` of `item` as a page, in the month at `month`.
pub fn inside(w: &mut Window, month: usize, item: &str, field: &str) {
    let room = w.app().room().expect("the world is open");
    let item = room.picture().view().item(item).expect("a thing");
    let field = field.to_owned();
    let of = Inside {
        item,
        field,
        entry: None,
    };
    at(w, month, &Page::Inside(of));
}

/// The damage `item` does in each month.
pub fn damage(w: &Window, item: &str) -> [Option<i64>; 4] {
    [0, 1, 2, 3].map(|at| reads(w, item, "int.Damage", at)?.as_integer())
}

/// The short axe's damage typed over in the month of the forge.
pub fn type_seven(w: &mut Window) {
    at(w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Damage, row 2").type_text("7").key(Key::Enter);
    rest(w);
}

/// The same, and it is so in every month from there on.
pub fn seven(w: &mut Window) {
    type_seven(w);
    assert_eq!(damage(w, "thing 1"), [4, 7, 7, 7].map(Some));
}

/// Presses what is called `name` and waits until what comes of it is there.
pub fn press(w: &mut Window, name: &str) {
    w.click(name);
    rest(w);
}

/// Types `text` in the place of what is in the line `name`.
pub fn put(w: &mut Window, name: &str, text: &str) {
    w.click(name).key_with(Modifiers::COMMAND, Key::A);
    w.type_text(text).key(Key::Tab);
    rest(w);
}

/// Types `text` as the reason on the page: one of several lines, unlike that of the thing which is
/// shown beside it.
pub fn explain(w: &mut Window, text: &str) {
    w.click(At::role(Role::MultilineTextInput, "Reason"))
        .key_with(Modifiers::COMMAND, Key::A);
    w.type_text(text).key(Key::Tab);
    rest(w);
}
