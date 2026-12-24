//! Files that aren't what they say they are: refused with a sentence, and never followed.

use std::io::{Cursor, Write as _};

use lyceum_annals::change::{About, Change};
use lyceum_annals::tell::Told;
use lyceum_annals::{Act, What, Work};

use crate::changes::works::{about, at, rule, set, small, table};

/// The change `about` and `work` say.
fn change(about: About, work: &str) -> Change {
    Change {
        about,
        work: table(work),
        came: Vec::new(),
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
        (Change::read(&zip(&[0xFF; 10])), "isn't text"),
        (read(&change(titled, ONE)), "its title is longer than 300"),
        (
            read(&change(about(), &acts(20_001, out))),
            "more than 20,000 changes",
        ),
        (
            read(&change(about(), &acts(301, rules))),
            "more than 300 rules",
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
            "the reason of change 1 is longer than 20,000",
        ),
        (
            Change::read(format!("format = 1\nx = {}", "[".repeat(100_000)).as_bytes()),
            "line 2 doesn't read",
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
    assert!(mine.file().unwrap_err().contains("300 rules"));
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
