//! Behaviour: none (tooling: the weenie editor's play of a weenie's motions over the retail dats)
//! The weenie in the editor's head stands as its motion table has it stand. The stances and the
//! motions its table has are chosen beside it and it does them there, an action once and then what
//! it did before; Rest puts it back. An emote's Motion line has a Play button, which has it do the
//! motion from the stance and the motion its set is for, and can't be pressed for a motion the
//! table hasn't got.
//! Fixture: a server database of a guard and his emotes, and a shirt, which has no motions.

use dereth_animation::MotionCommand;
use dereth_input::host::HostEvent;
use lyceum_editor::app::{EditorApp, Page, Section, Stands};
use lyceum_foundry::edit::Weenie;

use super::appearance::{lit, open_still, pixels_in, weenie};
use crate::{change_in_world, click, editor_with, gpu_lock, sample, shots};

const GUARD: u32 = 90_717;
const SHIRT: u32 = 130;

const SIT: MotionCommand = MotionCommand::SITTING;
const BOW: MotionCommand = MotionCommand::BOW_DEEP;
/// A creature's, which no person has.
const NOT_HIS: MotionCommand = MotionCommand::TWITCH1;
/// One he has, but no way to from how he stands at peace.
const FAR: MotionCommand = MotionCommand(0x1000_0063);

/// As a server's database has them: a guard who bows as he stands about, waves from his sword's
/// stance, and is told to do what he can't; and a shirt.
fn server_sql() -> String {
    let mut s = weenie(
        GUARD,
        "Guard",
        10,
        &[(1, 16)],
        &[],
        &[(1, 0x0200_0001), (2, 0x0900_0001)],
    );
    s.push_str(&weenie(
        SHIRT,
        "Shirt",
        2,
        &[(1, 4)],
        &[],
        &[(1, 0x0200_00D4)],
    ));
    let (bow, not_his, far) = (BOW.0, NOT_HIS.0, FAR.0);
    let sword = MotionCommand::SWORD_COMBAT.0;
    let (calm, ready) = (MotionCommand::NON_COMBAT.0, MotionCommand::READY.0);
    s.push_str(&format!(
        "INSERT INTO `weenie_properties_emote` (`id`, `object_Id`, `category`, `probability`, `style`, `substyle`)
VALUES (1, {GUARD}, 5, 1, {calm}, {ready}), (2, {GUARD}, 5, 1, {sword}, {ready}), (3, {GUARD}, 7, 1, NULL, NULL);
INSERT INTO `weenie_properties_emote_action` (`emote_Id`, `order`, `type`, `delay`, `extent`, `motion`)
VALUES (1, 0, 5, 0, 1, {bow}), (2, 0, 5, 0, 1, {ready}), (3, 0, 5, 0, 1, {not_his}), (3, 1, 12, 0, 1, NULL), (3, 2, 5, 0, 1, {far});
"
    ));
    s
}

fn editor(tag: &str) -> (dereth_dat::testing::ScratchDir, EditorApp) {
    let (dir, world) = sample(tag);
    let sql = dir.path().join("server.sql");
    std::fs::write(&sql, server_sql()).unwrap();
    let args = ["--weenies", sql.to_str().unwrap(), "--size", "1600x1000"];
    let mut ed = editor_with(&world, &args);
    ed.server_class_now(GUARD).unwrap().expect("his rows");
    (dir, ed)
}

fn stands(ed: &EditorApp) -> Stands {
    ed.appearance.preview.stands.expect("he has motions")
}

fn at(r: egui::Rect) -> (f32, f32) {
    (r.center().x, r.center().y)
}

/// Opens the list behind `button` and clicks `c` in it.
fn choose(ed: &mut EditorApp, button: egui::Rect, c: MotionCommand) {
    click(ed, at(button));
    for _ in 0..3 {
        ed.frame();
    }
    // Down the list to it.
    let over = at(ed
        .appearance
        .motion_rows
        .first()
        .expect("the list is open")
        .1);
    ed.queue(HostEvent::CursorMoved {
        x: f64::from(over.0),
        y: f64::from(over.1),
    });
    let find = |ed: &EditorApp| {
        let mut rows = ed.appearance.motion_rows.iter();
        rows.find(|(m, _)| *m == c).map(|(_, r)| *r)
    };
    for _ in 0..200 {
        if find(ed).is_some() {
            break;
        }
        ed.queue(HostEvent::MouseWheel { notches: -1.0 });
        // The list comes to rest before the next.
        let mut last = None;
        while last != Some(ed.appearance.motion_rows.clone()) {
            last = Some(ed.appearance.motion_rows.clone());
            for _ in 0..5 {
                ed.frame();
            }
        }
    }
    let row = find(ed).unwrap_or_else(|| panic!("{c:?} is in the list"));
    click(ed, at(row));
    ed.frame();
}

/// Frames until what it does once is done.
fn finish(ed: &mut EditorApp) {
    for _ in 0..1_000_000 {
        if stands(ed).action.is_none() {
            return;
        }
        ed.frame();
    }
    panic!("it is still at it");
}

fn keep(dir: &std::path::Path, name: &str) {
    std::fs::copy(dir.join("frame.png"), shots("motions").join(name)).unwrap();
}

#[test]
fn a_weenie_does_the_stances_and_motions_chosen_beside_it() {
    let _gpu = gpu_lock();
    let (dir, mut ed) = editor("editor-motions");
    let guard = Weenie::Class(GUARD);
    open_still(&mut ed, &guard);
    let rest = Stands {
        stance: MotionCommand::NON_COMBAT,
        motion: MotionCommand::READY,
        action: None,
    };
    assert_eq!(stands(&ed), rest);
    for _ in 0..200 {
        ed.frame();
    }
    let model = ed.appearance.preview.rect.expect("drawn");
    let (side, standing) = pixels_in(&mut ed, dir.path(), model);
    assert!(lit(&standing) > side * side / 20, "he is drawn");
    keep(dir.path(), "01-standing.png");

    // He sits, and goes on sitting.
    let button = ed.appearance.motion_button.expect("his motions");
    choose(&mut ed, button, SIT);
    assert_eq!(stands(&ed).motion, SIT);
    for _ in 0..400 {
        ed.frame();
    }
    assert_eq!(stands(&ed).motion, SIT);
    let (_, sitting) = pixels_in(&mut ed, dir.path(), model);
    keep(dir.path(), "02-sitting.png");
    let changed = standing.iter().zip(&sitting).filter(|(a, b)| a != b);
    assert!(changed.count() > side * side / 20, "seen sitting");

    let button = ed.appearance.rest_button.expect("Rest");
    click(&mut ed, at(button));
    ed.frame();
    assert_eq!(stands(&ed), rest);

    // He bows once and stands there again.
    let button = ed.appearance.motion_button.expect("his motions");
    choose(&mut ed, button, BOW);
    assert_eq!(stands(&ed).action, Some(BOW));
    keep_frame(&mut ed, dir.path(), "03-bowing.png");
    finish(&mut ed);
    assert_eq!(stands(&ed), rest);

    // Another stance, which has motions of its own.
    let button = ed.appearance.stance_button.expect("his stances");
    choose(&mut ed, button, MotionCommand::SWORD_COMBAT);
    assert_eq!(stands(&ed).stance, MotionCommand::SWORD_COMBAT);
    let button = ed.appearance.motion_button.expect("his motions");
    choose(&mut ed, button, MotionCommand::SLASH_HIGH);
    assert_eq!(stands(&ed).action, Some(MotionCommand::SLASH_HIGH));
    keep_frame(&mut ed, dir.path(), "04-slashing.png");
    assert!(!ed.appearance.preview.refused);
}

fn keep_frame(ed: &mut EditorApp, dir: &std::path::Path, name: &str) {
    ed.capture(&dir.join("frame.png")).unwrap();
    keep(dir, name);
}

#[test]
fn an_emotes_motion_is_played_from_the_stance_its_set_is_for() {
    let _gpu = gpu_lock();
    let (dir, mut ed) = editor("editor-emote-motions");
    change_in_world(&mut ed, GUARD);
    let guard = Weenie::Class(GUARD);
    open_still(&mut ed, &guard);
    ed.editor.page = Page::Section(Section::Emotes);
    for _ in 0..4 {
        ed.frame();
    }
    for _ in 0..200 {
        ed.frame();
    }
    let button = |ed: &EditorApp, key: &str| {
        let mut rows = ed.editor.row_buttons.iter();
        rows.find(|(k, _)| k == key).map(|(_, r)| *r)
    };
    keep_frame(&mut ed, dir.path(), "05-emotes.png");
    let play = button(&ed, "action:0:0:play").expect("Play");
    click(&mut ed, at(play));
    ed.frame();
    assert_eq!(stands(&ed).action, Some(BOW));
    finish(&mut ed);

    // The next set's is for his sword's stance: he takes it first.
    let play = button(&ed, "action:1:0:play").expect("Play");
    click(&mut ed, at(play));
    ed.frame();
    assert_eq!(stands(&ed).stance, MotionCommand::SWORD_COMBAT);

    // One he hasn't got does nothing; a line that names no motion has no button.
    let play = button(&ed, "action:2:0:play").expect("Play");
    let before = stands(&ed);
    click(&mut ed, at(play));
    ed.frame();
    assert_eq!(stands(&ed), before);
    assert!(button(&ed, "action:2:1").is_some());
    assert_eq!(button(&ed, "action:2:1:play"), None);

    // One he has no way to from there is said to be so, until he does another.
    let rest = ed.appearance.rest_button.expect("Rest");
    click(&mut ed, at(rest));
    ed.frame();
    assert!(!ed.appearance.preview.refused);
    let before = stands(&ed);
    let play = button(&ed, "action:2:2:play").expect("Play");
    click(&mut ed, at(play));
    ed.frame();
    assert!(ed.appearance.preview.refused);
    assert_eq!(stands(&ed), before);
    keep_frame(&mut ed, dir.path(), "06-no-way.png");
    let play = button(&ed, "action:0:0:play").expect("Play");
    click(&mut ed, at(play));
    ed.frame();
    assert!(!ed.appearance.preview.refused);
}

#[test]
fn a_weenie_with_no_motions_has_none_to_choose() {
    let _gpu = gpu_lock();
    let (_dir, mut ed) = editor("editor-no-motions");
    ed.server_class_now(SHIRT).unwrap().expect("its rows");
    open_still(&mut ed, &Weenie::Class(SHIRT));
    assert!(ed.appearance.preview.drawn().is_some());
    assert_eq!(ed.appearance.preview.stands, None);
    assert_eq!(ed.appearance.stance_button, None);
    assert_eq!(ed.appearance.rest_button, None);
}
