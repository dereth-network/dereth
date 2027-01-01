//! A person's changes written into a world's files while others write there too, while the program
//! is stopped, and from a stranger's file: nothing is lost by it, done twice, or written elsewhere.

use std::path::{Path, PathBuf};

use lyceum_annals::own::MADE_FROM;
use lyceum_annals::repository::{whose, Whose, RELEASE};
use lyceum_annals::writing::{forget, resume, Ended};
use lyceum_annals::{
    merges, pieces, repository, Annals, Change, Draft, Read, Schema, Unwritten, View, What, Work,
};

use crate::changes::works::{at, reads, rule, set, small};
use crate::scratch::Scratch;
use crate::world::drafts::open;

/// What `item`'s field reads in the world of `a` by itself.
fn says(a: &Annals, item: &str, field: &str, at: usize) -> Option<String> {
    let draft = Draft::default();
    reads(
        &View {
            annals: a,
            draft: &draft,
        },
        item,
        field,
        at,
    )
}

const FIRST: &str = "2001-01-first";
const SECOND: &str = "2001-02-second";

/// A world whose months a program wrote: what a person changes goes in packs of their own.
fn two_months() -> (Scratch, Annals) {
    let s = Scratch::new("writes");
    let lineage = format!("lineage = [\"{FIRST}\", \"{SECOND}\"]");
    s.put(
        "world.toml",
        &format!("format_version = 1\nname = \"m\"\npacks = [\"base\"]\n{lineage}\n"),
    );
    let pack = |name: &str| {
        format!(
            "name = \"{name}\"\nprov = {{ from = \"source\", source = \"x\", revision = \"1\" }}\n"
        )
    };
    s.put("base/pack.toml", &pack("base"));
    let base = "[[thing]]\nid = 1\nname = \"Sword\"\nint.a = 1\n\
        [[thing]]\nid = 2\nname = \"Shield\"\nint.a = 1\n";
    s.put("base/rows.toml", base);
    let first = "[[thing]]\nid = 1\nint.a = 2\n[[thing]]\nid = 2\nint.a = 2\n";
    for (id, after, rows) in [
        (FIRST, "", first),
        (SECOND, FIRST, "[[thing]]\nid = 3\nint.a = 2\n"),
    ] {
        let (month, name) = (&id[..7], &id[8..]);
        s.put(
            &format!("patches/{id}/patch.toml"),
            &format!(
                "format_version = 1\nid = \"{id}\"\ntitle = \"{id}\"\ndate = \"{month}-01\"\n\
                 after = \"{after}\"\npacks = [\"{name}\"]\n"
            ),
        );
        let dir = format!("patches/{id}/packs/{name}");
        s.put(&format!("{dir}/pack.toml"), &pack(name));
        s.put(&format!("{dir}/rows.toml"), rows);
    }
    let a = open(&s);
    (s, a)
}

fn does(a: &Annals, month: &str, what: What) -> Work {
    let mut w = Work::by("somebody");
    assert_eq!(w.act_on(a, at(month, what)), Ok(true));
    w
}

fn note(s: &Scratch) -> PathBuf {
    s.path().join("own.writing")
}

/// Behaviour: edit-content.save.what-someone-else-wrote-meanwhile-is-never-overwritten
#[test]
fn what_someone_else_wrote_meanwhile_is_never_written_over() {
    // Of another thing in the same month, and of the same thing in the month before.
    let nine = [("int.a", Some("9"))];
    for (theirs, mine) in [
        (
            (FIRST, set("thing 2", &nine)),
            (FIRST, set("thing 1", &nine)),
        ),
        (
            (
                FIRST,
                What::TakeOut {
                    item: "thing 1".into(),
                },
            ),
            (SECOND, set("thing 1", &nine)),
        ),
    ] {
        let (s, a) = two_months();
        let theirs = does(&a, theirs.0, theirs.1);
        let mine = does(&a, mine.0, mine.1);
        theirs
            .over(&a)
            .write(&note(&s))
            .expect("the world is as it was read");
        let now = files(s.path());
        assert_eq!(mine.over(&a).write(&note(&s)), Err(Unwritten::Moved));
        assert_eq!(files(s.path()), now);
        // Over the world as it is now both are in, and the month names one pack of theirs once.
        let b = open(&s);
        let (mine, _) = Work::read(&b, &mine.text()).expect("a piece of work");
        if mine.refused(0).is_none() {
            mine.over(&b).write(&note(&s)).expect("it was just read");
        }
        assert!(open(&s).is_as_read());
        let patch = std::fs::read_to_string(s.path().join(format!("patches/{FIRST}/patch.toml")));
        let patch = patch.expect("the month's file");
        assert!(
            patch.contains(r#"packs = ["first", "first-edits"]"#),
            "{patch}"
        );
    }
}

/// Every file under `dir` but notes, and what it holds.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).expect("a folder") {
            let p = e.expect("a file").path();
            if p.is_dir() {
                todo.push(p);
            } else if p.extension().is_none_or(|e| e != "writing") {
                let b = std::fs::read(&p).expect("a file");
                out.push((p, b));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn a_world_is_as_it_was_read_until_a_file_of_it_is_another() {
    let (s, a) = two_months();
    assert!(a.is_as_read());
    // Notes and the like are no part of what it says.
    s.put(&format!("patches/{FIRST}/NOTES.md"), "What was found");
    assert!(a.is_as_read());
    for file in ["patches/2001-02-second/features.toml", "base/more.toml"] {
        let a = open(&s);
        s.put(file, "# nothing\n");
        assert!(!a.is_as_read(), "{file}");
    }
}

/// Writing that stops after any number of its files is written to the end by whoever comes next, and
/// what was written isn't done again.
#[test]
fn writing_that_was_stopped_is_ended() {
    let double = || {
        let r = rule("of = 'has:int.power'\ndo = [{ reckon = 'int.power', times = 2.0 }]");
        What::Several(vec![
            What::Rule(r),
            set("thing 3", &[("price", Some("1.5"))]),
        ])
    };
    let all = {
        let (s, a) = small();
        let w = does(&a, "2001-01-a", double());
        w.over(&a).write(&note(&s)).expect("written").len()
    };
    for stopped in 0..=all {
        let (s, a) = small();
        let w = does(&a, "2001-01-a", double());
        let power = reads(&w.over(&a), "thing 2", "int.power", 4);
        let before = files(s.path());
        let wrote = w.over(&a).write(&note(&s)).expect("written");
        let after = files(s.path());
        // As if only the first of them had been written.
        for path in wrote.keys().skip(stopped) {
            match before.iter().find(|f| f.0 == *path) {
                Some((_, b)) => std::fs::write(path, b).expect("a file"),
                None => std::fs::remove_file(path).expect("a file"),
            }
        }
        let ended = resume(&note(&s), s.path()).expect("it can be ended");
        if stopped == 0 {
            // Nothing was written, and nothing is noted any more: the work is still to be done.
            assert_eq!(ended, Some(Ended::Nothing));
            assert_eq!(files(s.path()), before);
            assert_eq!(resume(&note(&s), s.path()), Ok(None));
            continue;
        }
        assert_eq!(ended, Some(Ended::Written(Vec::new())), "after {stopped}");
        assert_eq!(files(s.path()), after);
        assert_eq!(says(&open(&s), "thing 2", "int.power", 4), power);
        // It is known to be in until somebody has seen to the work.
        assert_eq!(
            resume(&note(&s), s.path()),
            Ok(Some(Ended::Written(Vec::new())))
        );
        forget(&note(&s));
        assert_eq!(resume(&note(&s), s.path()), Ok(None));
    }
}

/// Work in the first month and in the second.
fn in_both(a: &Annals) -> Work {
    let mut w = does(a, FIRST, set("thing 1", &[("int.a", Some("9"))]));
    let second = at(SECOND, set("thing 3", &[("int.a", Some("9"))]));
    assert_eq!(w.act_on(a, second), Ok(true));
    w
}

/// Work that writes in two files, both of which are there, in the world of [`small`].
fn in_two_files(a: &Annals) -> Work {
    let mut w = does(a, "2001-03-c", set("thing 1", &[("int.power", Some("9"))]));
    let other = at("2001-04-d", set("thing 6", &[("int.skill", Some("9"))]));
    assert_eq!(w.act_on(a, other), Ok(true));
    w
}

#[test]
fn what_someone_else_wrote_since_is_left_as_it_is_and_named() {
    let (s, a) = small();
    let wrote = in_two_files(&a).over(&a).write(&note(&s)).expect("written");
    let path = wrote.keys().next().expect("a file").clone();
    std::fs::write(&path, "# somebody else's\n").expect("a file");
    assert_eq!(
        resume(&note(&s), s.path()),
        Ok(Some(Ended::Written(vec![path.clone()])))
    );
    let text = std::fs::read_to_string(&path).expect("a file");
    assert_eq!(text, "# somebody else's\n");
}

/// Where no file is as the work left it nothing says that it was ever written, and it is still to
/// be done.
#[test]
fn work_none_of_which_is_there_was_not_written() {
    let (s, a) = small();
    let wrote = in_two_files(&a).over(&a).write(&note(&s)).expect("written");
    for path in wrote.keys() {
        std::fs::write(path, "# somebody else's\n").expect("a file");
    }
    assert_eq!(resume(&note(&s), s.path()), Ok(Some(Ended::Nothing)));
    assert!(!note(&s).exists());
}

/// The world has another name when the program is started again, after it was stopped while it
/// wrote: what was written is ended there, and what wasn't is still to be done.
#[test]
fn writing_that_was_stopped_is_ended_where_the_world_is_by_then() {
    for stopped in 0..=2 {
        let (s, a) = small();
        let before = files(s.path());
        let own = Scratch::new("writes-own");
        let note = own.path().join("own.writing");
        let wrote = in_two_files(&a).over(&a).write(&note).expect("written");
        assert_eq!(wrote.len(), 2, "both are files that are there");
        let now = |root: &Path| {
            let all = files(root).into_iter();
            let within = |p: PathBuf| p.strip_prefix(root).expect("in the world").to_owned();
            all.map(|(p, b)| (within(p), b)).collect::<Vec<_>>()
        };
        let after = now(s.path());
        for path in wrote.keys().skip(stopped) {
            let (_, was) = before.iter().find(|f| f.0 == *path).expect("it was there");
            std::fs::write(path, was).expect("a file");
        }
        let moved = own.path().join("moved");
        std::fs::rename(s.path(), &moved).expect("another name");
        let ended = resume(&note, &moved).expect("it can be ended");
        if stopped == 0 {
            assert_eq!(ended, Some(Ended::Nothing));
        } else {
            assert_eq!(ended, Some(Ended::Written(Vec::new())));
            assert_eq!(now(&moved), after, "after {stopped}");
        }
        // Where there is no world nothing is ended.
        std::fs::write(&note, "{}").expect("a note");
        assert!(resume(&note, s.path()).is_err() && note.exists());
    }
}

/// What a merge wrote is put back, also in new files and folders, as long as nobody has written
/// there since.
#[test]
fn a_merge_is_taken_back_while_its_files_are_as_it_left_them() {
    let own = Scratch::new("merges-own");
    let folder = own.path();
    for new in [false, true] {
        let (s, a) = if new { two_months() } else { small() };
        let (before, folders) = (files(s.path()), dirs(s.path()));
        let why = merges::can_undo(folder, "it", s.path());
        assert_eq!(why, Err("Only the latest merges can be undone.".to_owned()));
        std::fs::create_dir_all(folder.join("work")).expect("a folder");
        let w = if new { in_both(&a) } else { in_two_files(&a) };
        let wrote = w.over(&a).write(&pieces::note(folder, "it"));
        let wrote = wrote.expect("written");
        merges::keep(folder, "it").expect("kept");
        assert!(!pieces::note(folder, "it").exists());
        assert_eq!(merges::can_undo(folder, "it", s.path()), Ok(()));
        // Not while someone else's are in one of them.
        let path = wrote.keys().next().expect("a file");
        let text = std::fs::read(path).expect("a file");
        std::fs::write(path, "# somebody else's\n").expect("a file");
        let now = files(s.path());
        let why = merges::can_undo(folder, "it", s.path()).expect_err("it can't be");
        assert!(why.ends_with(" has changed since."), "{why}");
        assert!(merges::undo(folder, "it", s.path()).is_err());
        assert_eq!(files(s.path()), now);
        std::fs::write(path, text).expect("a file");
        merges::undo(folder, "it", s.path()).expect("it can be");
        assert_eq!(files(s.path()), before);
        assert_eq!(dirs(s.path()), folders, "a folder made for it goes too");
        merges::undone(folder, "it");
        assert!(merges::can_undo(folder, "it", s.path()).is_err());
        assert!(!pieces::undoing(folder, "it").exists());
    }
}

/// Every folder under `dir`.
fn dirs(dir: &Path) -> Vec<PathBuf> {
    let (mut out, mut todo) = (Vec::new(), vec![dir.to_owned()]);
    while let Some(d) = todo.pop() {
        let there = std::fs::read_dir(&d).expect("a folder").flatten();
        todo.extend(there.map(|e| e.path()).filter(|p| p.is_dir()));
        out.push(d);
    }
    out.sort();
    out
}

/// A file that can't be written leaves the world as it was, with no folder nobody asked for.
#[test]
fn a_world_that_cant_be_written_is_as_it_was() {
    let (s, a) = two_months();
    let w = in_both(&a);
    // A folder has the name of a file that is to be written.
    let files_of = w.over(&a).files().expect("what is to be written");
    let last = files_of.keys().last().expect("a file");
    let there = last.with_extension("toml.part");
    std::fs::create_dir_all(&there).expect("a folder");
    let (before, folders) = (files(s.path()), dirs(s.path()));
    let why = w.over(&a).write(&note(&s));
    assert!(matches!(why, Err(Unwritten::Failed(_))), "{why:?}");
    assert_eq!((files(s.path()), dirs(s.path())), (before, folders));
    assert!(!note(&s).exists());
}

#[test]
fn work_that_says_nothing_new_isnt_written() {
    let (s, a) = small();
    let none = Work::by("somebody");
    assert!(matches!(
        none.over(&a).write(&note(&s)),
        Err(Unwritten::Failed(_))
    ));
    assert!(!note(&s).exists());
}

/// A world whose rows are in files called after a word of theirs, as some of the real ones are.
fn by_word(s: &Scratch) -> Annals {
    const SCHEMA: &str = r#"{ "rows": { "script": { "item": "script {name:lower}",
        "file": "scripts/{name:lower}.toml", "key": ["name"],
        "fields": { "name": "text", "tiers": "int" } } } }"#;
    s.put(
        "w/world.toml",
        "format_version = 1\nname = \"m\"\npacks = [\"base\"]\nlineage = []\n",
    );
    s.put("w/base/pack.toml", "name = \"base\"\n");
    s.put(
        "w/base/scripts/a.toml",
        "[[script]]\nname = \"a\"\ntiers = 1\n",
    );
    let lineage = repository::lineage(&s.path().join("w/world.toml")).expect("a world");
    let schema = Schema::of_text(SCHEMA).expect("a schema");
    Annals::open(&lineage, schema, None, &|_| Err("none".into())).expect("it opens")
}

/// Behaviour: edit-content.review.a-received-change-writes-only-inside-the-world
#[test]
fn a_strangers_change_writes_in_the_worlds_folder_and_nowhere_else() {
    let s = Scratch::new("elsewhere");
    let a = by_word(&s);
    s.put("elsewhere/precious.toml", "[[script]]\nname = \"mine\"\n");
    let before = files(s.path());
    let to = s.path().join("elsewhere/new").display().to_string();
    let makes = |name: &str| {
        let text = format!(
            "format = 1\n[[act]]\nmonth = \"base\"\n[act.make]\nitem = 'script {name}'\n\
             [[act.make.fields]]\nfield = \"tiers\"\nnow = 7\n"
        );
        let change = Change::read(text.as_bytes()).expect("a change");
        let work = change.over(&a).expect("it can be done").work;
        work.over(&a).write(&note(&s))
    };
    for name in [
        "../../../elsewhere/precious",
        r"..\..\..\elsewhere\new",
        &to,
        &to.replace('\\', "/"),
        "a/../../b",
        "nul",
        "com1.x",
        "a:b",
    ] {
        assert!(makes(name).is_err(), "{name}");
        assert_eq!(files(s.path()), before, "{name}");
    }
    makes("another one").expect("a name like any other");
    assert!(s.path().join("w/base/scripts/another one.toml").is_file());
}

#[test]
fn a_world_whose_packs_are_elsewhere_isnt_written_there() {
    let s = Scratch::new("packs-elsewhere");
    s.put(
        "w/world.toml",
        "format_version = 1\nname = \"m\"\npacks = [\"../elsewhere\"]\nlineage = []\n",
    );
    s.put("elsewhere/pack.toml", "name = \"elsewhere\"\n");
    s.put("elsewhere/rows.toml", "[[thing]]\nid = 1\nint.a = 1\n");
    let schema = Schema::of_text(crate::toy::SCHEMA).expect("a schema");
    // Not opened at all, or not written to.
    let Ok(lineage) = repository::lineage(&s.path().join("w/world.toml")) else {
        return;
    };
    let Ok(a) = Annals::open(&lineage, schema, None, &|_| Err("none".into())) else {
        return;
    };
    let before = files(s.path());
    let w = does(&a, "base", set("thing 1", &[("int.a", Some("2"))]));
    assert!(w.over(&a).write(&note(&s)).is_err());
    assert_eq!(files(s.path()), before);
}

#[test]
fn a_world_that_names_a_pack_twice_says_so() {
    let (s, _) = two_months();
    let path = s.path().join(format!("patches/{FIRST}/patch.toml"));
    let text = std::fs::read_to_string(&path).expect("the month's file");
    let twice = text.replace("packs = [\"first\"]", "packs = [\"first\", \"first\"]");
    std::fs::write(&path, twice).expect("the month's file");
    let schema = Schema::of_text(crate::toy::SCHEMA).expect("a schema");
    let opened = repository::lineage(&s.path().join("world.toml"))
        .and_then(|l| Annals::open(&l, schema, None, &|_| Err("none".into())));
    let why = opened.expect_err("it can't be told which is meant");
    assert!(why.contains("first"), "{why}");
}

/// A file another program holds for a moment is read the next time.
#[cfg(windows)]
#[test]
fn a_file_that_couldnt_be_read_is_read_the_next_time() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let (s, _) = two_months();
    let cache = s.path().join("cache");
    let open = || {
        let schema = Schema::of_text(crate::toy::SCHEMA).expect("a schema");
        let lineage = repository::lineage(&s.path().join("world.toml")).expect("a world");
        Annals::open(&lineage, schema, Some(&cache), &|_| Err("none".into())).expect("it opens")
    };
    let path = format!("patches/{SECOND}/packs/second/rows.toml");
    let mut alone = std::fs::OpenOptions::new();
    let held = alone.read(true).share_mode(0).open(s.path().join(path));
    let without = open();
    assert!(without.item("thing 3").is_none());
    assert_eq!(without.problems.len(), 1, "{:?}", without.problems);
    drop(held);
    let with = open();
    assert!(with.item("thing 3").is_some());
    assert_eq!(with.problems, [""; 0]);
}

#[test]
fn rows_written_as_a_list_in_line_are_changed_like_any_other() {
    let (s, _) = small();
    let path = "patches/2001-04-d/packs/rows/things.toml";
    let line = "# two of them\nthing = [{ id = 6, name = \"Crossbow\", int = { skill = 3 } }, { id = 7 }]\n";
    s.put(path, line);
    let a = open(&s);
    let w = does(&a, "2001-04-d", set("thing 6", &[("int.skill", Some("9"))]));
    w.over(&a).write(&note(&s)).expect("written");
    let b = open(&s);
    assert_eq!(says(&b, "thing 6", "int.skill", 4).as_deref(), Some("9"));
    assert_eq!(
        says(&b, "thing 6", "name", 4).as_deref(),
        Some("\"Crossbow\"")
    );
    assert!(b.item("thing 7").is_some());
    // And taken away, the other stays.
    let w = does(
        &b,
        "2001-04-d",
        What::TakeOut {
            item: "thing 7".into(),
        },
    );
    w.over(&b).write(&note(&s)).expect("written");
    let c = open(&s);
    assert!(says(&c, "thing 6", "int.skill", 4).is_some());
    assert!(!c.item("thing 7").is_some_and(|i| c.state(i, 4).present));
}

#[test]
fn a_list_longer_than_any_there_is_is_refused_at_once() {
    let of = |n: &str| vec![n; 30_000].join(",");
    let text = format!(
        "format = 1\n[[act]]\nmonth = \"2001-01-a\"\n[act.set]\nitem = \"thing 4\"\n\
         [[act.set.fields]]\nfield = \"wares\"\nwas = [{}]\nnow = [{}]\n",
        of("1"),
        of("2")
    );
    let (_s, a) = small();
    let read = Change::read(text.as_bytes()).and_then(|c| c.over(&a).map(|_| ()));
    assert!(read.is_err_and(|why| why.contains("20000 entries")));
}

#[test]
fn nothing_is_written_into_an_official_release_and_it_is_ones_own_once_it_says_so() {
    let (s, a) = two_months();
    let world = s.path().join("world.toml");
    assert_eq!(whose(&world), Whose::Unsaid);
    s.put(".dereth-fetched.json", "{ \"release\": \"v0.3.0\" }");
    assert_eq!(whose(&world), Whose::Release);
    let mine = does(&a, FIRST, set("thing 1", &[("int.a", Some("9"))]));
    let before = files(s.path());
    assert_eq!(
        mine.over(&a).write(&note(&s)),
        Err(Unwritten::Failed(RELEASE.to_owned()))
    );
    assert_eq!(files(s.path()), before);
    // A copy of a release, a world that starts from a month of one, and one on land of its own.
    let text = std::fs::read_to_string(&world).unwrap();
    s.put(MADE_FROM, "version = \"v0.3.0\"\n");
    assert_eq!(whose(&world), Whose::Own);
    std::fs::remove_file(s.path().join(MADE_FROM)).unwrap();
    for more in [
        "[from]\nworld = \"../other/world.toml\"\nkey = \"other\"\nmonth = \"base\"\n",
        "[land]\nland_format = 2\n",
    ] {
        s.put("world.toml", &format!("{text}{more}"));
        assert_eq!(whose(&world), Whose::Own, "{more}");
    }
    // What stands on the game's own land, and says so, isn't.
    s.put("world.toml", &format!("{text}[land]\nledger = \"l.tsv\"\n"));
    assert_eq!(whose(&world), Whose::Release);
    s.put("world.toml", &text);
    std::fs::remove_file(s.path().join(".dereth-fetched.json")).unwrap();
    let b = open(&s);
    let mine = does(&b, FIRST, set("thing 1", &[("int.a", Some("9"))]));
    mine.over(&b).write(&note(&s)).expect("written");
}
