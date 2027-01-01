//! Tables that are one number to a person are read, typed, asked for and reckoned as that number,
//! and what gives a share of one counts.

use lyceum_annals::answer::Sent;
use lyceum_annals::repository::{lineage, Home};
use lyceum_annals::script::add;
use lyceum_annals::words::Spot;
use lyceum_annals::{Annals, Answer, Ask, Change, Read, Schema, Sum, View, Work};

use crate::changes::works::{at, set};
use crate::scratch::Scratch;

/// A beast's traits and crafts are what they are; its life is half its grit more than its own.
const SCHEMA: &str = r#"{
  "rows": { "beast": { "item": "beast {id}", "file": "beast/{id:03}.toml", "key": ["id"],
    "fields": { "id": "int", "name": "text" },
    "maps": {
      "trait": { "key": { "name": "Trait" }, "value": { "fields": { "own": "int" } } },
      "craft": { "key": { "name": "Craft" },
                 "value": { "fields": { "own": "int", "taught": "int", "used": "float" } } },
      "pool": { "key": { "name": "Pool" },
                "value": { "fields": { "own": "int", "now": "int" } } } } } },
  "enums": { "Trait": { "1": "Might", "2": "Grit" }, "Craft": { "1": "Biting" },
             "Pool": { "1": "MostLife" } },
  "called": { "pool.MostLife": "life" }, "noted": ["used"],
  "titles": { "beast": ["{name}"] },
  "scores": { "beast": [
    { "path": "trait.*", "in": "own" },
    { "path": "craft.*", "in": "own", "new": { "taught": 3 } },
    { "path": "pool.MostLife", "in": "own", "also": "now",
      "from": { "field": "trait.Grit", "over": 2 } } ] }
}"#;

/// The last says of itself that it has less life than its grit gives.
const BEASTS: &str = r#"
[[beast]]
id = 1
name = "Mouse"
trait.Might = { own = 10 }
trait.Grit = { own = 5 }
craft.Biting = { own = 7, taught = 2, used = 1.5 }
pool.MostLife = { own = 2, now = 5 }
[[beast]]
id = 2
name = "Bear"
trait.Might = { own = 90 }
trait.Grit = { own = 80 }
pool.MostLife = { now = 40 }
[[beast]]
id = 3
name = "Shade"
trait.Grit = { own = 100 }
pool.MostLife = { now = 20 }
"#;

fn beasts(s: &Scratch) -> Annals {
    s.put(
        "world.toml",
        "format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = []\n",
    );
    s.put("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
    s.put("base/rows.toml", BEASTS);
    let schema = Schema::of_text(SCHEMA).unwrap();
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

/// The value of `field` of `beast` as a row writes it, and what a person reads and types there.
fn told(view: &View<'_>, beast: i64, field: &str) -> (String, String) {
    let i = view.item(&format!("beast {beast}")).unwrap();
    let state = view.state(i, 0);
    let row = |f: &str| Some(view.value(state.get(view.name_id(f)?)?.value));
    let v = row(field).unwrap();
    let words = view.annals.words().with(view);
    let spot = Spot::whole(view.kind_of(i), field);
    let shown = words.shown(view, spot, v, &row, 0).text;
    assert_eq!(shown, words.plain(view, spot, v, &row));
    (v.to_toml().to_string(), shown)
}

fn is(wrote: &str, reads: &str) -> (String, String) {
    (wrote.to_owned(), reads.to_owned())
}

/// The world with the changes of `text` in.
fn done(a: &Annals, text: &str) -> Work {
    let mut work = Work::by("someone");
    let did = add(a, &mut work, Some(0), text);
    did.unwrap_or_else(|s| panic!("line {}: {}", s.line, s.why));
    work
}

#[test]
fn a_score_reads_as_what_it_comes_to() {
    let s = Scratch::new("scores");
    let a = beasts(&s);
    let work = Work::by("someone");
    let v = work.over(&a);
    assert_eq!(told(&v, 1, "trait.Might").1, "10");
    assert_eq!(told(&v, 1, "craft.Biting").1, "7");
    // Halves go up.
    assert_eq!(told(&v, 1, "pool.MostLife").1, "5");
    assert_eq!(told(&v, 2, "pool.MostLife").1, "40");
    // What the server makes of it, not what the row says it comes to.
    assert_eq!(told(&v, 3, "pool.MostLife").1, "50");
    let kind = a.schema.kind("beast").unwrap();
    assert_eq!(a.words().field(&a, kind, "pool.MostLife", 0), "Life");
}

#[test]
fn a_question_and_a_rule_take_a_score_for_its_number() {
    let s = Scratch::new("scores");
    let a = beasts(&s);
    let none = Work::by("someone");
    let v = none.over(&a);
    let found = |q: &str| -> Vec<String> {
        let ask = Ask::read(q, &a.schema).unwrap();
        let mut all: Vec<String> = ask
            .find(&v, 0)
            .iter()
            .map(|i| a.item_name(*i).into())
            .collect();
        all.sort();
        all
    };
    assert_eq!(found("Might > 10"), ["beast 2"]);
    // As it is told, with its table.
    assert_eq!(found("Trait: Might > 10"), ["beast 2"]);
    assert_eq!(found("life >= 40"), ["beast 2", "beast 3"]);
    assert_eq!(found("life = 5"), ["beast 1"]);
    assert_eq!(found("Biting = 7"), ["beast 1"]);
    // A rule reckons with what is read, and leaves the other parts alone.
    let work = done(
        &a,
        "# All grow\nfor kind:beast\nMight × 2\nLife × 2\nBiting = 9\n",
    );
    let v = work.over(&a);
    assert_eq!(told(&v, 1, "trait.Might"), is("{ own = 20 }", "20"));
    assert_eq!(
        told(&v, 1, "pool.MostLife"),
        is("{ now = 10, own = 7 }", "10")
    );
    assert_eq!(
        told(&v, 2, "pool.MostLife"),
        is("{ now = 80, own = 40 }", "80")
    );
    assert_eq!(
        told(&v, 3, "pool.MostLife"),
        is("{ now = 100, own = 50 }", "100")
    );
    let biting = "{ own = 9, taught = 2, used = 1.5 }";
    assert_eq!(told(&v, 1, "craft.Biting"), is(biting, "9"));
    // One that hasn't the craft gets it as a new one is.
    assert_eq!(
        told(&v, 2, "craft.Biting"),
        is("{ own = 9, taught = 3 }", "9")
    );
}

#[test]
fn what_gives_a_share_counts_as_the_same_change_leaves_it() {
    let s = Scratch::new("scores");
    let a = beasts(&s);
    for lines in ["Life = 60\nGrit = 20", "Grit = 20\nLife = 60"] {
        let work = done(&a, &format!("# Tough\nfor beast 1\n{lines}\n"));
        let v = work.over(&a);
        let life = is("{ now = 60, own = 50 }", "60");
        assert_eq!(told(&v, 1, "pool.MostLife"), life, "{lines}");
        assert_eq!(told(&v, 1, "trait.Grit").1, "20");
    }
    // A new thing too, like another or not.
    for like in ["", " like beast 2"] {
        let text = format!("# A wolf\nnew beast 7{like}\nLife = 60\nGrit = 20\n");
        let work = done(&a, &text);
        let v = work.over(&a);
        assert_eq!(told(&v, 7, "pool.MostLife").1, "60", "{like}");
        assert_eq!(told(&v, 7, "trait.Grit").1, "20", "{like}");
    }
    // Set by hand it is kept as it was said, and holds when the thing is another by then.
    let mut work = Work::by("someone");
    let tough = set("beast 1", &[("pool.MostLife", Some("30"))]);
    assert_eq!(work.act_on(&a, at("base", tough)), Ok(true));
    let v = work.over(&a);
    assert_eq!(
        told(&v, 1, "pool.MostLife"),
        is("{ now = 30, own = 27 }", "30")
    );
    let grit = set("beast 1", &[("trait.Grit", Some("40"))]);
    assert_eq!(work.act_on(&a, at("base", grit)), Ok(true));
    assert_eq!(told(&work.over(&a), 1, "pool.MostLife").1, "47");
}

#[test]
fn a_score_can_not_be_less_than_what_gives_it_a_share() {
    let s = Scratch::new("scores");
    let a = beasts(&s);
    let draft = Work::by("someone");
    let v = draft.over(&a);
    let i = v.item("beast 2").unwrap();
    let state = v.state(i, 0);
    let row = |f: &str| Some(v.value(state.get(v.name_id(f)?)?.value));
    let words = a.words();
    let typed = |f: &str, t: &str| words.typed(&v, Spot::whole(v.kind_of(i), f), t, &row, 0);
    assert_eq!(typed("pool.MostLife", "41"), Ok(Some(41.into())));
    let least = "must be at least 40, which its Grit already gives";
    assert_eq!(typed("pool.MostLife", "39"), Err(least.to_owned()));
    let odd = "much isn't a whole number";
    assert_eq!(typed("pool.MostLife", "much"), Err(odd.to_owned()));
    // As a file writes it goes too.
    let own = typed("trait.Might", "{ own = 4 }").unwrap().unwrap();
    assert_eq!(own.to_string(), "{ own = 4 }");
    // A rule for many goes as low as each can.
    let work = done(&a, "# Weak\nfor kind:beast\nLife = 1\n");
    let v = work.over(&a);
    let lives = [1, 2, 3].map(|n| told(&v, n, "pool.MostLife").1);
    assert_eq!(lives, ["3", "40", "50"]);
}

#[test]
fn an_answer_says_what_is_otherwise_in_a_score_that_reads_the_same() {
    let s = Scratch::new("scores");
    let a = beasts(&s);
    let month = &a.layers[0].id;
    let bites = |v: &str| at(month, set("beast 1", &[("craft.Biting", Some(v))]));
    let mut theirs = Work::by("someone");
    let sent = bites("{ own = 9, taught = 2, used = 1.5 }");
    assert_eq!(theirs.act_on(&a, sent), Ok(true));
    let (view, about) = (theirs.over(&a), Change::default().about);
    let (words, sum) = (a.words().with(&view), Sum::of(&view, &theirs));
    let sent = Sent {
        about: &about,
        view: &view,
        words: &words,
        work: &theirs,
        sum: &sum,
    };
    let answered = |now: &str| -> Vec<String> {
        let mut mine = theirs.clone();
        mine.receive();
        assert_eq!(mine.act_on(&a, bites(now)), Ok(true));
        let answer = Answer::of(sent, &mine.over(&a), &mine, &Home::default());
        answer.otherwise.into_iter().map(|o| o.said).collect()
    };
    assert_eq!(
        answered("{ own = 8, taught = 3, used = 4.0 }"),
        ["Craft: Biting: 8, sent as 9"]
    );
    assert_eq!(
        answered("{ own = 9, taught = 3, used = 4.0 }"),
        ["Craft: Biting: 9, its taught is 3, sent as 2"]
    );
    // What the game notes there for itself is nobody's change.
    assert!(answered("{ own = 9, taught = 2, used = 4.0 }").is_empty());
}
