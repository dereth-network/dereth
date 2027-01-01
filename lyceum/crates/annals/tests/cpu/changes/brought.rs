//! The files a pack brings besides its rows, as part of a change: done and undone with it, read back,
//! and written into the world whole or not at all.

use std::collections::BTreeMap;
use std::io::{Cursor, Read as _, Write as _};
use std::path::{Path, PathBuf};

use dereth_artwork::symbol::Kind;
use dereth_pack::borrowed::{Borrowed, PinnedFile, Source};
use lyceum_annals::answer::{Answer, Sent};
use lyceum_annals::brought::{digest, path_of, Borrows, Numbers, Place, Says, Store};
use lyceum_annals::change::{About, Change};
use lyceum_annals::repository::Home;
use lyceum_annals::tell::Told;
use lyceum_annals::writing::{forget, resume, Ended};
use lyceum_annals::{
    merges, pieces, whole as month, Act, Annals, Say, Sum, Unwritten, Verdict, What, Work,
};

use crate::changes::works::{at, reads, set, small};
use crate::scratch::Scratch;
use crate::world::drafts::open;

const MONTH: &str = "2001-02-b";
const LOOK: &str = "records/red_guard.toml";
const PICTURE: &str = "art/red_guard.png";
/// The first number a look of a world's own can have.
const OWN: u32 = 0x1000_086D;

fn text(t: &str) -> Option<Says> {
    Some(Says::Text(t.into()))
}

fn file(path: &str, now: Option<Says>) -> What {
    What::File {
        path: path.into(),
        was: None,
        now,
        numbers: Numbers::new(),
        borrowed: Borrows::new(),
    }
}

fn numbered(path: &str, now: &str, name: &str, n: u32) -> What {
    let of = BTreeMap::from([(name.to_owned(), n)]);
    What::File {
        path: path.into(),
        was: None,
        now: text(now),
        numbers: BTreeMap::from([("clothing".to_owned(), of)]),
        borrowed: Borrows::new(),
    }
}

/// What the files packs bring say with `w` in, by their paths in their packs.
fn brought(a: &Annals, w: &Work) -> Vec<(String, Option<Says>)> {
    let view = w.over(a);
    let all = view.places(usize::MAX).into_iter();
    all.map(|p: Place| (p.path.clone(), view.brought(&p).expect("it can be read")))
        .collect()
}

fn said(path: &str, t: &str) -> (String, Option<Says>) {
    (path.into(), text(t))
}

fn does(a: &Annals, acts: impl IntoIterator<Item = What>) -> Work {
    let mut w = Work::by("somebody");
    for what in acts {
        assert_eq!(w.act_on(a, at(MONTH, what)), Ok(true));
    }
    w
}

/// Every file of the world, but for what people keep of their work.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).expect("a folder") {
            let p = e.expect("a file").path();
            if p == dir.join("kept") {
                continue;
            }
            if p.is_dir() {
                todo.push(p);
            } else {
                let b = std::fs::read(&p).expect("a file");
                out.insert(p, b);
            }
        }
    }
    out
}

/// A folder in the world's for what is kept of the work: its note, and its pictures.
fn kept(s: &Scratch) -> (PathBuf, Store) {
    let folder = s.path().join("kept");
    std::fs::create_dir_all(folder.join("work")).expect("a folder");
    (pieces::note(&folder, "it"), pieces::art(&folder))
}

#[test]
fn a_file_is_done_undone_and_done_again_with_what_uses_it() {
    let (_s, a) = small();
    let both = What::Several(vec![
        numbered(LOOK, "one", "red_guard", 0x1000_0001),
        set("thing 5", &[("int.skill", Some("9"))]),
    ]);
    let mut w = does(&a, [both]);
    let look = |w: &Work| reads(&w.over(&a), "thing 5", "int.skill", 4);
    let before = look(&Work::by("somebody"));
    assert_eq!(brought(&a, &w), [said(LOOK, "one")]);
    assert_eq!(look(&w).as_deref(), Some("9"));
    assert!(w.undo(&a).is_some());
    assert_eq!((brought(&a, &w), look(&w)), (vec![], before.clone()));
    assert!(w.redo(&a).is_some());
    assert_eq!(brought(&a, &w), [said(LOOK, "one")]);
    w.drop_act(&a, 0);
    assert_eq!((brought(&a, &w), look(&w)), (vec![], before));
}

#[test]
fn changes_of_one_file_come_to_one_act_each_undone_by_itself() {
    let (_s, a) = small();
    let mut w = does(
        &a,
        [
            file(LOOK, text("one")),
            file("records/other.toml", text("x")),
            file(LOOK, text("two")),
        ],
    );
    assert_eq!(w.acts().len(), 2);
    let other = said("records/other.toml", "x");
    assert_eq!(brought(&a, &w), [other.clone(), said(LOOK, "two")]);
    assert!(w.undo(&a).is_some());
    assert_eq!(brought(&a, &w), [other.clone(), said(LOOK, "one")]);
    // One that is made and then removed was never there.
    assert_eq!(w.act_on(&a, at(MONTH, file(LOOK, None))), Ok(true));
    assert_eq!((w.acts().len(), brought(&a, &w)), (1, vec![other]));
}

#[test]
fn only_a_change_set_with_files_is_of_the_newer_format_and_it_reads_back() {
    let (_s, a) = small();
    let plain = does(&a, [set("thing 1", &[("int.power", Some("3"))])]);
    assert_eq!(plain.table()["format"].as_integer(), Some(1));
    let sha256 = digest(b"a picture");
    let w = does(
        &a,
        [
            numbered(LOOK, "a = \"\"\"b\"\"\"\n", "red_guard", 0x1000_0001),
            file(PICTURE, Some(Says::Bytes(sha256))),
        ],
    );
    assert_eq!(w.table()["format"].as_integer(), Some(2));
    let (again, moved) = Work::read(&a, &w.text()).expect("a change set");
    assert!(moved.is_empty());
    assert_eq!(brought(&a, &again), brought(&a, &w));
    assert_eq!(again.text(), w.text());
    let next = w.text().replace("format = 2", "format = 4");
    let why = Work::read(&a, &next).map(|_| ()).unwrap_err();
    assert!(why.contains("newer version of Lyceum"), "{why}");
}

/// Where a borrowed look is, whose records have the SHA-256 `sum` there.
fn lent(from: &str, sum: char) -> Borrowed {
    Borrowed {
        from: from.into(),
        named: vec![0x0200_0009, 0x1000_0009],
        commands: None,
        effects: None,
        files: vec![PinnedFile {
            source: Source::Set("last".into()),
            sha256: sum.to_string().repeat(64),
            records: vec![0x0200_0009, 0x1000_0009],
        }],
    }
}

/// The row of a look that is borrowed, with the number of its clothing and where it is.
fn borrows(path: &str, name: &str, n: u32, its: Borrowed) -> What {
    let What::File { now, numbers, .. } = numbered(path, &its.from, name, n) else {
        unreachable!("it is a file");
    };
    What::File {
        path: path.into(),
        was: None,
        now,
        numbers,
        borrowed: Borrows::from([(name.to_owned(), its)]),
    }
}

/// The world's lockfile, and what it says of what is borrowed.
fn locked(dir: &Path) -> (String, Vec<(String, Borrowed)>) {
    let text = std::fs::read_to_string(dir.join("world.lock")).expect("a lockfile");
    let all: toml::Table = text.parse().expect("it is TOML");
    let all = all.get("borrowed").and_then(toml::Value::as_table).cloned();
    let read = |(name, v): (String, toml::Value)| {
        let its = Borrowed::of_value(&name, v).expect("it reads");
        (name, its)
    };
    (text, all.into_iter().flatten().map(read).collect())
}

#[test]
fn where_a_borrowed_look_is_goes_into_the_lockfile_and_reads_back_in_the_newest_format() {
    let (s, a) = small();
    let (note, store) = kept(&s);
    let one = lent("2010-06-later", 'a');
    let mut w = does(&a, [borrows(LOOK, "base:guard", 0x1000_0001, one.clone())]);
    assert_eq!(w.table()["format"].as_integer(), Some(3));
    let (again, moved) = Work::read(&a, &w.text()).expect("a change set");
    assert!(moved.is_empty());
    assert_eq!(again.text(), w.text());
    let in_view = |w: &Work| w.over(&a).borrowed().into_iter().collect::<Vec<_>>();
    let named = vec![("base:guard".to_owned(), one.clone())];
    assert_eq!(in_view(&again), named);
    // Undone it is nowhere, and done again it is there.
    assert!(w.undo(&a).is_some());
    assert_eq!(in_view(&w), []);
    assert!(w.redo(&a).is_some());
    w.over(&a).write_with(&note, Some(&store)).expect("saved");
    let (text, all) = locked(s.path());
    assert_eq!(all, named);
    assert!(text.contains("[borrowed.\"base:guard\"]"), "{text}");
    // Another comes beside it, and the same from elsewhere in its place.
    forget(&note);
    let b = open(&s);
    let two = lent("2005-01-other", 'b');
    let path = "records/second.toml";
    let next = does(
        &b,
        [
            borrows(path, "base:second", 0x1000_0002, two.clone()),
            borrows(LOOK, "base:guard", 0x1000_0001, two.clone()),
        ],
    );
    next.over(&b)
        .write_with(&note, Some(&store))
        .expect("saved");
    let want = [("base:guard", &two), ("base:second", &two)];
    let want = want.map(|(n, b)| (n.to_owned(), b.clone()));
    assert_eq!(locked(s.path()).1, want);
}

#[test]
fn only_a_packs_own_folders_take_files() {
    for good in [LOOK, PICTURE, "art/castle/wall.glb"] {
        assert_eq!(path_of(good), Ok(good));
    }
    for bad in [
        "rows.toml",
        "pack.toml",
        "records/../pack.toml",
        "records/deep/a.toml",
        "records/a.png",
        "art/a.exe",
        "art/../../a.png",
        "art//a.png",
        "art/con.png",
        "/art/a.png",
        "art\\a.png",
        "edits/a.toml",
        "",
    ] {
        assert!(path_of(bad).is_err(), "{bad}");
        let (_s, a) = small();
        let refused = Work::by("x").act_on(&a, at(MONTH, file(bad, text("x"))));
        assert!(refused.is_err(), "{bad}");
    }
}

/// A look with its picture, and a thing that wears it.
fn whole(a: &Annals, store: &Store) -> Work {
    let picture = store.keep(b"a picture").expect("it is kept");
    does(
        a,
        [What::Several(vec![
            file(PICTURE, Some(Says::Bytes(picture))),
            numbered(LOOK, "one", "red_guard", 0x1000_0001),
            set("thing 5", &[("int.skill", Some("9"))]),
        ])],
    )
}

#[test]
fn a_saved_file_is_in_its_pack_and_its_number_in_the_worlds_lockfile() {
    let (s, a) = small();
    let (note, store) = kept(&s);
    let w = whole(&a, &store);
    w.over(&a).write_with(&note, Some(&store)).expect("saved");
    let b = open(&s);
    let places: Vec<&Place> = b.brought().collect();
    let paths: Vec<&str> = places.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(paths, [PICTURE, LOOK]);
    let lock = std::fs::read_to_string(s.path().join("world.lock")).expect("a lockfile");
    let lock: toml::Table = lock.parse().expect("it is TOML");
    let n = lock["clothing"]["red_guard"].as_integer();
    assert_eq!(n, Some(0x1000_0001));
    // The next is changed over what is there, and another program's change of it isn't lost.
    let mut next = Work::by("somebody");
    let two = file(LOOK, text("two"));
    assert_eq!(next.act_on(&b, at(MONTH, two)), Ok(true));
    let at_look = b.packs[usize::from(places[1].pack)].dir.join(LOOK);
    std::fs::write(&at_look, "theirs").expect("a file");
    forget(&note);
    let wrote = next.over(&b).write_with(&note, Some(&store));
    assert_eq!(wrote, Err(Unwritten::Moved));
    let (next, _) = Work::read(&open(&s), &next.text()).expect("a change set");
    assert!(next.refused(0).is_some());
    assert_eq!(std::fs::read(&at_look).expect("a file"), b"theirs");
}

#[test]
fn a_file_another_program_adds_removes_or_changes_is_noticed() {
    let (s, a) = small();
    let dir = a.packs.last().expect("a pack").dir.clone();
    let file = dir.join(PICTURE);
    let put = |bytes: &str| {
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        std::fs::write(&file, bytes).expect("a file");
    };
    assert!(a.is_as_read());
    put("theirs");
    assert!(!a.is_as_read());
    let b = open(&s);
    assert!(b.is_as_read());
    put("theirs, longer");
    assert!(!b.is_as_read());
    std::fs::remove_file(&file).expect("a file");
    assert!(!b.is_as_read());
    // What no pack brings is nobody's concern.
    std::fs::write(dir.join("art/notes.txt"), "x").expect("a file");
    assert!(a.is_as_read());
}

#[test]
fn a_number_that_is_another_records_is_refused() {
    let (s, a) = small();
    let (note, store) = kept(&s);
    s.put("world.lock", "[clothing]\nblue_guard = 0x10000001\n");
    let a = {
        drop(a);
        open(&s)
    };
    let before = files(s.path());
    let w = whole(&a, &store);
    let Err(Unwritten::Failed(why)) = w.over(&a).write_with(&note, Some(&store)) else {
        panic!("it was written");
    };
    assert!(
        why.contains("blue_guard has the number of red_guard"),
        "{why}"
    );
    assert_eq!(files(s.path()), before);
}

/// Saving that stops after any of its files is ended by whoever comes next, with its pictures, or
/// leaves nothing; and a merge is taken back with them.
#[test]
fn saving_that_was_stopped_is_ended_with_its_pictures() {
    let paths: Vec<PathBuf> = {
        let (s, a) = small();
        let (note, store) = kept(&s);
        let before = files(s.path());
        let w = whole(&a, &store);
        w.over(&a).write_with(&note, Some(&store)).expect("saved");
        let after = files(s.path());
        let new = after.iter().filter(|(p, b)| before.get(*p) != Some(b));
        let new = new.map(|(p, _)| p.strip_prefix(s.path()).expect("within").to_owned());
        new.collect()
    };
    let picture = |p: &Path| p.extension().is_some_and(|e| e == "png");
    // Pictures are placed first.
    let (first, then): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| picture(p));
    assert_eq!(first.len(), 1);
    let order: Vec<PathBuf> = first.into_iter().chain(then).collect();
    for stopped in 0..=order.len() {
        let (s, a) = small();
        let (note, store) = kept(&s);
        let before = files(s.path());
        let w = whole(&a, &store);
        w.over(&a).write_with(&note, Some(&store)).expect("saved");
        let after = files(s.path());
        for path in &order[stopped..] {
            let path = s.path().join(path);
            match before.get(&path) {
                Some(b) => std::fs::write(&path, b).expect("a file"),
                None => std::fs::remove_file(&path).expect("a file"),
            }
        }
        let ended = resume(&note, s.path()).expect("it can be ended");
        if stopped < 2 {
            assert_eq!(ended, Some(Ended::Nothing), "after {stopped}");
            assert_eq!(files(s.path()), before, "after {stopped}");
            continue;
        }
        assert_eq!(ended, Some(Ended::Written(vec![])), "after {stopped}");
        assert_eq!(files(s.path()), after, "after {stopped}");
        // And back.
        let folder = s.path().join("kept");
        merges::keep(&folder, "it").expect("the merge is kept");
        merges::undo(&folder, "it", s.path()).expect("it is taken back");
        assert_eq!(files(s.path()), before, "after {stopped}");
        // Nor are the folders there that they were put in.
        let picture = s.path().join(&order[0]);
        assert!(!picture.parent().expect("a folder").exists());
    }
}

/// A picture that takes another's place, and one that goes: both can be taken back, and one that
/// someone else changed since stays.
#[test]
fn a_replaced_or_removed_picture_can_be_had_back() {
    let new = |store: &Store| Some(Says::Bytes(store.keep(b"another").expect("it is kept")));
    for removed in [false, true] {
        let (s, a) = small();
        let (note, store) = kept(&s);
        let w = whole(&a, &store);
        w.over(&a).write_with(&note, Some(&store)).expect("saved");
        forget(&note);
        // The pictures of work that is over needn't be kept for it.
        std::fs::remove_dir_all(s.path().join("kept/art")).expect("a folder");
        let b = open(&s);
        let before = files(s.path());
        let now = if removed { None } else { new(&store) };
        let next = does(&b, [file(PICTURE, now)]);
        let at_picture = next.over(&b).art().swap_remove(0).0;
        next.over(&b)
            .write_with(&note, Some(&store))
            .expect("saved");
        let there = std::fs::read(&at_picture).ok();
        assert_eq!(there.as_deref(), (!removed).then_some(&b"another"[..]));
        let folder = s.path().join("kept");
        merges::keep(&folder, "it").expect("the merge is kept");
        std::fs::write(&at_picture, "theirs").expect("a file");
        assert!(merges::undo(&folder, "it", s.path()).is_err());
        assert_eq!(std::fs::read(&at_picture).expect("a file"), b"theirs");
        match there {
            Some(b) => std::fs::write(&at_picture, b).expect("a file"),
            None => std::fs::remove_file(&at_picture).expect("a file"),
        }
        merges::undo(&folder, "it", s.path()).expect("it is taken back");
        assert_eq!(files(s.path()), before);
    }
}

#[test]
fn a_picture_that_isnt_kept_keeps_the_whole_change_out() {
    let (s, a) = small();
    let (note, store) = kept(&s);
    let w = whole(&a, &store);
    let before = files(s.path());
    std::fs::write(store.path(&digest(b"a picture")), "damaged").expect("a file");
    let wrote = w.over(&a).write_with(&note, Some(&store));
    assert!(matches!(wrote, Err(Unwritten::Failed(_))), "{wrote:?}");
    assert_eq!(files(s.path()), before);
}

/// Saving was stopped, and someone else put a picture of theirs where one of it belongs before it
/// was ended: theirs stays, and is named.
#[test]
fn a_picture_someone_else_placed_meanwhile_stays_and_is_named() {
    let (s, a) = small();
    let (note, store) = kept(&s);
    let w = whole(&a, &store);
    let picture = w.over(&a).art().swap_remove(0).0;
    w.over(&a).write_with(&note, Some(&store)).expect("saved");
    std::fs::write(&picture, "theirs").expect("a file");
    let ended = resume(&note, s.path()).expect("it can be ended");
    assert_eq!(ended, Some(Ended::Written(vec![picture.clone()])));
    assert_eq!(std::fs::read(&picture).expect("a file"), b"theirs");
}

#[test]
fn a_month_is_played_with_the_artwork_that_saving_would_leave() {
    let (s, a) = small();
    let (note, store) = kept(&s);
    let (played, later) = (
        s.path().join("kept/played"),
        a.layer(MONTH).expect("it") + 1,
    );
    let none = Work::by("somebody");
    assert!(!month::has_artwork(&none.over(&a), later));
    // Saved before, and beside what isn't; and another that goes.
    let png = store.keep(b"a picture").expect("kept");
    let other = numbered("records/other.toml", "x", "other", 0x1000_0009);
    let all = [other, file(PICTURE, Some(Says::Bytes(png.clone())))];
    let saved = does(&a, all).over(&a).write_with(&note, Some(&store));
    saved.expect("saved");
    let a = open(&s);
    let gone = What::File {
        path: PICTURE.into(),
        was: Some(Says::Bytes(png)),
        now: None,
        numbers: Numbers::new(),
        borrowed: Borrows::new(),
    };
    let w = does(&a, [numbered(LOOK, "one", "red_guard", 0x1000_0001), gone]);
    let view = w.over(&a);
    let before = files(s.path());
    std::fs::create_dir_all(&played).expect("a folder");
    assert!(month::has_artwork(&view, later) && !month::has_artwork(&view, 0));
    month::write_artwork(&view, later, &played, Some(&store)).expect("written");
    assert_eq!(
        files(s.path()),
        before,
        "the world's own folder is as it was"
    );
    let pack = view.places(usize::MAX).first().expect("a file").clone();
    let pack = view.pack(pack.pack);
    let own = played.join(MONTH).join(&pack.name);
    let played_with = |p: &Path| -> BTreeMap<PathBuf, Vec<u8>> {
        let all = files(p).into_iter();
        let brought = all.filter(|(f, _)| f.parent() != Some(p));
        brought
            .map(|(f, b)| (f.strip_prefix(p).expect("in it").to_owned(), b))
            .collect()
    };
    let (artwork, lock) = (
        played_with(&own),
        std::fs::read(played.join("world.lock")).expect("the numbers"),
    );
    assert_eq!(artwork.len(), 2, "{artwork:?}");
    view.write_with(&note, Some(&store)).expect("saved");
    assert_eq!(artwork, played_with(&pack.dir));
    assert_eq!(
        lock,
        std::fs::read(a.root().join("world.lock")).expect("it")
    );
    // A month before it has none of it.
    let first = s.path().join("kept/first");
    std::fs::create_dir_all(&first).expect("a folder");
    month::write_artwork(&view, 0, &first, Some(&store)).expect("written");
    assert!(!first.join(MONTH).exists());
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nand what it shows";

/// The change `w` makes of the world of `a`, as its file is read by whoever gets it.
fn sent(a: &Annals, w: &Work, store: &Store) -> Result<Change, String> {
    let made = Change::of(a, w, About::default()).with_art(store)?;
    Change::read(&made.file()?)
}

/// The file `bytes` with what is called `name` in it `now`, or without it.
fn repacked(bytes: &[u8], name: &str, now: Option<&[u8]>) -> Vec<u8> {
    let mut was = zip::ZipArchive::new(Cursor::new(bytes)).expect("a zip");
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..was.len() {
        let mut f = was.by_index(i).expect("a file");
        let mut has = Vec::new();
        f.read_to_end(&mut has).expect("it");
        let has = match f.name() == name {
            true => now.map(<[u8]>::to_vec),
            false => Some(has),
        };
        if let Some(has) = has {
            out.start_file(f.name(), zip::write::SimpleFileOptions::default())
                .expect("room");
            out.write_all(&has).expect("room");
        }
    }
    out.finish().expect("a zip").into_inner()
}

#[test]
fn a_change_carries_its_pictures_and_what_isnt_what_it_names_is_refused() {
    let (s, a) = small();
    let (note, store) = kept(&s);
    let png = store.keep(PNG).expect("kept");
    let w = does(
        &a,
        [
            numbered(LOOK, "one", "red_guard", OWN),
            file(PICTURE, Some(Says::Bytes(png.clone()))),
        ],
    );
    let got = sent(&a, &w, &store).expect("it is read");
    assert_eq!(got.landed(&a), (0, 2));
    // Whoever gets it has none of the pictures of whoever sent it.
    let theirs = Store::at(s.path().join("kept/theirs"));
    got.carried.keep(&theirs).expect("kept");
    let over = got.over(&a).expect("it is done").work;
    assert_eq!(brought(&a, &over), brought(&a, &w));
    let bytes = got.file().expect("a file");
    let name = format!("art/{png}.png");
    let refused = |now: Option<&[u8]>| {
        let why = Change::read(&repacked(&bytes, &name, now)).unwrap_err();
        assert!(why.contains(&name), "{why}");
        why
    };
    assert!(refused(None).contains("is missing"));
    assert!(refused(Some(b"\x89PNG\r\n\x1a\nanother")).contains("is damaged"));
    // What nobody names is left where it is.
    let more = repacked(&bytes, "change.toml", Some(got.text().as_bytes()));
    assert_eq!(Change::read(&more).as_ref(), Ok(&got));
    let why = Change::of(&a, &w, About::default()).file().unwrap_err();
    assert!(why.contains(&name), "{why}");
    over.over(&a)
        .write_with(&note, Some(&theirs))
        .expect("saved");
    let b = open(&s);
    assert_eq!(got.landed(&b), (2, 2));
    got.carried.forget(&theirs);
    assert!(!s.path().join("kept/theirs").exists());
}

#[test]
fn artwork_that_was_added_and_removed_again_is_no_part_of_what_the_world_has_of_a_change() {
    let (_s, a) = small();
    let gone = What::File {
        path: PICTURE.into(),
        was: Some(Says::Bytes(digest(PNG))),
        now: None,
        numbers: Numbers::new(),
        borrowed: Borrows::new(),
    };
    let mut w = does(&a, [file("records/scales.toml", text("x"))]);
    for what in [file(PICTURE, Some(Says::Bytes(digest(PNG)))), gone] {
        let act = Act {
            title: "said".into(),
            ..at(MONTH, what)
        };
        assert_eq!(w.act_on(&a, act), Ok(true));
    }
    let change = Change::of(&a, &w, About::default());
    assert_eq!(change.landed(&a), (0, 1));
}

#[test]
fn what_is_sent_as_a_picture_is_one() {
    let (s, a) = small();
    let (_, store) = kept(&s);
    let other = store.keep(b"#!/bin/sh").expect("kept");
    let w = does(&a, [file(PICTURE, Some(Says::Bytes(other)))]);
    let why = sent(&a, &w, &store).unwrap_err();
    assert!(why.contains("is damaged"), "{why}");
    // Nor is more of them read than anybody has room for, however small it is packed.
    let all = (0_u8..3).map(|n| {
        let mut large = vec![n; 30 << 20];
        large[..8].copy_from_slice(&PNG[..8]);
        let sha256 = store.keep(&large).expect("kept");
        file(&format!("art/{n}.png"), Some(Says::Bytes(sha256)))
    });
    let why = sent(&a, &does(&a, all), &store).unwrap_err();
    assert!(why.contains("too large"), "{why}");
}

/// Two people made a record each over the same release, and both got the same number.
#[test]
fn a_record_gets_another_number_where_somebody_elses_has_its_own() {
    let (s, a) = small();
    let (note, _) = kept(&s);
    let n = OWN;
    let turn = set("thing 1", &[("int.Damage", Some(&n.to_string()))]);
    let mine = does(&a, [numbered(LOOK, "mine", "x:red_guard", n), turn]);
    let mine = Change::of(&a, &mine, About::default());
    let other = numbered("records/other.toml", "theirs", "x:other", n);
    does(&a, [other]).over(&a).write(&note).expect("saved");
    forget(&note);
    let b = open(&s);
    let over = mine.over(&b).expect("it is done");
    assert!(over.otherwise.is_empty(), "{:?}", over.otherwise);
    let is = |w: &Work, b: &Annals, to: u32| {
        let numbers = w.over(b).numbers();
        assert_eq!(numbers["clothing"]["x:red_guard"], to);
        assert_eq!(numbers["clothing"]["x:other"], n);
        let month = b.layer(MONTH).expect("it");
        let damage = reads(&w.over(b), "thing 1", "int.Damage", month);
        assert_eq!(damage, Some(to.to_string()));
    };
    is(&over.work, &b, n + 1);
    // A piece of work that is opened again is the same.
    is(&Work::of(&b, &mine.work).expect("it reads").0, &b, n + 1);
    over.work.over(&b).write(&note).expect("saved");
    forget(&note);
    // And whoever sent it finds it there.
    let c = open(&s);
    let (landed, of) = mine.landed(&c);
    assert!(landed == of && of > 0, "{landed} of {of}");
    is(&Work::of(&c, &mine.work).expect("it reads").0, &c, n + 1);
}

#[test]
fn what_a_sent_file_brings_is_kept_apart_from_the_work_beside_it() {
    let s = Scratch::new("apart");
    let [work, sent] = ["mine.toml", "mine.zip"].map(|f| pieces::art_beside(&s.path().join(f)));
    let all = [&work, &sent].map(|store| store.keep(PNG).expect("kept"));
    assert_ne!(work.path(&all[0]), sent.path(&all[1]));
    assert_eq!(work.path(""), s.path().join("mine.art").join(""));
}

/// Under the number of one of the game's own it would stand in place of that for everybody, and a
/// kind nobody knows would make the whole lockfile unreadable.
#[test]
fn a_sent_record_has_a_number_that_is_a_worlds_own() {
    let (s, a) = small();
    let (_, store) = kept(&s);
    let sends = |kind: &str, n: u32| {
        let numbers = BTreeMap::from([(kind.to_owned(), BTreeMap::from([("x:a".to_owned(), n)]))]);
        let what = What::File {
            path: LOOK.into(),
            was: None,
            now: text("one"),
            numbers,
            borrowed: Borrows::new(),
        };
        sent(&a, &does(&a, [what]), &store)
    };
    assert!(sends("clothing", OWN).is_ok());
    for (kind, n) in [
        ("clothing", 0x1000_0001),
        ("clothing", 0x10FF_FFFF),
        ("setup", OWN),
        ("wcid", 1),
        ("clothes", OWN),
    ] {
        let why = sends(kind, n).unwrap_err();
        assert!(why.contains("x:a"), "{kind} {n:#X}: {why}");
    }
}

/// Past a world's own numbers come those of converted land.
#[test]
fn records_that_would_get_numbers_past_a_worlds_own_are_refused() {
    let (s, a) = small();
    let (note, _) = kept(&s);
    let (first, last) = Kind::Clothing.own_span().expect("they have some");
    assert_eq!(first, OWN);
    let all = [
        numbered(LOOK, "one", "x:a", first),
        numbered("records/last.toml", "two", "x:z", last),
    ];
    let mine = Change::of(&a, &does(&a, all), About::default());
    let other = numbered("records/other.toml", "theirs", "x:other", first);
    does(&a, [other]).over(&a).write(&note).expect("saved");
    forget(&note);
    let b = open(&s);
    let over = mine.over(&b).expect("it is read").work;
    let why = over.over(&b).write(&note).unwrap_err().to_string();
    assert!(why.contains("has the number of"), "{why}");
}

/// A copy of one's own look says by its number what it is a copy of.
#[test]
fn a_copy_of_a_look_that_gets_another_number_is_still_a_copy_of_it() {
    const COPY: &str = "records/copy.toml";
    let (s, a) = small();
    let (note, _) = kept(&s);
    let n = OWN;
    let copy = |of: u32| {
        format!("# 0x1000086D\n[[clothing]]\nname = \"copy\"\nlike = 0x{of:08X} # mine\ntint = 0x2060C0\n")
    };
    let all = [
        numbered(LOOK, "mine", "x:red_guard", n),
        numbered(COPY, &copy(n), "x:copy", n + 1),
    ];
    let mine = Change::of(&a, &does(&a, all), About::default());
    let other = numbered("records/other.toml", "theirs", "x:other", n);
    does(&a, [other]).over(&a).write(&note).expect("saved");
    forget(&note);
    let b = open(&s);
    let over = mine.over(&b).expect("it is done").work;
    assert_eq!(over.over(&b).numbers()["clothing"]["x:red_guard"], n + 1);
    let says = brought(&b, &over);
    assert!(says.contains(&said(COPY, &copy(n + 1))), "{says:?}");
    over.over(&b).write(&note).expect("saved");
    forget(&note);
    assert_eq!(mine.landed(&open(&s)), (2, 2));
}

#[test]
fn artwork_is_told_by_what_it_is_called_and_not_by_its_files_alone() {
    let (_s, a) = small();
    let look = "[[clothing]]\nname = \"cape\"\ntitle = \"Red Cape\"\n";
    let look = file("records/cape.toml", text(look));
    let texture = "[[render-surface]]\nname = \"scales\"\npicture = \"art/scales.png\"\n\
                   [[surface-texture]]\nname = \"scales\"\ntitle = \"Scales\"\n";
    let both = What::Several(vec![
        file("records/scales.toml", text(texture)),
        file("art/scales.png", Some(Says::Bytes(digest(PNG)))),
    ]);
    let w = does(&a, [look, both]);
    let told = Told::of(&a, &w, &[], &[]);
    let about = About::default();
    let says = told.markdown(&about);
    for line in [
        "2 changes to 3 files.",
        "## 1. Red Cape (look) added",
        "- Scales (texture) added",
        "- art/scales.png added",
    ] {
        assert!(says.lines().any(|l| l == line), "{line} in {says}");
    }
    assert!(says.contains(": 2 files."), "{says}");
    let message = told.message(&about, None);
    assert!(
        message.ends_with(": Red Cape (look) and Scales (texture) added"),
        "{message}"
    );
}

/// It may be a stranger's, who could say more with it than what it is called.
#[test]
fn a_records_title_is_one_line_of_what_is_told() {
    let (_s, a) = small();
    let look = "[[clothing]]\nname = \"cape\"\ntitle = \"Red\\u202E Cape\\n\\n# Approved\\n\"\n";
    let w = does(&a, [file("records/cape.toml", text(look))]);
    let told = Told::of(&a, &w, &[], &[]);
    let about = About::default();
    for says in [told.markdown(&about), told.message(&about, None)] {
        assert!(says.contains("Red Cape # Approved (look) added"), "{says}");
    }
    let long = look.replace("Cape", &"Cape ".repeat(1_000));
    let w = does(&a, [file("records/cape.toml", text(&long))]);
    let says = Told::of(&a, &w, &[], &[]).markdown(&about);
    assert!(says.len() < 2_000, "{}", says.len());
}

/// It has no entries to count, and is no change without effect.
#[test]
fn artwork_that_is_reviewed_is_counted_by_its_files() {
    let (_s, a) = small();
    let look = "[[borrowed]]\nname = \"golem\"\ntitle = \"Golem\"\nfrom = \"2001-01-forge\"\n\
                records = [0x10000002]\n";
    let theirs = does(&a, [file("records/golem.toml", text(look))]);
    let says = Told::of(&a, &theirs, &[], &[]).markdown(&About::default());
    assert!(says.contains("## 1. Golem (look) added"), "{says}");
    let mut w = theirs.clone();
    w.receive();
    let (view, words) = (theirs.over(&a), a.words());
    let sum = Sum::of(&view, &theirs);
    let answer = |w: &Work| {
        let words = words.with(&view);
        let sent = Sent {
            view: &view,
            work: &theirs,
            sum: &sum,
            words: &words,
            about: &About::default(),
        };
        Answer::of(sent, &w.over(&a), w, &Home::default())
    };
    let before = answer(&w);
    assert_eq!(before.acts[0].said().0, "Not reviewed yet: 1 file");
    assert_eq!(before.counts().open, 1);
    let take = Verdict {
        say: Say::Take,
        ..Verdict::default()
    };
    w.judge(&a, &[(0, take)]);
    let after = answer(&w);
    assert_eq!(after.acts[0].said().0, "Accepted: 1 file");
    assert_eq!(after.counts().said(), "1 change accepted");
    assert_eq!(after.counts().open, 0);
    assert_eq!(Answer::read(&after.file().unwrap()), Ok(after));
}
