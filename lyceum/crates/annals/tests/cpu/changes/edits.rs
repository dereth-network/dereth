//! What an edit makes of the files of a world programs write packs of: a pack of the month's own
//! that wins over the others, which stay as they were.

use std::collections::BTreeMap;

use lyceum_annals::{Act, Annals, Read, Reason, Turn, View, What, Work};

use lyceum_annals::own::MADE_FROM;

use crate::scratch::Scratch;
use crate::world::drafts::{open, world};

const A: &str = "2001-01-a-new-year";
const B: &str = "2001-02-thaw";

/// A converted base, and two months whose packs a program writes: the first changes a sword, takes
/// a shield out and makes a bow; the second takes the bow out again.
fn months() -> (Scratch, Annals) {
    let s = Scratch::new("edits");
    s.put(
        "world.toml",
        &format!(
            "format_version = 1\nname = \"w\"\npacks = [\"base\"]\nlineage = [\"{A}\", \"{B}\"]\n"
        ),
    );
    s.put(
        "base/pack.toml",
        "name = \"base\"\nversion = \"0.1.0\"\nlicense = \"CC-BY\"\nauthors = [\"The World\"]\nprov = { from = \"source\", source = \"elsewhere\", revision = \"1\" }\n",
    );
    s.put(
        "base/things.toml",
        "[[thing]]\nid = 1\nname = \"Sword\"\nint.a = 1\nint.b = 1\n[[thing]]\nid = 2\nname = \"Shield\"\nint.a = 2\n",
    );
    for (id, after, title) in [(A, "", "A New Year"), (B, A, "Thaw")] {
        let day = &id[..7];
        let short = &id[8..];
        s.put(
            &format!("patches/{id}/patch.toml"),
            &format!("format_version = 1\nid = \"{id}\"\ntitle = \"{title}\"\ndate = \"{day}-01\"\nafter = \"{after}\"\npacks = [\n  \"{short}-dated\",\n]\n"),
        );
        s.put(
            &format!("patches/{id}/packs/{short}-dated/pack.toml"),
            &format!("name = \"{short}-dated\"\nversion = \"0.1.0\"\nauthors = [\"The World\"]\n"),
        );
    }
    s.put(
        &format!("patches/{A}/packs/a-new-year-dated/things.toml"),
        "[[thing]]\nid = 1\nint.a = 5\n\n[[thing]]\nid = 3\nname = \"Bow\"\nint.a = 3\n",
    );
    s.put(
        &format!("patches/{A}/packs/a-new-year-dated/remove.toml"),
        "[[remove]]\nitem = \"thing 2\"\n",
    );
    s.put(
        &format!("patches/{B}/packs/thaw-dated/remove.toml"),
        "[[remove]]\nitem = \"thing 3\"\n",
    );
    let a = open(&s);
    assert!(a.apart);
    (s, a)
}

fn act(month: &str, what: What) -> Act {
    Act {
        month: month.into(),
        why: Reason {
            text: "The day's notes say so".into(),
            ..Reason::default()
        },
        what,
        ..Act::default()
    }
}

fn set(item: &str, field: &str, now: i64) -> What {
    What::Set {
        item: item.into(),
        fields: vec![Turn {
            field: field.into(),
            now: Some(now.into()),
            ..Turn::default()
        }],
    }
}

/// The files `w` changes, by their paths under the world's folder.
fn files(s: &Scratch, a: &Annals, w: &Work) -> BTreeMap<String, String> {
    let files = w.over(a).files().unwrap();
    let name = |p: &std::path::Path| {
        let p = p.strip_prefix(s.path()).unwrap();
        p.to_string_lossy().replace('\\', "/")
    };
    files
        .into_iter()
        .map(|(p, t)| (name(&p), t.expect("none goes")))
        .collect()
}

/// `w` saved, and the world opened again: it is the world `w` shows, and checks.
fn saved(s: &Scratch, a: &Annals, w: &Work) -> Annals {
    let v = w.over(a);
    lyceum_annals::save::write(&v.files().unwrap()).unwrap();
    let b = open(s);
    assert_eq!(world(&b, &|n| b.item(n)), world(&v, &|n| v.item(n)));
    let errors: Vec<String> = b
        .check(b.layers.len() - 1)
        .iter()
        .filter(|(_, f)| f.severity() == dereth_pack::fold::Severity::Error)
        .map(|(_, f)| f.to_string())
        .collect();
    assert_eq!(errors, [""; 0]);
    b
}

#[test]
fn a_change_of_a_month_programs_write_is_kept_in_a_pack_of_its_own_that_wins() {
    let (s, a) = months();
    let mut w = Work::by("someone");
    for what in [
        // What the month's own pack changes, and what it leaves alone.
        set("thing 1", "int.a", 7),
        set("thing 1", "int.b", 8),
        // What it takes out stays; what it makes is taken out.
        What::PutBack {
            item: "thing 2".into(),
        },
        What::TakeOut {
            item: "thing 3".into(),
        },
    ] {
        assert_eq!(w.act_on(&a, act(A, what)), Ok(true));
    }
    let at = format!("patches/{A}");
    let edits = format!("{at}/packs/a-new-year-edits");
    let told = files(&s, &a, &w);
    let names: Vec<&str> = told.keys().map(String::as_str).collect();
    let wanted = [
        format!("{edits}/pack.toml"),
        format!("{edits}/remove.toml"),
        format!("{edits}/thing/001.toml"),
        format!("{edits}/thing/002.toml"),
        format!("{at}/patch.toml"),
    ];
    assert_eq!(names, wanted);
    let prov =
        "prov = { from = \"authored\", by = \"The World\", note = \"The day's notes say so\" }";
    assert_eq!(
        told[names[0]],
        "format_version = 1\nname = \"a-new-year-edits\"\nversion = \"0.1.0\"\nlicense = \"CC-BY\"\nauthors = [\"The World\"]\ndescription = \"A New Year: manual changes.\"\n"
    );
    assert_eq!(
        told[names[1]].trim(),
        format!("[[remove]]\nitem = \"thing 3\"\n{prov}")
    );
    assert_eq!(
        told[names[2]].trim(),
        format!("[[thing]]\nid = 1\n{prov}\n\n[thing.int]\na = 7\nb = 8")
    );
    // The row that keeps the shield only names it.
    assert_eq!(told[names[3]].trim(), format!("[[thing]]\nid = 2\n{prov}"));
    assert_eq!(
        told[names[4]],
        format!("format_version = 1\nid = \"{A}\"\ntitle = \"A New Year\"\ndate = \"2001-01-01\"\nafter = \"\"\npacks = [\n  \"a-new-year-dated\",\n  \"a-new-year-edits\",\n]\n\n# Manual changes take priority.\n[[override]]\npack = \"a-new-year-edits\"\nover = \"a-new-year-dated\"\n")
    );
    // The bow is gone before the next month takes it out: that does no harm.
    let b = saved(&s, &a, &w);

    // More goes in the same pack, and the month's own file has nothing more to say.
    let mut w = Work::by("someone");
    assert_eq!(w.act_on(&b, act(A, set("thing 1", "int.a", 9))), Ok(true));
    let told = files(&s, &b, &w);
    assert_eq!(told.keys().collect::<Vec<_>>(), [&wanted[2]]);
    // Changed to what the month says without it, it has nothing to say of the field.
    assert_eq!(w.act_on(&b, act(A, set("thing 1", "int.a", 5))), Ok(true));
    let told = files(&s, &b, &w);
    assert!(
        told[&wanted[2]].ends_with("[thing.int]\nb = 8\n"),
        "{told:?}"
    );
    saved(&s, &b, &w);
}

/// Whatever a change of a thing that stands somewhere changes, its row says the cell it stands in:
/// the server reads no row of one that doesn't. The cell alone is no change, and goes with the last.
#[test]
fn a_change_of_what_stands_somewhere_says_its_cell() {
    let (s, _) = months();
    s.put(
        "base/spots.toml",
        "[[spot]]\nguid = 7\ncell = 0xA9B40012\nclass = 1\n",
    );
    let a = open(&s);
    let mut w = Work::by("someone");
    w.act_on(&a, act(B, set("spot 0x0007", "class", 3)))
        .unwrap();
    let spots = format!("patches/{B}/packs/thaw-edits/landblock/A9B4.toml");
    let rows: toml::Table = toml::from_str(&files(&s, &a, &w)[&spots]).unwrap();
    let row = rows["spot"][0].as_table().unwrap();
    assert_eq!(row["cell"].as_integer(), Some(0xA9B4_0012), "{row}");
    assert_eq!(row["class"].as_integer(), Some(3));
    saved(&s, &a, &w);
    w.act_on(&a, act(B, set("spot 0x0007", "class", 1)))
        .unwrap();
    assert_eq!(files(&s, &a, &w), BTreeMap::new());
}

#[test]
fn a_change_of_the_base_has_a_pack_beside_it() {
    let (s, a) = months();
    let mut w = Work::by("someone");
    for what in [
        set("thing 1", "int.b", 4),
        What::TakeOut {
            item: "thing 2".into(),
        },
    ] {
        assert_eq!(w.act_on(&a, act("base", what)), Ok(true));
    }
    let told = files(&s, &a, &w);
    let names: Vec<&str> = told.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "base-edits/pack.toml",
            "base-edits/remove.toml",
            "base-edits/thing/001.toml",
            "world.toml",
        ]
    );
    // Nothing wins over the known world by being said to: what is laid over it does.
    assert!(!told["world.toml"].contains("override"));
    assert!(told["world.toml"].contains("packs = [\"base\", \"base-edits\"]"));
    saved(&s, &a, &w);
}

#[test]
fn where_the_world_says_another_pack_wins_an_edit_is_refused() {
    let (s, a) = months();
    let mut w = Work::by("someone");
    assert_eq!(w.act_on(&a, act(A, set("thing 1", "int.a", 7))), Ok(true));
    saved(&s, &a, &w);
    let path = format!("patches/{A}/patch.toml");
    let text = std::fs::read_to_string(s.path().join(&path)).unwrap();
    let (pack, over) = ("a-new-year-dated", "a-new-year-edits");
    let turned = text.split("# Manual").next().unwrap().to_owned()
        + &format!("[[override]]\npack = \"{pack}\"\nover = \"{over}\"\n");
    s.put(&path, &turned);
    let b = open(&s);
    let mut w = Work::by("someone");
    let said = w
        .act_on(&b, act(A, set("thing 1", "int.a", 9)))
        .unwrap_err();
    assert!(said.contains("another pack has priority"), "{said}");
    assert!(w.over(&b).files().unwrap().is_empty());
    // What the other pack says nothing of is changed as ever.
    assert_eq!(w.act_on(&b, act(A, set("thing 1", "int.b", 9))), Ok(true));
    let v: View<'_> = w.over(&b);
    let item = v.item("thing 1").unwrap();
    assert_eq!(
        v.state(item, 1)
            .get(v.name_id("int.b").unwrap())
            .map(|f| v.value(f.value).to_toml()),
        Some(9.into())
    );
}

/// [`months`], and after them a month that a known world pins, which has the base's things as the
/// second month leaves them.
fn on_file() -> (Scratch, Annals) {
    const C: &str = "2001-03-on-file";
    let (s, _) = months();
    let world = std::fs::read_to_string(s.path().join("world.toml")).unwrap();
    let list = format!("lineage = [\"{A}\", \"{B}\", \"{C}\"]");
    let was = format!("lineage = [\"{A}\", \"{B}\"]");
    s.put("world.toml", &world.replace(&was, &list));
    s.put(
        &format!("patches/{C}/patch.toml"),
        &format!("format_version = 1\nid = \"{C}\"\ntitle = \"On File\"\ndate = \"2001-03-01\"\nafter = \"{B}\"\npacks = []\n"),
    );
    s.put(
        &format!("patches/{C}/checkpoint.toml"),
        "source = \"KNOWN\"\nrevision = \"1\"\n",
    );
    s.put(
        &format!("known/{C}/rows.toml"),
        "[[thing]]\nid = 1\nname = \"Sword\"\nint.a = 5\nint.b = 1\n",
    );
    let a = open(&s);
    (s, a)
}

#[test]
fn a_pack_of_edits_gives_way_to_a_world_on_file_by_one_line_for_all_of_it() {
    const DRIFT: &str = "patches/2001-03-on-file/drift.toml";
    let line = "[[drift]]\npack = \"a-new-year-edits\"\ntake = \"snapshot\"\n";
    let (s, a) = on_file();
    let mut w = Work::by("someone");
    let like = |item: &str| What::Make {
        item: item.into(),
        like: Some("thing 1".into()),
        fields: Vec::new(),
    };
    for what in [
        set("thing 1", "int.a", 7),
        set("thing 1", "int.b", 8),
        like("thing 4"),
        like("thing 5"),
    ] {
        assert_eq!(w.act_on(&a, act(A, what)), Ok(true));
    }
    let reads = |r: &dyn Fn(&str, usize) -> Option<i64>, at: usize| {
        ["int.a", "int.b"].map(|f| r(f, at)).to_vec()
    };
    let of = |v: &View<'_>, item: &str, field: &str, at: usize| -> Option<i64> {
        let s = v.state(v.item(item)?, at);
        v.value(s.get(v.name_id(field)?)?.value).int()
    };
    let v = w.over(&a);
    let sword = |f: &str, at: usize| of(&v, "thing 1", f, at);
    assert_eq!(reads(&sword, 2), [Some(7), Some(8)]);
    assert_eq!(reads(&sword, 3), [Some(5), Some(1)]);
    assert!(!v.state(v.item("thing 4").unwrap(), 3).present);
    // Four things of the pack disagree with the known world, and one line says it of all.
    let told = files(&s, &a, &w);
    assert!(told[DRIFT].contains(line), "{}", told[DRIFT]);
    assert_eq!(told[DRIFT].matches("[[drift]]").count(), 1);
    // What is to hold past it is said of that alone.
    let hold = What::Hold {
        item: "thing 1".into(),
        field: Some("int.b".into()),
    };
    assert_eq!(w.act_on(&a, act(A, hold)), Ok(true));
    let told = files(&s, &a, &w);
    assert!(told[DRIFT].contains(line), "{}", told[DRIFT]);
    let kept = "[[drift]]\nitem = \"thing 1\"\nfield = \"int.b\"\ntake = \"keep\"\n";
    assert!(told[DRIFT].contains(kept), "{}", told[DRIFT]);
    assert_eq!(told[DRIFT].matches("[[drift]]").count(), 2);
    let b = saved(&s, &a, &w);

    // More of the same, in the next piece of work: the line is there already.
    let mut next = Work::by("someone else");
    assert_eq!(
        next.act_on(&b, act(A, set("thing 1", "int.c", 9))),
        Ok(true)
    );
    assert!(!files(&s, &b, &next).contains_key(DRIFT));
    // All of it changed back but one thing, which needs the line still; then nothing does.
    let out = |item: &str| What::TakeOut { item: item.into() };
    let mut back = Work::by("someone else");
    for what in [
        set("thing 1", "int.a", 5),
        set("thing 1", "int.b", 1),
        out("thing 4"),
    ] {
        assert_eq!(back.act_on(&b, act(A, what)), Ok(true));
    }
    let drift = |w: &Work| w.over(&b).files().unwrap()[&s.path().join(DRIFT)].clone();
    let told = drift(&back).unwrap();
    assert!(told.contains(line), "{told}");
    assert_eq!(told.matches("[[drift]]").count(), 1);
    assert_eq!(back.act_on(&b, act(A, out("thing 5"))), Ok(true));
    assert_eq!(drift(&back), None);
}

/// What people write is credited to whoever the world is of: the author its file names, else its
/// newest month's. A world whose newest month names nobody, though the packs it began from name
/// theirs, is credited to nobody, and so is a player's copy of a release.
#[test]
fn what_people_write_is_credited_to_the_worlds_own_author_or_to_nobody() {
    let credited = |change: &dyn Fn(&Scratch)| {
        let (s, _) = months();
        change(&s);
        let a = open(&s);
        let mut w = Work::by("");
        assert_eq!(w.act_on(&a, act(A, set("thing 1", "int.a", 7))), Ok(true));
        let told = files(&s, &a, &w);
        let has = |end: &str| {
            let (_, text) = told.iter().find(|(p, _)| p.ends_with(end)).expect(end);
            ["The World", "Ada"].into_iter().find(|n| text.contains(n))
        };
        let by = has("edits/pack.toml");
        assert_eq!(has("edits/thing/001.toml"), by, "the row as its pack");
        by
    };
    let last = format!("patches/{B}/packs/thaw-dated/pack.toml");
    let nobody = |s: &Scratch| s.put(&last, "name = \"thaw-dated\"\nversion = \"0.1.0\"\n");
    assert_eq!(credited(&|_| ()), Some("The World"));
    assert_eq!(credited(&nobody), None);
    assert_eq!(credited(&|s| s.put(MADE_FROM, "world = \"w\"\n")), None);
    let named = |s: &Scratch| {
        nobody(s);
        s.put(MADE_FROM, "world = \"w\"\n");
        s.put(
            "world.toml",
            &format!("format_version = 1\nname = \"w\"\nauthors = [\"Ada\"]\npacks = [\"base\"]\nlineage = [\"{A}\", \"{B}\"]\n"),
        );
    };
    assert_eq!(credited(&named), Some("Ada"));
}
