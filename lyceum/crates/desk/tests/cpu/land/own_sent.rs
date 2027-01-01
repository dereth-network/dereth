//! A change with artwork of its own is sent, and whoever keeps the world sees it and takes it in.

use std::path::PathBuf;

use lyceum_annals::brought::Says;
use lyceum_desk::{Opening, Page};

use super::dressed::{choose, open, world};
use super::own_textures::plain;
use crate::small::{
    at, nothing, opened, opening_dressed, press, put, rest, window_on, write, Scratch, Window,
    FORGED,
};

/// The texture and the look as the files of the world in `s` have them, by their names.
fn files(s: &Scratch) -> Vec<String> {
    let mut todo = vec![s.path().join("small/patches")];
    let mut out = Vec::new();
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                todo.push(path);
            } else if d.ends_with("art") || d.ends_with("records") {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

/// The file of a change that puts a picture of a person's own on the axe.
fn sent() -> (Scratch, PathBuf) {
    let s = Scratch::new();
    write(&s);
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    press(&mut w, "Import Texture…");
    put(
        &mut w,
        "File",
        &plain(&s, "war_paint.png", (8, 8), [9, 200, 9]),
    );
    press(&mut w, "Import");
    // What of it is only artwork has files, and an effect.
    at(&mut w, FORGED, &Page::Changes);
    assert!(
        w.has("2 changes to 1 entry and 3 files") && w.has("3 files"),
        "{:?}",
        w.names()
    );
    assert!(!w.names().iter().any(|n| n.contains("no effect")));
    at(&mut w, FORGED, &Page::Send);
    put(&mut w, "Name", "War paint");
    press(&mut w, "Save Draft");
    let room = w.app().room().expect("the world is open");
    let folder = s.path().join("own/sent").join(room.piece());
    let made = folder.join("war-paint.world-change.zip");
    assert!(made.is_file(), "{:?}", w.names());
    (s, made)
}

#[test]
fn artwork_goes_with_the_change_and_is_seen_and_taken_in_by_who_gets_it() {
    let (_from, file) = sent();
    let s = Scratch::new();
    write(&s);
    let places = world(&s);
    let mut w: Window = opened(window_on(
        &nothing(),
        Opening {
            file: Some(file),
            files: Some(places),
            ..opening_dressed(&s)
        },
    ));
    rest(&mut w);
    let view = w.app().room().expect("the world is open").picture().view();
    let pictures = view.places(usize::MAX).into_iter();
    let pictures = pictures.filter(|p| matches!(view.brought(p), Ok(Some(Says::Bytes(_)))));
    assert_eq!(pictures.count(), 1);
    press(&mut w, "Textures");
    assert!(w.has("War paint") && w.has("Short Axe"), "{:?}", w.names());
    assert_eq!(files(&s), [""; 0]);
    // What is only artwork is told as that, and shown.
    at(&mut w, FORGED, &Page::Review);
    assert!(w.has("War paint (texture) added, Short Axe (look) changed"));
    press(&mut w, "New texture: War paint");
    assert!(w.has("Picture of War paint") && w.has("Picture of Short Axe"));
    // It can be rejected by itself, and is gone then.
    let own = |w: &Window| {
        let room = w.app().room().expect("the world is open");
        let view = room.picture().view();
        let all = view.places(usize::MAX).into_iter();
        let there = all.filter(|p| matches!(view.brought(p), Ok(Some(_))));
        there.count()
    };
    assert_eq!(own(&w), 3);
    press(&mut w, "Reject");
    assert_eq!(own(&w), 1, "{:?}", w.names());
    press(&mut w, "Undo");
    assert_eq!(own(&w), 3);
    press(&mut w, "Accept the Rest");
    at(&mut w, FORGED, &Page::Send);
    press(&mut w, "Merge into World…");
    press(&mut w, "Merge");
    assert_eq!(
        files(&s),
        ["short-axe.toml", "war-paint.png", "war-paint.toml"]
    );
}
