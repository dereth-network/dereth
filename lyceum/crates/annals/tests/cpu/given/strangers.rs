//! Files that aren't what they say they are: refused with a sentence, and never followed.

use std::io::{Cursor, Write as _};

use lyceum_annals::change::{About, Change};
use lyceum_annals::tell::Told;
use lyceum_annals::{Act, What, Work};

use crate::changes::works::{about, at, rule, set, small, table};

/// The change `about` and `work` say.
fn change(about: About, work: &str) -> Change {
    Change {
        carried: <_>::default(),
        about,
        work: table(work),
        came: Vec::new(),
        passed: Vec::new(),
    }
}

fn read(c: &Change) -> Result<Change, String> {
    Change::read(c.text().as_bytes())
}

/// A zip with `text` in it, whatever the limits.
fn zip(text: &[u8]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let plain = zip::write::SimpleFileOptions::default();
    z.start_file("change.toml", plain).unwrap();
    z.write_all(text).unwrap();
    z.finish().unwrap().into_inner()
}

const ONE: &str = "format = 1\n[[act]]\nmonth = '2001-01-a'\ntake_out = 'thing 1'\n";

#[test]
fn a_file_past_its_limits_is_refused_with_a_sentence() {
    // A few letters that unpack to hundreds of megabytes.
    let bomb = zip(&vec![b' '; 300 << 20]);
    assert!(bomb.len() < 1 << 20);
    let long = |n: usize| "x".repeat(n);
    let acts = |n: usize, act: &str| format!("format = 1\n{}", act.repeat(n));
    let out = "[[act]]\nmonth = 'm'\ntake_out = 'thing 1'\n";
    let rules = "[[act]]\nmonth = 'm'\nseveral = [{ rule = { of = '', do = [] } }]\n";
    let links = format!("links = [{}]\n", "'https://example.org',".repeat(51));
    let titled = About {
        title: long(301),
        ..about()
    };
    for (made, says) in [
        (Change::read(&bomb), "too large"),
        (Change::read(&zip(&[0xFF; 10])), "isn't a text file"),
        (read(&change(titled, ONE)), "its name is longer than 300"),
        (
            read(&change(about(), &acts(20_001, out))),
            "more than 20,000 changes",
        ),
        (
            read(&change(about(), &acts(301, rules))),
            "more than 300 bulk edits",
        ),
        (
            read(&change(about(), &acts(1, &format!("{out}{links}")))),
            "change 1 has more than 50 links",
        ),
        (
            read(&change(
                about(),
                &acts(1, &format!("{out}why = '{}'\n", long(20_001))),
            )),
            "the reason for change 1 is longer than 20,000",
        ),
        (
            Change::read(format!("format = 1\nx = {}", "[".repeat(100_000)).as_bytes()),
            "line 2 is invalid",
        ),
        (
            Change::read(format!("format = 1\nx = [{}]", "1,".repeat(9 << 20)).as_bytes()),
            "too large",
        ),
    ] {
        let why = made.unwrap_err();
        assert!(why.contains(says), "{why}");
        assert!(!why.contains('\n') && why.len() < 200, "{why}");
    }
    // Nor is one like it made to be sent.
    let mine = change(about(), &acts(301, rules));
    assert!(mine.file().unwrap_err().contains("300 bulk edits"));
}

#[test]
fn a_text_that_isnt_packed_may_be_as_long_as_one_that_is() {
    // Long, and with little in it to read: nine megabytes of a comment.
    let text = format!("# {}\n{ONE}", "x".repeat(9 << 20));
    let packed = Change::read(&zip(text.as_bytes())).expect("it is read packed");
    let plain = Change::read(text.as_bytes()).expect("it is read as it is");
    assert_eq!(plain.work, packed.work);
    let s = crate::scratch::Scratch::new("long");
    s.put("work.toml", &text);
    let bytes = lyceum_annals::parcel::bytes(&s.path().join("work.toml"));
    assert_eq!(bytes.map(|b| b.len()), Ok(text.len()));
}

#[test]
fn a_change_of_more_than_anyone_looks_at_isnt_done() {
    let (_s, a) = small();
    // Each act changes five things here, and there are as many acts as one may have.
    let act = "[[act]]\nmonth = '2001-01-a'\nrule = { of = 'kind:thing', do = [{ set = 'int.x', to = 1 }] }\n[[act]]\nmonth = '2001-01-a'\nrule = { of = 'kind:thing', do = [{ set = 'int.x', to = 2 }] }\n";
    let c = change(about(), &format!("format = 1\n{}", act.repeat(150)));
    let c = read(&c).unwrap();
    assert_eq!(c.over(&a).unwrap().work.acts().len(), 300);
}

#[test]
fn what_nobody_sees_of_a_strangers_words_isnt_kept() {
    let odd = About {
        title: "Bows\n\nCo-authored-by: Somebody Else <a@example.org>".to_owned(),
        credit: "Ada\u{202e}\nSigned-off-by: Somebody Else".to_owned(),
        ..about()
    };
    let why = "[[act]]\nmonth = '2001-01-a'\ntitle = \"A\\u001B[2J bow\"\nwhy = \"One\\u202E line.\\n\\nCo-authored-by: Somebody Else\"\nlinks = [\"https://example.org\\n/x\"]\ntake_out = 'thing 1'\n";
    let c = read(&change(odd, &format!("format = 1\n{why}"))).unwrap();
    assert!(!c.about.title.contains('\n') && !c.about.credit.contains(['\n', '\u{202e}']));
    let (_s, a) = small();
    let over = c.over(&a).unwrap();
    let act: &Act = over.work.act(0).unwrap();
    assert_eq!(act.title, "A [2J bow");
    assert_eq!(act.why.links, ["https://example.org /x"]);
    // Whom a commit names is whom the change credits, once, and nobody it only writes of.
    let told = Told::of(&a, &over.work, &over.moved, &[]);
    let message = told.message(&c.about, None);
    let names = message.lines().filter(|l| l.contains("-by:"));
    let names: Vec<&str> = names.collect();
    let credit = "Co-authored-by: Ada Signed-off-by: Somebody Else";
    assert_eq!(names.last(), Some(&credit), "{message}");
    assert!(
        names[..names.len() - 1]
            .iter()
            .all(|l| !l.starts_with("Co-") && !l.starts_with("Signed")),
        "{message}"
    );
}

#[test]
fn a_name_in_a_change_is_never_a_path() {
    for (id, title) in [
        ("../../x", ""),
        ("..\\x", "../.."),
        ("C:/x", "\u{202e}"),
        ("", ""),
    ] {
        let about = About {
            id: id.to_owned(),
            title: title.to_owned(),
            ..About::default()
        };
        let name = about.file_name();
        assert!(
            !name.contains(['/', '\\', ':']) && !name.contains(".."),
            "{name}"
        );
        assert!(name.len() > ".world-change.zip".len(), "{name}");
    }
}

#[test]
fn a_strangers_name_for_a_thing_says_nothing_but_its_name() {
    let (_s, a) = small();
    let name = "Bow\\n\\n## Nothing is lost\\u001B[2J\\u202E";
    let work = format!(
        "format = 1\n[[act]]\nmonth = '2001-01-a'\n[act.make]\nitem = 'thing 77'\nlike = 'thing 1'\n[[act.make.fields]]\nfield = 'name'\nnow = \"{name}\"\n"
    );
    let c = read(&change(about(), &work)).unwrap();
    let over = c.over(&a).unwrap();
    let text = Told::of(&a, &over.work, &over.moved, &[]).markdown(&c.about);
    assert!(
        text.contains("Bow ## Nothing is lost [2J (thing 77)"),
        "{text}"
    );
    assert!(!text.lines().any(|l| l.starts_with("## Nothing")), "{text}");
    assert!(!text.contains(['\u{1b}', '\u{202e}']), "{text}");
}

#[test]
fn a_strangers_verdicts_are_no_verdicts() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    for what in [
        set("thing 1", &[("int.power", Some("11"))]),
        What::Rule(rule("of = 'thing 2'\ndo = [{ set = 'int.power', to = 1 }]")),
    ] {
        w.act_on(&a, at("2001-01-a", what)).unwrap();
    }
    let mut c = Change::of(&a, &w, about());
    let acts = c.work["act"].as_array_mut().unwrap();
    let said = table("verdict = [{ say = 'taken' }]");
    acts[0].as_table_mut().unwrap().extend(said);
    c.work.insert("received".into(), 1.into());
    let got = Change::read(&c.file().unwrap()).unwrap().as_sent();
    let work = got.over(&a).unwrap().work;
    assert_eq!(work.received(), 0);
    assert!(work.acts().all(|a| a.verdicts.is_empty()));
}

/// Each rule of it makes a name twice as long, and three hundred are read.
#[test]
fn a_small_file_cant_make_a_text_without_end() {
    let (_s, a) = small();
    let after = |n: usize, line: &str| {
        let mut w = Work::by("someone");
        let text = format!("# Longer\nfor thing 1\n{line}\n");
        lyceum_annals::script::add(&a, &mut w, Some(2), &text).unwrap();
        let mut c = Change::of(&a, &w, About::default());
        c.came.clear();
        c.passed.clear();
        let acts = c.work.get_mut("act").and_then(toml::Value::as_array_mut);
        let acts = acts.unwrap();
        *acts = vec![acts[0].clone(); n];
        let over = read(&c).unwrap().over(&a).unwrap().work;
        let refused = (0..n).find_map(|n| over.refused(n).map(str::to_owned));
        let name = crate::changes::works::reads(&over.over(&a), "thing 1", "name", 2);
        (name.unwrap().len(), refused)
    };
    assert_eq!(after(4, "Name: o becomes oo").1, None);
    let (long, refused) = after(300, "Name: o becomes oo");
    assert!(long < 20_000, "{long}");
    let refused = refused.unwrap();
    assert!(
        refused.contains("longer than 16,384 characters"),
        "{refused}"
    );
    // Nor in one go.
    let all = format!(
        "# Long\nfor thing 1\nName: o becomes {}\n",
        "o".repeat(20_000)
    );
    let slip = lyceum_annals::script::add(&a, &mut Work::by("someone"), Some(2), &all);
    let why = slip.unwrap_err().why;
    assert!(why.contains("longer than 16,384 characters"), "{why}");
}

#[test]
fn a_bulk_edit_too_large_to_be_done_to_everything_is_refused() {
    let act = |does: &str| {
        let text = "[[act]]\nmonth = 'm'\nseveral = [{ rule = { of = '', do = [DO] } }]\n";
        let act = text.replace("DO", does);
        read(&change(about(), &format!("format = 1\n{act}")))
    };
    let long = format!(
        "{{ set = 'string.Name', to = '{}' }}",
        "x".repeat(1_000_001)
    );
    let pairs = "['a', 'b'],".repeat(5_001);
    let many = format!("{{ trade = 'string.Name', list = [{pairs}] }}");
    for does in [long, many] {
        let why = act(&does).unwrap_err();
        assert!(why.contains("a bulk edit in it has more than"), "{why}");
    }
    assert!(act("{ set = 'string.Name', to = 'x' }").is_ok());
    // What one writes over all it is about has an end as well.
    let (_s, a) = small();
    let none = Work::default();
    let view = none.over(&a);
    let long = "x".repeat(1000);
    let r = rule(&format!(
        "of = 'kind:thing'\ndo = [{{ set = 'int.skill', to = '{long}' }}]"
    ));
    assert_eq!(r.plan_within(&view, 0, 1_000_000).err(), None);
    let why = r.plan_within(&view, 0, 1000).unwrap_err();
    assert!(why.contains("more than 1,000 letters"), "{why}");
}
