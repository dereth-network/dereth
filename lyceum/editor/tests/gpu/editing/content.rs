//! A world Edit Content opens too: the forms it covers are hidden, what led to them asks it for the
//! thing, and what it wrote into the world is noticed.

use std::path::{Path, PathBuf};

use dereth_dat::testing::ScratchDir;
use dereth_input::host::HostEvent;
use lyceum_desk::At;
use lyceum_editor::app::{EditorApp, LootAction, QuestAction, Tab};
use lyceum_editor::beside::Listener;
use lyceum_foundry::brush::Brush;
use lyceum_foundry::loot::LootKind;
use lyceum_foundry::script::Action as Edit;

use crate::{click, editor_with, gpu_lock, shots, HOLTBURG};

const ROWS: &str = "patches/2027-01-fixes/packs/fixes/rows.toml";

/// A world of rows with one patch, and its editor.
fn repository(tag: &str) -> (ScratchDir, PathBuf, EditorApp) {
    dereth_dat::testing::require_dats();
    let dir = ScratchDir::new(tag).unwrap();
    let pair = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/foundry/tests/cpu/world/row_sql_pair");
    let put = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    put(
        "base/library/pack.toml",
        "name = \"library\"\nversion = \"1\"\n",
    );
    let weenie = std::fs::read_to_string(pair.join("weenie-100.toml")).unwrap();
    put("base/library/weenie/00100.toml", &weenie);
    put(
        "patches/2027-01-fixes/patch.toml",
        "id = \"2027-01-fixes\"\ntitle = \"Fixes\"\ndate = \"2027-01-01\"\nafter = \"\"\npacks = [\"fixes\"]\n",
    );
    put(
        "patches/2027-01-fixes/packs/fixes/pack.toml",
        "name = \"fixes\"\nversion = \"1\"\n",
    );
    put(
        "world.toml",
        "format_version = 1\ngame = \"ac1\"\nkey = \"test-repo\"\nera = \"newdereth\"\npacks = [\"base/library\"]\nlineage = [\"2027-01-fixes\"]\n[base]\nmonth = \"2026-12\"\n[land]\nledger = \"land/generations.tsv\"\n[ids]\nclasses = [2000000, 2999999]\n",
    );
    let world = dir.path().join("world.toml");
    let schema = pair.join("schema.json");
    let mut ed = editor_with(&world, &["--schema", schema.to_str().unwrap()]);
    // As a world on land of its own, which a test has none of.
    ed.content.elsewhere = true;
    ed.content.meets = dir.path().join(".meets");
    ed.show_content_tools(false).unwrap();
    (dir, world, ed)
}

fn press(ed: &mut EditorApp, button: egui::Rect) {
    let s = ed.ui_scale();
    click(ed, (button.center().x * s, button.center().y * s));
}

fn frames(ed: &mut EditorApp, n: usize) {
    for _ in 0..n {
        ed.frame();
    }
}

#[test]
fn edit_content_takes_the_place_of_the_content_forms_and_is_asked_for_what_they_showed() {
    let _gpu = gpu_lock();
    let (_dir, world, mut ed) = repository("editor-content-hidden");
    ed.show_rows = true;
    frames(&mut ed, 2);
    ed.capture(&shots("content").join("01-hidden.png")).unwrap();
    for tab in [Tab::Quests, Tab::Loot] {
        ed.show_tab(tab);
        assert!(!ed.tab_in_front(tab), "{tab:?}");
    }
    assert!(!ed.offers_rows(), "the World data menu's rows");
    // Its window is open: it is asked there.
    let listens = Listener::new(&ed.content.meets).expect("no other window");
    let month = Some("2027-01-fixes".to_owned());
    let at = |item: Option<&str>| {
        Some(At {
            item: item.map(str::to_owned),
            month: month.clone(),
        })
    };
    let top = ed.content.top_button.expect("Edit Content at the top");
    press(&mut ed, top);
    assert_eq!(listens.next(), at(None));
    ed.panels.weenie = Some(lyceum_foundry::edit::Weenie::Class(100));
    ed.show_weenie();
    frames(&mut ed, 3);
    // The weenie's picture moves the button when it comes.
    let asked = loop {
        let there = ed.content.definition_button.expect("and at the weenie");
        press(&mut ed, there);
        if let Some(asked) = listens.next() {
            break Some(asked);
        }
    };
    assert_eq!(asked, at(Some("weenie 100")));
    frames(&mut ed, 60);
    ed.capture(&shots("content").join("02-definition.png"))
        .unwrap();
    // It is there in the place of the form, which nothing opens.
    assert_eq!(ed.definition.edit_button, None);
    ed.edit_weenie_of(&lyceum_foundry::edit::Weenie::Class(100));
    assert_eq!(listens.next(), at(Some("weenie 100")));
    assert!(!ed.editor.open);
    // And so is what led to the lists; what else is asked of them isn't Edit Content's.
    let quest = QuestAction::Open(Some("CowTipCounter".into()));
    ed.quest_action(quest.clone()).unwrap();
    assert_eq!(listens.next(), at(Some("quest cowtipcounter")));
    ed.loot_action(LootAction::Open(Some((LootKind::Wielded, 5))))
        .unwrap();
    assert_eq!(listens.next(), at(Some("wielded-treasure 5")));
    assert_eq!((&ed.quests.open, ed.loot.open), (&None, None));
    // Without a window, it is started on the same world.
    let kept = ed.content.meets.clone();
    ed.content.keep = Some(kept.clone());
    let argv = ed.content_argv(&at(None).unwrap());
    let ends: Vec<std::ffi::OsString> = [
        "--dats".into(),
        kept.clone().into(),
        "--keep".into(),
        kept.into(),
    ]
    .into();
    assert!(argv.windows(4).any(|a| a == ends), "{argv:?}");
    let argv = ed.content_argv(&at(Some("weenie 100")).unwrap());
    assert_eq!(argv[..2], ["--months".into(), world.into_os_string()]);
    // The switch brings the lists back, in a layout that holds every tab.
    ed.show_content_tools(true).unwrap();
    assert!(ed.offers_rows());
    ed.edit_weenie_of(&lyceum_foundry::edit::Weenie::Class(100));
    frames(&mut ed, 2);
    assert!(ed.editor.open && ed.definition.edit_button.is_some());
    ed.show_content_tools(false).unwrap();
    frames(&mut ed, 2);
    assert!(!ed.editor.open && !ed.tab_in_front(Tab::Editor));
    ed.show_content_tools(true).unwrap();
    frames(&mut ed, 2);
    ed.quest_action(quest).unwrap();
    assert_eq!(listens.next(), None);
    frames(&mut ed, 2);
    for tab in [Tab::Quests, Tab::Loot] {
        ed.show_tab(tab);
        assert!(ed.tab_in_front(tab), "{tab:?}");
    }
}

#[test]
fn what_another_program_wrote_into_the_world_is_noticed_and_the_worlds_own_save_isnt() {
    let _gpu = gpu_lock();
    let (dir, _, mut ed) = repository("editor-content-changed");
    let come_back = |ed: &mut EditorApp| {
        ed.shell_came_back();
        // It is looked at on a thread of its own.
        while ed.looks_at_the_world() {
            ed.frame();
        }
        frames(ed, 2);
    };
    come_back(&mut ed);
    assert_eq!(ed.content.changed, None);
    let raise = |ed: &mut EditorApp| {
        ed.edit(&Edit::Brush {
            brush: Brush::Raise(30),
            landblock: HOLTBURG,
            x: 96.0,
            y: 120.0,
            radius: 30.0,
        })
        .unwrap();
    };
    let save = |ed: &mut EditorApp| {
        let key = |vk: usize, pressed| HostEvent::KeyboardInput {
            key: dereth_input::keys::Key::new(vk, 0),
            pressed,
            text: None,
        };
        ed.queue(key(0x11, true));
        crate::hold_key(ed, 0x53, 1);
        ed.queue(key(0x11, false));
        ed.frame();
    };
    raise(&mut ed);
    save(&mut ed);
    assert!(!ed.session.unsaved(), "{}", ed.panels.message);
    come_back(&mut ed);
    assert_eq!(ed.content.changed, None, "its own save");
    // While another program writes, nothing is saved.
    raise(&mut ed);
    let turn = dereth_pack::turns::hold(dir.path()).unwrap().unwrap();
    save(&mut ed);
    assert!(ed.session.unsaved());
    assert!(ed.panels.message.contains("Another program is saving"));
    drop(turn);
    std::fs::write(dir.path().join(ROWS), "# Edit Content was here.\n").unwrap();
    come_back(&mut ed);
    assert!(ed.content.changed.is_some());
    frames(&mut ed, 30);
    ed.capture(&shots("content").join("03-changed.png"))
        .unwrap();
    // Later leaves it until the next change.
    let later = ed.content.notice_rects[1];
    press(&mut ed, later);
    ed.frame();
    come_back(&mut ed);
    assert_eq!(ed.content.changed, None);
    std::fs::write(dir.path().join(ROWS), "# And here once more.\n").unwrap();
    come_back(&mut ed);
    frames(&mut ed, 2);
    let reload = ed.content.notice_rects[0];
    press(&mut ed, reload);
    ed.frame();
    assert!(ed.content.again && !ed.session.unsaved(), "saved first");
}
