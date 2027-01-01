//! What brought a thing forth that is taken out lets go of it.

use lyceum_annals::repository::lineage;
use lyceum_annals::untie::untied;
use lyceum_annals::work::What;
use lyceum_annals::{Annals, Schema, Work};

use crate::scratch::Scratch;

const SCHEMA: &str = r#"{
  "rows": {
    "spot": { "item": "spot {id}", "file": "spot/{id:03}.toml", "key": ["id"],
              "fields": { "id": "int", "class": "int", "cell": "int",
                          "at": { "list": "float", "len": 3 },
                          "links": { "list": { "either": [ "int", { "fields": { "child": "int" } } ] } } } },
    "thing": { "item": "thing {id}", "file": "thing/{id:03}.toml", "key": ["id"],
               "fields": { "id": "int" },
               "lists": { "wares": { "fields": { "class": "int" } } } }
  },
  "meanings": {
    "spot": [{ "path": "class", "names": ["thing {value}"] },
             { "path": "links[]", "names": ["spot {value}"], "gives": true },
             { "path": "links[].child", "names": ["spot {value}"], "gives": true }],
    "thing": [{ "path": "wares[].class", "names": ["thing {value}"], "gives": true }]
  },
  "stands": { "spot": { "cell": "cell", "at": "at", "what": "class" } }
}"#;

/// A nest (1) brings forth three rats, another (2) one of them, and a shop sells rats.
const ROWS: &str = r#"
[[thing]]
id = 1
[[thing]]
id = 2
wares = [{ class = 1 }]
[[spot]]
id = 1
class = 1
links = [10, { child = 11 }, 12]
[[spot]]
id = 2
class = 1
links = [11]
[[spot]]
id = 10
class = 1
[[spot]]
id = 11
class = 1
[[spot]]
id = 12
class = 1
"#;

fn world(s: &Scratch) -> Annals {
    s.put("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
    s.put("base/rows.toml", ROWS);
    let world = "format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = []\n";
    s.put("world.toml", world);
    let schema = Schema::of_text(SCHEMA).unwrap();
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap()
}

/// What is done besides taking `items` out, each as `who: field = what is left`.
fn done(a: &Annals, items: &[&str]) -> Vec<String> {
    let work = Work::default();
    let view = work.over(a);
    let refs = a.refs().with(&view);
    let items: Vec<_> = items.iter().map(|i| a.item(i).unwrap()).collect();
    let told = |what: What| match what {
        What::Set { item, fields } => {
            let all = fields.iter().map(|t| {
                let now = t
                    .now
                    .as_ref()
                    .map_or("nothing".to_owned(), |v| v.to_string());
                format!("{} = {now}", t.field)
            });
            format!("{item}: {}", all.collect::<Vec<_>>().join("; "))
        }
        other => format!("{other:?}"),
    };
    let all = untied(&view, &refs, &items, 0).into_iter();
    all.map(told).collect()
}

#[test]
fn what_brings_a_thing_forth_lets_go_of_it_once_it_is_out() {
    let s = Scratch::new("untied");
    let a = world(&s);
    assert_eq!(
        done(&a, &["spot 10"]),
        ["spot 1: links = [{ child = 11 }, 12]"]
    );
    // Two of one nest are one change of it, and a nest left with nothing has no list.
    assert_eq!(
        done(&a, &["spot 11", "spot 12"]),
        ["spot 1: links = [10]", "spot 2: links = nothing"]
    );
    // What goes too isn't changed.
    assert_eq!(
        done(&a, &["spot 2", "spot 11"]),
        ["spot 1: links = [10, 12]"]
    );
    assert!(done(&a, &["spot 1"]).is_empty());
    // A shop that sells it stays as it is.
    assert!(done(&a, &["thing 1"]).is_empty());
}
