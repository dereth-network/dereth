//! Behaviour: none (checks the world builder's inspector fields: every field of a placed row shown, each read as its row writes it and set as the row reads it)

use athenaeum_foundry::fields::{self, Control, ELSEWHERE};
use athenaeum_foundry::Session;
use yalain_world_db::layer::Base;
use yalain_world_db::rows::{Gate, Row, FIELDS};

use crate::{dir, store, world_files};

const PORTAL: &str = "object s-5c@77B8";
const CAMP: &str = "camp c-4586@77B8";

/// A base whose places include one of a row of like rooms.
fn with_a_room_row() -> Session {
    let mut files = crate::base_files();
    let places = files.get_mut("seed/server/places.toml").unwrap();
    places.push_str(
        r#"
[[place]]
key = "barracks-2"
cell = 0x77B80105
at = [10.0, 12.0, 0.5]
row = "barracks"
holds = 0x77B80106
prov = { from = "capture", evidence = "TEST-PLACES", ref = "p:2", confidence = "high" }
"#,
    );
    let base = Base::new(&files).expect("the base reads");
    let world = world_files();
    Session::new(dir(), Box::new(store(&world)), world, base, None).expect("a session")
}

fn row(s: &Session, item: &str) -> Row {
    s.entry(item).expect("the row").row.row.clone()
}

/// Every field the format gives an object, a camp, a place or a clearing is one the inspector
/// shows, or one with a control of its own; and the inspector shows no field the format lacks.
#[test]
fn every_field_of_a_placed_row_is_shown_by_the_inspector_or_a_control_of_its_own() {
    let s = with_a_room_row();
    let mut seen = 0;
    for item in [PORTAL, CAMP, "place barracks-2"] {
        let r = row(&s, item);
        let kind = r.kind();
        let format = FIELDS.iter().find(|(k, _)| *k == kind).unwrap().1;
        let shown: Vec<&str> = fields::of(&r).iter().map(|f| f.name).collect();
        for f in format {
            assert!(
                shown.contains(f) || ELSEWHERE.contains(f),
                "[[{kind}]] {f} is not shown"
            );
        }
        for f in &shown {
            assert!(format.contains(f), "[[{kind}]] has no field {f}");
        }
        seen += 1;
    }
    // A clearing's shape is a radius or a size, each shown for its own shape.
    let format = FIELDS.iter().find(|(k, _)| *k == "clearing").unwrap().1;
    let shown: Vec<&str> = fields::ROUND_CLEARING
        .iter()
        .chain(fields::RECTANGLE_CLEARING)
        .map(|f| f.name)
        .collect();
    for f in format {
        assert!(
            shown.contains(f) || ELSEWHERE.contains(f),
            "[[clearing]] {f}"
        );
    }
    assert_eq!(seen, 3);
}

/// What is typed for a field of words needs no quotes; the rest is TOML as it is typed.
#[test]
fn words_are_typed_without_their_quotes_and_the_rest_as_toml() {
    let s = with_a_room_row();
    let portal = row(&s, PORTAL);
    assert_eq!(fields::toml(&portal, "to", "inn"), "\"inn\"");
    assert_eq!(fields::toml(&portal, "to", "\"inn\""), "\"inn\"");
    assert_eq!(fields::toml(&portal, "to", " "), "");
    assert_eq!(fields::toml(&portal, "min_level", " 20 "), "20");
    assert_eq!(fields::toml(&portal, "name_text", "Old Tom"), "\"Old Tom\"");
    assert_eq!(
        fields::toml(&portal, "name_text", "Tom \"Red\" Lee"),
        "\"Tom \\\"Red\\\" Lee\""
    );
    assert_eq!(fields::text(&portal, "to"), "p-1", "shown without quotes");
    assert_eq!(fields::text(&portal, "template"), "0x4700115B");
    assert_eq!(
        fields::text(&portal, "kind"),
        "\"static\"",
        "a choice's value"
    );
    assert_eq!(fields::text(&portal, "hero"), "", "left out");
    let kind = fields::find(&portal, "kind").unwrap();
    assert!(matches!(
        kind.control,
        Control::Choice {
            optional: false,
            ..
        }
    ));
}

/// A portal's gates are set as the inspector writes them, read back as the server reads them,
/// and taken away.
#[test]
fn a_portals_gates_are_set_read_back_and_taken_away() {
    let mut s = with_a_room_row();
    let quest = 0x8000_01D5;
    for gate in [Gate::Done, Gate::UnderWay, Gate::Phase(3), Gate::Had] {
        s.set(PORTAL, "requires", &fields::gate_toml(quest, gate))
            .unwrap();
        let Row::Object(o) = row(&s, PORTAL) else {
            panic!("an object")
        };
        assert_eq!(o.requires, Some((quest, gate)));
    }
    s.set(PORTAL, "min_level", "20").unwrap();
    s.set(PORTAL, "hero", "true").unwrap();
    s.set(PORTAL, "kingdom", fields::KINGDOMS[1].0).unwrap();
    let r = row(&s, PORTAL);
    let Row::Object(o) = &r else {
        panic!("an object")
    };
    assert_eq!(
        (o.min_level, o.hero, o.kingdom),
        (Some(20), true, Some(2)),
        "{o:?}"
    );
    assert_eq!(fields::text(&r, "hero"), "true");
    assert_eq!(fields::text(&r, "kingdom"), "2");
    for f in ["requires", "hero", "kingdom"] {
        s.set(PORTAL, f, "").unwrap();
    }
    let Row::Object(o) = row(&s, PORTAL) else {
        panic!("an object")
    };
    assert_eq!((o.requires, o.hero, o.kingdom), (None, false, None));
    assert!(s.problems().is_empty(), "{:?}", s.problems());
}

/// A camp's name is a string of the install, set as its two ids and read back; how its creatures
/// move is one of the format's words, or their template's when left out.
#[test]
fn a_camps_name_and_how_its_creatures_move_are_set_and_read_back() {
    let mut s = with_a_room_row();
    s.set(CAMP, "name", &fields::name_toml(0x2500_2AFC, 0x2824_938C))
        .unwrap();
    s.set(CAMP, "movement", fields::MOVEMENTS[1].0).unwrap();
    s.set(CAMP, "wanders", "false").unwrap();
    let r = row(&s, CAMP);
    let Row::Camp(c) = &r else { panic!("a camp") };
    let name = c.name.expect("named");
    assert_eq!((name.table, name.string), (0x2500_2AFC, 0x2824_938C));
    assert_eq!(c.moves.kind.map(|k| k.word()), Some("turn-only"));
    assert_eq!(c.moves.wanders, Some(false));
    assert_eq!(
        fields::text(&r, "name"),
        "{ table = 0x25002AFC, string = 0x2824938C }"
    );
    assert!(s.problems().is_empty(), "{:?}", s.problems());
}

/// A place of a row of like rooms, changed in the world, keeps its row and the cell its creature
/// stands in.
#[test]
fn a_place_of_a_row_of_rooms_changed_keeps_its_row() {
    let mut s = with_a_room_row();
    s.set("place barracks-2", "destination", "\"dng_barracks\"")
        .unwrap();
    let r = row(&s, "place barracks-2");
    let Row::Place(p) = &r else { panic!("a place") };
    assert_eq!(p.destination.as_deref(), Some("dng_barracks"));
    assert_eq!(p.row.as_deref(), Some("barracks"));
    assert_eq!(p.holds, Some(0x77B8_0106));
    assert_eq!(fields::text(&r, "row"), "barracks");
    assert_eq!(fields::text(&r, "holds"), "0x77B80106");
}

/// Every field the format gives a kind of pet and a skill's limit is one the Pets window shows,
/// or the one that names its row.
#[test]
fn every_field_of_a_kind_of_pet_is_shown() {
    let mut files = crate::base_files();
    files.insert(
        "seed/server/pets.toml".into(),
        "[[pet]]\neffect = 0x7000092A\ntemplate = 0x47000862\nstays = true\nprov = { from = \"authored\" }\n\n[[pet_limit]]\nskill = 704\nlimits = [{ most = 1, classes = 0x1000 }]\nprov = { from = \"authored\" }\n".into(),
    );
    let base = Base::new(&files).expect("the base reads");
    let world = world_files();
    let s = Session::new(dir(), Box::new(store(&world)), world, base, None).expect("a session");
    assert_eq!(s.pets().len(), 2);
    for l in s.pets() {
        let kind = l.row.kind();
        let format = FIELDS.iter().find(|(k, _)| *k == kind).unwrap().1;
        let shown: Vec<&str> = fields::of(&l.row).iter().map(|f| f.name).collect();
        for f in format {
            assert!(
                shown.contains(f) || ELSEWHERE.contains(f),
                "[[{kind}]] {f} is not shown"
            );
        }
        for f in &shown {
            assert!(format.contains(f), "[[{kind}]] has no field {f}");
        }
    }
    let pet = s.pets().iter().find(|l| l.row.kind() == "pet").unwrap();
    assert_eq!(fields::text(&pet.row, "stays"), "true");
    assert_eq!(fields::text(&pet.row, "template"), "0x47000862");
}

/// A quest that sets every field the format gives a quest.
const EVERY_QUEST_FIELD: &str = r#"[[quest]]
id = 0x800001D5
id_name = "Quest_TestQuest"
state = 0x6F000D40
challenge = 20
duration = 1200.0
timed_phase = 2
retry = 3600.0
cancel_wait = 60.0
xp = 5000
xp_share = 0.05
xp_share_level = 30
xp_least = 100
xp_most = 9000
xp_whole = true
qp = 2
cancellable = false
visible = true
min_level = 10
fails_on_death = true
fails_on_logout = false
fails_on_teleport = true
duration_by_calendar = true
ends_as_given = true
once = true
fellows = false
companion_of = 0x800001D6
prov = { from = "authored" }
"#;

/// Two steps that between them set every field the format gives a step (some fields exclude
/// others: a step that runs out of turn moves no quest, and one that leads somewhere takes no
/// pause), and every kind of requirement.
const EVERY_STEP_FIELD: &str = r#"[[step]]
key = "all-1"
quest = 0x800001D5
needs = 1
trigger = { give = 0x47000862, to = 0x4700334C }
requires = [{ quest = 0x800001D6, phase = 2 }, { quest = 0x800001D7, done = true }, { quest = 0x800001D8, done = false }, { quest = 0x800001D9, free = true }, { quest = 0x800001DA, failed = true }, { event = "fair" }, { tally = "nexi", full = true }, { tally = "nexi", at_least = 2, below = 5 }, { kingdom = "order" }, { act = 0x40000005 }, { craft = [0x6F000691, 0x6F000693], at_least = 200 }, { craft = 0x6F000692, at_least = 100 }, { untraining = true }, { hero = true }, { sequence = "chimes", at = 3 }, { sequence = "bells", done = true }, { fought = "c-4586@77B8" }]
tell = { table = 0x250028B8, string = 0xF6FB186A }
tell_text = "Well done."
update = "advance"
phase = 2
xp = 1000
gives = [0x47000814, 0x47000815]
counts = [2, 1]
gives_one_of = [{ template = 0x47000816, weight = 1 }, { template = 0x47000817, weight = 3 }]
effects = [0x6F001E04]
text = { table = 0x2500293E, string = 0x36D50738 }
recipes = [0x6F0002D6]
skills = [1045]
takes = [0x47000862]
races = [1, 2, 4]
effects_last = true
told_refused = true
effects_quiet = true
effects_spellcraft = 150.0
effects_lasts = 3600.0
fellows = true
wants = 1
least_level = 5
most_level = 50
xp_share = 0.25
transforms = { seconds = 25.59, fx = [0x410004A5, 0x410004B5], behavior = 0x41000120, text = { table = 0x25002BE3, string = 0x2EE20FE4 }, name = 0x9D066C50 }
chance = 0.5
adds = { tally = "nexi", by = 1 }
escort = { template = 0x47003445, icon = 0x06001234, until = 3, far = 40.0, portal_fails = true }
given_effects = [0x6F001E05]
again_after = 3600
pause = 1.5
permissions = { grant = 0xC0000, revoke = 0x1 }
prov = { from = "authored" }

[[step]]
key = "all-2"
quest = 0x800001D5
needs = 2
trigger = { kill = 0x47002224, camp = "c-4586@77B8" }
update = "none"
out_of_turn = true
to = "p-1"
to_fellows = true
prov = { from = "capture", evidence = "TEST-STEPS", ref = "s:2", confidence = "high" }
"#;

/// A database of the base's header with `rows` as its one quest file.
fn quest_files(rows: &str) -> yalain_world_db::Files {
    let mut files = crate::base_files();
    files.retain(|k, _| !k.starts_with("seed/server/"));
    files.insert("seed/server/quests/800001D5.toml".into(), rows.into());
    files
}

/// The quests and steps `rows` read as.
fn read_quests(rows: &str) -> Vec<Row> {
    let db = yalain_world_db::rows::read(&quest_files(rows)).expect("the rows read");
    db.rows()
        .filter(|l| matches!(l.row, Row::Quest(_) | Row::Step(_)))
        .map(|l| l.row.clone())
        .collect()
}

/// Every field the format gives a quest and a step is one the Quests window shows, or one that
/// names its row; and it shows no field the format lacks.
#[test]
fn every_field_of_a_quest_and_its_steps_is_shown() {
    let mut files = crate::base_files();
    files.insert(
        "seed/server/quests/800001D5.toml".into(),
        "[[quest]]\nid = 0x800001D5\nid_name = \"Quest_TestQuest\"\nprov = { from = \"authored\" }\n\n\
         [[step]]\nkey = \"s1\"\nquest = 0x800001D5\nneeds = 0\ntrigger = { use = 0x4700334C }\n\
         update = \"bestow\"\nprov = { from = \"authored\" }\n"
            .into(),
    );
    let base = Base::new(&files).expect("the base reads");
    let world = world_files();
    let s = Session::new(dir(), Box::new(store(&world)), world, base, None).expect("a session");
    assert_eq!(s.quests().len(), 2);
    for l in s.quests() {
        let kind = l.row.kind();
        let format = FIELDS.iter().find(|(k, _)| *k == kind).unwrap().1;
        let shown: Vec<&str> = fields::of(&l.row).iter().map(|f| f.name).collect();
        let elsewhere = fields::elsewhere(&l.row);
        for f in format {
            assert!(
                shown.contains(f) || elsewhere.contains(f),
                "[[{kind}]] {f} is not shown"
            );
        }
        for f in &shown {
            assert!(format.contains(f), "[[{kind}]] has no field {f}");
        }
    }
}

/// Every field a quest and a step show is written as the row has it: a quest and steps setting
/// every field show each one, and written out they read back as the same rows.
#[test]
fn every_field_of_a_quest_and_its_steps_is_written_as_the_row_reads_it() {
    let rows = read_quests(&format!("{EVERY_QUEST_FIELD}\n{EVERY_STEP_FIELD}"));
    assert_eq!(rows.len(), 3);
    for kind in ["quest", "step"] {
        let of_kind: Vec<&Row> = rows.iter().filter(|r| r.kind() == kind).collect();
        for f in fields::of(of_kind[0]) {
            assert!(
                of_kind.iter().any(|r| !fields::text(r, f.name).is_empty()),
                "[[{kind}]] {} is not written",
                f.name
            );
        }
    }
    let mut doc = toml_edit::DocumentMut::new();
    for r in &rows {
        let (kind, table) = match r {
            Row::Quest(q) => ("quest", athenaeum_foundry::toml::quest(q, &q.prov)),
            Row::Step(s) => ("step", athenaeum_foundry::toml::step(s, &s.prov)),
            _ => unreachable!(),
        };
        let mut aot = doc
            .remove(kind)
            .and_then(|i| i.into_array_of_tables().ok())
            .unwrap_or_default();
        aot.push(table);
        doc.insert(kind, toml_edit::Item::ArrayOfTables(aot));
    }
    let written = doc.to_string();
    assert_eq!(read_quests(&written), rows, "{written}");
    let Row::Step(s) = &rows[1] else {
        panic!("a step")
    };
    let step = athenaeum_foundry::toml::step(s, &s.prov);
    assert_eq!(
        step.get("trigger").unwrap().to_string().trim(),
        "{ give = 0x47000862, to = 0x4700334C }"
    );
}

/// A quest and a step of the base, changed in the world, are the world's own rows in its quest's
/// file, marked as a person's where they changed; their names can't change; put back, they are
/// the base's again.
#[test]
fn a_quest_and_its_step_of_the_base_are_changed_in_the_world_and_put_back() {
    let mut files = crate::base_files();
    files.insert(
        "seed/server/quests/800001D5.toml".into(),
        format!(
            "[[quest]]\nid = 0x800001D5\nid_name = \"Quest_TestQuest\"\nprov = {{ from = \"authored\" }}\n\n{}",
            EVERY_STEP_FIELD
                .split("\n[[step]]\n")
                .nth(1)
                .map(|s| format!("[[step]]\n{s}"))
                .unwrap()
        ),
    );
    let base = Base::new(&files).expect("the base reads");
    let world = world_files();
    let mut s = Session::new(dir(), Box::new(store(&world)), world, base, None).expect("a session");
    let quest = "quest 0x800001d5";
    let step = "step 0x800001d5 all-2";
    let row = |s: &Session, item: &str| {
        s.quests()
            .iter()
            .find(|l| yalain_world_db::merge::item_key(l).as_deref() == Some(item))
            .cloned()
            .expect("the row")
    };
    assert_eq!(
        s.quest_layer(&row(&s, quest)),
        athenaeum_foundry::Layer::Base
    );
    s.set(quest, "retry", "3600.0").unwrap();
    s.set(quest, "ends_as_given", "true").unwrap();
    s.set(step, "xp", "250").unwrap();
    assert!(s.problems().is_empty(), "{:?}", s.problems());
    let q = row(&s, quest);
    let Row::Quest(r) = &q.row else {
        panic!("a quest")
    };
    assert_eq!((r.retry, r.ends_as_given), (Some(3600.0), true));
    assert_eq!(q.file, "fill-test/server/quests/800001D5.toml");
    assert_eq!(s.quest_layer(&q), athenaeum_foundry::Layer::Target);
    assert!(s.quest_was(quest).is_some());
    let st = row(&s, step);
    let Row::Step(r) = &st.row else {
        panic!("a step")
    };
    assert_eq!(r.xp, Some(250));
    // Its place is the base's, named with the base's pack.
    assert_eq!(r.to.as_deref(), Some("seed:p-1"));
    assert_eq!(fields::text(&st.row, "to"), "seed:p-1");
    let marked: Vec<&str> = r.prov.fields.keys().map(String::as_str).collect();
    assert_eq!(marked, ["xp"], "only what changed: {:?}", r.prov);
    for (item, field) in [(quest, "id"), (step, "key"), (step, "quest")] {
        assert!(s.set(item, field, "0x800001D6").is_err(), "{field}");
    }
    assert!(s.set(step, "update", "\"sideways\"").is_err());
    assert_eq!(
        row(&s, step).row,
        st.row,
        "a value it can't read changes nothing"
    );
    s.put_back(quest).unwrap();
    s.put_back(step).unwrap();
    assert_eq!(
        s.quest_layer(&row(&s, quest)),
        athenaeum_foundry::Layer::Base
    );
    assert_eq!(
        s.quest_layer(&row(&s, step)),
        athenaeum_foundry::Layer::Base
    );
    assert!(!s
        .files()
        .contains_key("fill-test/server/quests/800001D5.toml"));
}
