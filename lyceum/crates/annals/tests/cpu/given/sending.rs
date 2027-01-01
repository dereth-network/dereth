//! What a world says to whoever changes it, and what goes out or into its files.

use std::path::PathBuf;

use lyceum_annals::change::{About, Change, Terms};
use lyceum_annals::repository::{home, Home, License};
use lyceum_annals::save::{write, Files};
use lyceum_annals::tell::Told;
use lyceum_annals::{Turn, What, Work};

use crate::changes::works::{at, set, small};
use crate::scratch::Scratch;
use crate::world::drafts::open;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn a_world_says_its_terms_and_where_a_change_goes() {
    let s = Scratch::new("terms");
    let world = s.path().join("world.toml");
    assert_eq!(home(&world), Home::default());
    s.put("world.toml", "key = \"a-world\"\ntitle = \"A World\"\n");
    s.put(
        "LICENSE",
        "      GNU AFFERO GENERAL PUBLIC LICENSE\n   Version 3, 19 November 2007\n\n Everyone\n",
    );
    let is = home(&world);
    let license = is.license.clone().unwrap();
    assert_eq!((&*is.key, &*license.id), ("a-world", "AGPL-3.0"));
    assert_eq!(is.title, "A World");
    assert_eq!((is.form.clone(), is.commit.clone()), (None, None));
    assert!(Terms::of(&is)
        .text
        .ends_with("under this world's license, the GNU Affero General Public License version 3."));
    // What it says itself stands, and a page is one a browser may be sent to.
    let says = |form: &str| {
        s.put(
            "contributing.toml",
            &format!("form = \"{form}\"\nlicense = {{ id = \"MINE\", name = \"my terms\" }}\n"),
        );
        home(&world)
    };
    let is = says("https://example.org/new");
    let mine = License {
        id: "MINE".to_owned(),
        name: "my terms".to_owned(),
    };
    assert_eq!(is.license, Some(mine));
    assert_eq!(is.form.as_deref(), Some("https://example.org/new"));
    assert_eq!(says("file:///C:/a.exe").form, None);
    // A place on Discord is one there.
    let posts = |at: &str| {
        s.put("contributing.toml", &format!("discord = \"{at}\"\n"));
        home(&world).discord
    };
    let invited = "https://discord.gg/example";
    assert_eq!(posts(invited).as_deref(), Some(invited));
    assert_eq!(posts("https://discord.gg.example.org/a"), None);
    assert_eq!(posts("http://discord.gg/example"), None);
    // A text nobody knows is named by where it is.
    s.put("contributing.toml", "");
    s.put("LICENSE", "Do as you like.\n");
    let l = home(&world).license.unwrap();
    assert_eq!((&*l.id, &*l.name), ("", "the license in its LICENSE file"));
}

#[test]
fn the_commit_a_world_is_checked_out_at_is_read() {
    let s = Scratch::new("commit");
    let world = s.path().join("world.toml");
    let is = || home(&world).commit;
    s.put(".git/HEAD", "ref: refs/heads/landed\n");
    assert_eq!(is(), None);
    s.put(
        ".git/packed-refs",
        &format!(
            "# pack-refs with: peeled\n{} refs/heads/other\n{COMMIT} refs/heads/landed\n",
            "f".repeat(40)
        ),
    );
    assert_eq!(is().as_deref(), Some(COMMIT));
    let newer = "a".repeat(40);
    s.put(".git/refs/heads/landed", &format!("{newer}\n"));
    assert_eq!(is().as_deref(), Some(&*newer));
    s.put(".git/HEAD", COMMIT);
    assert_eq!(is().as_deref(), Some(COMMIT));
    // Checked out a second time, beside: a file says where its own are, and those where the rest.
    s.put(".git/worktrees/two/HEAD", "ref: refs/heads/landed\n");
    s.put(".git/worktrees/two/commondir", "../..\n");
    s.put("two/.git", "gitdir: ../.git/worktrees/two\n");
    let two = home(&s.path().join("two/world.toml")).commit;
    assert_eq!(two.as_deref(), Some(&*newer));
}

#[test]
fn what_goes_out_says_what_it_was_made_on() {
    let home = Home {
        key: "a-world".to_owned(),
        commit: Some(COMMIT.to_owned()),
        ..Home::default()
    };
    let about = About {
        id: "wc-1".to_owned(),
        title: "Bows".to_owned(),
        ..About::default()
    };
    let once = about.sent(&home);
    assert_eq!(
        (once.revision, &*once.id, &*once.world),
        (1, "wc-1", "a-world")
    );
    assert_eq!(once.commit, COMMIT);
    assert!(once.made_with.starts_with("Lyceum "), "{}", once.made_with);
    assert_eq!(once.sent(&home).revision, 2);
    assert!(About::default().sent(&home).id.starts_with("wc-"));
}

#[test]
fn what_goes_out_names_only_whom_the_person_names() {
    let (_s, a) = small();
    let mut w = Work::by("the-name-of-an-account");
    let act = at("2001-02-b", set("thing 1", &[("int.power", Some("11"))]));
    assert_eq!(w.act_on(&a, act), Ok(true));
    let by = |credit: &str| {
        let about = About {
            credit: credit.to_owned(),
            ..About::default()
        };
        let text = Change::of(&a, &w, about).text();
        assert!(!text.contains("the-name-of-an-account"), "{text}");
        let again = Change::of_text(&text).unwrap();
        let by = again.work.get("by").and_then(toml::Value::as_str);
        by.map(str::to_owned)
    };
    assert_eq!(by(""), None);
    assert_eq!(by("Ada").as_deref(), Some("Ada"));
}

/// A value changed, one unset, a list, a thing made and one taken out: the world has none of it
/// before whoever keeps it writes it in, and all of it after.
#[test]
fn a_change_that_was_taken_in_is_known_by_what_came_of_it() {
    let (s, a) = small();
    let mut w = Work::by("");
    let wares = "[{ class = 3 }, { class = 2 }, { class = 1 }, { class = 5 }]";
    let named = Turn {
        field: "name".to_owned(),
        now: Some("Yew Bow".into()),
        ..Turn::default()
    };
    for what in [
        set("thing 1", &[("int.power", Some("11"))]),
        set("thing 2", &[("price", None)]),
        set("thing 4", &[("wares", Some(wares))]),
        What::Make {
            item: "thing 9".to_owned(),
            like: Some("thing 1".to_owned()),
            fields: vec![named],
        },
        What::TakeOut {
            item: "thing 5".to_owned(),
        },
    ] {
        assert_eq!(
            w.act_on(&a, at("2001-02-b", what.clone())),
            Ok(true),
            "{what:?}"
        );
    }
    let file = Change::of(&a, &w, About::default()).file().unwrap();
    let sent = Change::read(&file).unwrap();
    assert_eq!(sent.landed(&a), (0, 5));
    write(&w.over(&a).files().unwrap()).unwrap();
    let there = open(&s);
    assert_eq!(sent.landed(&there), (5, 5));
    // That it is there already is nothing anyone has to look at.
    assert_eq!(sent.over(&there).unwrap().otherwise, []);
    // Someone changes one of them once more.
    let mut again = Work::by("");
    let act = at("2001-02-b", set("thing 1", &[("int.power", Some("14"))]));
    assert_eq!(again.act_on(&there, act), Ok(true));
    write(&again.over(&there).files().unwrap()).unwrap();
    assert_eq!(sent.landed(&open(&s)), (4, 5));
}

#[test]
fn files_are_written_all_or_none() {
    let s = Scratch::new("whole");
    s.put("one.toml", "one\n");
    s.put("gone.toml", "gone\n");
    // A folder is where a file should go: that one can't be put there.
    s.put("block/inside.toml", "inside\n");
    let at = |name: &str| s.path().join(name);
    let mut files: Files = [
        ("one.toml", Some("another\n")),
        ("new/two.toml", Some("two\n")),
        ("gone.toml", None),
        ("block", Some("no\n")),
    ]
    .into_iter()
    .map(|(p, t)| (at(p), t.map(str::to_owned)))
    .collect();
    let read = |name: &str| std::fs::read_to_string(at(name)).ok();
    let e = write(&files).unwrap_err();
    assert!(e.contains("block"), "{e}");
    assert_eq!(read("one.toml").as_deref(), Some("one\n"));
    assert_eq!(read("gone.toml").as_deref(), Some("gone\n"));
    assert_eq!(read("new/two.toml"), None);
    let left = |dir: PathBuf| -> Vec<String> {
        let all = std::fs::read_dir(dir).unwrap();
        let mut all: Vec<String> = all
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    };
    // Nor does the folder stay that was made for one of them.
    assert_eq!(left(at("")), ["block", "gone.toml", "one.toml"]);
    files.remove(&at("block"));
    write(&files).unwrap();
    assert_eq!(read("one.toml").as_deref(), Some("another\n"));
    assert_eq!(
        (read("new/two.toml").as_deref(), read("gone.toml")),
        (Some("two\n"), None)
    );
    assert_eq!(left(at("")), ["block", "new", "one.toml"]);
}

#[test]
fn a_change_without_a_reason_is_named() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    for (thing, n) in [("thing 1", "11"), ("thing 2", "12")] {
        let act = at("2001-02-b", set(thing, &[("int.power", Some(n))]));
        assert_eq!(w.act_on(&a, act), Ok(true));
    }
    let mut why = w.reason();
    why.text = "It hit too hard".to_owned();
    w.explain(0, "", &why);
    let unsaid = |w: &Work| Told::of(&a, w, &[], &[]).unsaid();
    assert_eq!(unsaid(&w), [1]);
    let text = Told::of(&a, &w, &[], &[]).markdown(&About::default());
    assert_eq!(text.matches("No reason given.").count(), 1, "{text}");
    // A reason for all of it is one for each.
    w.say(why);
    assert!(unsaid(&w).is_empty());
}
