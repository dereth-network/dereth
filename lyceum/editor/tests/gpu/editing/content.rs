//! A world Edit Content opens too: the forms it covers are hidden, what led to them asks it for the
//! thing, and what it wrote into the world is noticed.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use dereth_dat::testing::ScratchDir;
use dereth_input::host::HostEvent;
use lyceum_desk::At;
use lyceum_editor::app::{EditorApp, LootAction, QuestAction, Tab};
use lyceum_editor::beside::Listener;
use lyceum_editor::catalog::{Reader, Reading};
use lyceum_foundry::brush::Brush;
use lyceum_foundry::content::Schema;
use lyceum_foundry::edit::Op;
use lyceum_foundry::loot::LootKind;
use lyceum_foundry::script::Action as Edit;
use lyceum_foundry::standing::stamps;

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

/// Ctrl and S.
fn save(ed: &mut EditorApp) {
    let key = |vk: usize, pressed| HostEvent::KeyboardInput {
        key: dereth_input::keys::Key::new(vk, 0),
        pressed,
        text: None,
    };
    ed.queue(key(0x11, true));
    crate::hold_key(ed, 0x53, 1);
    ed.queue(key(0x11, false));
    ed.frame();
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

/// A world that starts from the one month of another, where somebody stands in Holtburg, and the
/// file of its own rows, which says `rows`; and its editor, which has read who stands there.
fn begun(tag: &str, rows: &str, month_files: Option<&Path>) -> (ScratchDir, PathBuf, EditorApp) {
    begun_read(tag, rows, month_files, |whole| whole)
}

/// [`begun`], its rows read with what `reads` makes of their reader.
fn begun_read(
    tag: &str,
    rows: &str,
    month_files: Option<&Path>,
    reads: impl FnOnce(Reader) -> Reader,
) -> (ScratchDir, PathBuf, EditorApp) {
    dereth_dat::testing::require_dats();
    let dir = ScratchDir::new(tag).unwrap();
    let pair = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/foundry/tests/cpu/world/row_sql_pair");
    let put = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    };
    let month = "2003-06-heart";
    put(
        "other/world.toml",
        "key = \"other\"\npacks = [\"base\"]\nlineage = [\"2003-06-heart\"]\n[base]\ndate = \"1999-11-02\"\n",
    );
    put("other/base/pack.toml", "name = \"base\"\nversion = \"1\"\n");
    let weenie = std::fs::read_to_string(pair.join("weenie-100.toml")).unwrap();
    put("other/base/weenie/00100.toml", &weenie);
    put(
        "other/base/landblock/A9B4.toml",
        &standing_at(0x7A9B_4900, 90.0),
    );
    put(
        &format!("other/patches/{month}/patch.toml"),
        "id = \"2003-06-heart\"\ntitle = \"Heart\"\ndate = \"2003-06-19\"\nafter = \"\"\npacks = []\n",
    );
    put(
        "mine/patches/2003-07-one/patch.toml",
        "id = \"2003-07-one\"\ntitle = \"One\"\ndate = \"2003-07-01\"\nafter = \"2003-06-heart\"\npacks = [\"own\"]\n",
    );
    let pack = put(
        "mine/patches/2003-07-one/packs/own/pack.toml",
        "name = \"own\"\nversion = \"1\"\n",
    );
    let file = put("mine/patches/2003-07-one/packs/own/rows.toml", rows);
    let world = put(
        "mine/world.toml",
        "format_version = 1\nkey = \"mine\"\ngame = \"ac1\"\nlineage = [\"2003-07-one\"]\n[from]\nkey = \"other\"\nmonth = \"2003-06-heart\"\nworld = \"../other/world.toml\"\n",
    );
    let schema = pair.join("schema.json");
    let mut more = vec!["--schema", schema.to_str().unwrap()];
    more.extend(
        month_files
            .iter()
            .flat_map(|f| ["--on", f.to_str().unwrap()]),
    );
    // What is offered of a month's files is read from them, not from what an earlier run kept.
    let kept = dir.path().join("kept");
    if month_files.is_some() {
        more.extend(["--thumbnails", kept.to_str().unwrap()]);
    }
    let mut ed = editor_with(&world, &more);
    let words = std::fs::read_to_string(&schema).unwrap();
    let pack = ("own".to_owned(), pack.parent().unwrap().to_owned());
    let (known, of) = (stamps(world.parent().unwrap()), world.clone());
    let reader = Reader::new(move || {
        Reading::of(&of, &Schema::read(&words).unwrap(), &pack, || {
            let lineage = lyceum_annals::repository::lineage(&of)?;
            let words = lyceum_annals::Schema::of_text(&words)?;
            lyceum_annals::Annals::open(&lineage, words, None, &|_| Err("not kept".into()))
        })
    });
    ed.read_rows_with(reads(reader), known);
    ed.wait_for_names().unwrap();
    frames(&mut ed, 2);
    (dir, file, ed)
}

/// The row of somebody with the number `guid` in Holtburg, so many meters east.
fn standing_at(guid: u32, east: f32) -> String {
    format!("[[placement]]\nguid = {guid:#010X}\nclass = 100\ncell = 0xA9B40001\nat = [{east:?}, 100.0, 66.0]\nrotation = [1.0, 0.0, 0.0, 0.0]\n")
}

/// Draws until `is` so: the files are looked at on a thread of its own.
fn until(ed: &mut EditorApp, what: &str, is: impl Fn(&EditorApp) -> bool) {
    let began = Instant::now();
    while !is(ed) {
        assert!(began.elapsed() < Duration::from_secs(120), "never {what}");
        ed.frame();
    }
    frames(ed, 2);
}

#[test]
fn a_typing_mistake_in_a_worlds_rows_is_shown_with_its_line_until_it_is_fixed() {
    let _gpu = gpu_lock();
    let right = standing_at(0x7A9B_4901, 95.0);
    let wrong = right.replace("guid = 0x", "guid = 0X");
    let (_dir, file, mut ed) = begun("editor-row-mistake", &wrong, None);
    let who = |ed: &EditorApp| {
        let all = ed.session.spawns().into_iter().map(|s| s.guid);
        all.collect::<std::collections::BTreeSet<_>>()
    };
    let told = |ed: &EditorApp, ends: &str| {
        let said = ed.mistake_words().unwrap_or_default();
        let begins = "Line 2 of patches/2003-07-one/packs/own/rows.toml has a mistake: write 0x with a small x. ";
        assert!(said.starts_with(begins) && said.ends_with(ends), "{said}");
        assert!(ed.content.mistake_rect.is_some(), "and in the window");
    };
    // It was there before the editor was.
    told(&ed, "aren't shown until this is fixed.");
    assert!(who(&ed).is_empty());
    let fix = "Fix line 2 of patches/2003-07-one/packs/own/rows.toml first.";
    assert_eq!(ed.play_month(), Err(fix.to_owned()));
    ed.capture(&shots("content").join("04-mistake.png"))
        .unwrap();
    std::fs::write(&file, &right).unwrap();
    until(&mut ed, "read", |ed| who(ed).len() == 2);
    assert_eq!((ed.mistake_words(), ed.content.mistake_rect), (None, None));

    // And it comes while the editor is open: everybody stays, and nothing is written there.
    let moves = |ed: &mut EditorApp, east: f32| {
        let all = ed.session.spawns().into_iter();
        let moved = all.into_iter().find(|s| s.guid == "0x7A9B4901");
        let moved = moved.expect("it stands");
        let origin = dereth_primitives::Vec3::new(east, 100.0, 66.0);
        ed.edit(&Edit::Op(Op::MoveSpawn {
            file: moved.file,
            guid: moved.guid,
            origin,
            heading: 0.0,
        }))
        .map(|_| ())
    };
    moves(&mut ed, 97.0).unwrap();
    std::fs::write(&file, &wrong).unwrap();
    until(&mut ed, "noticed", |ed| ed.mistake_words().is_some());
    told(&ed, "stay as they were until this is fixed.");
    assert_eq!(who(&ed).len(), 2);
    assert_eq!(moves(&mut ed, 98.0), Err(fix.to_owned()));
    save(&mut ed);
    assert_eq!(ed.panels.message, fix);
    assert!(ed.session.unsaved());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), wrong);

    // Fixed, it is read, and what was changed here is changed in it and can be saved.
    std::fs::write(&file, &right).unwrap();
    until(&mut ed, "read again", |ed| ed.mistake_words().is_none());
    assert_eq!(who(&ed).len(), 2);
    save(&mut ed);
    assert!(!ed.session.unsaved(), "{}", ed.panels.message);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains("97.0") && !saved.contains("95.0"), "{saved}");
}

#[test]
fn what_is_wrong_in_the_month_a_world_starts_from_is_no_fault_of_the_worlds() {
    use dereth_assets::CellLandblock;
    use dereth_dat::ModernDat;
    use dereth_primitives::DataId;
    use lyceum_foundry::compile::{write_overlay, Compiled, Staged};

    let _gpu = gpu_lock();
    dereth_dat::testing::require_dats();
    let dir = ScratchDir::new("editor-month-faults").unwrap();
    // In the month's files open sea says it has statics, and has none.
    let sea = DataId(0x0A0A_FFFF);
    let files = lyceum_foundry::dats::DatSet::open(&dereth_dat::testing::dat_dir()).unwrap();
    let bytes = files.cell.read(sea).unwrap();
    let mut land = files.decode::<CellLandblock>(sea, &bytes).unwrap();
    assert_eq!(land.lbi_exists, 0);
    land.lbi_exists = 1;
    let bytes = land.encode().into();
    let mut month = Compiled::default();
    let cells = month.records.entry(ModernDat::Cell).or_default();
    cells.insert(sea.raw(), Staged { bytes, version: 1 });
    let overlay = dir.path().join("month");
    write_overlay(&month, &files, "month", &overlay).unwrap();

    let (_dir, _, mut ed) = begun("editor-month-world", "", Some(&overlay));
    assert!(ed.faults.is_empty(), "{:?}", ed.faults);
    let raise = |ed: &mut EditorApp, landblock: u16| {
        let (x, y, radius) = (96.0, 96.0, 10.0);
        let brush = Brush::Raise(3);
        ed.edit(&Edit::Brush {
            brush,
            landblock,
            x,
            y,
            radius,
        })
        .unwrap();
    };
    raise(&mut ed, HOLTBURG);
    assert!(ed.faults.is_empty(), "{:?}", ed.faults);
}

/// A month with Holtburg, one dungeon and no cottage, over files with everything: what those have
/// more isn't offered.
#[test]
fn a_world_that_starts_from_a_month_is_offered_the_months_models_buildings_and_pieces_alone() {
    use dereth_dat::ModernDat;
    use dereth_primitives::DataId;
    use lyceum_foundry::compile::{write_overlay, Compiled};

    const COTTAGE: u32 = 0x0100_2228;
    const DUNGEON: u16 = 0x0163;
    let _gpu = gpu_lock();
    dereth_dat::testing::require_dats();
    let dir = ScratchDir::new("editor-month-offers").unwrap();
    let files = lyceum_foundry::dats::DatSet::open(&dereth_dat::testing::dat_dir()).unwrap();
    let mut month = Compiled::default();
    let gone = month.tombstones.entry(ModernDat::Cell).or_default();
    for id in files.cell.iter_ids().map(DataId::raw) {
        let (lb, n) = (id >> 16, id & 0xFFFF);
        let kept = [u32::from(HOLTBURG), u32::from(DUNGEON)].contains(&lb);
        if !kept && n != 0xFFFF {
            gone.insert((id, 0));
        }
    }
    let gone = month.tombstones.entry(ModernDat::Portal).or_default();
    gone.insert((COTTAGE, 0));
    let overlay = dir.path().join("month");
    write_overlay(&month, &files, "month", &overlay).unwrap();

    let (_dir, _, mut ed) = begun("editor-month-offer", "", Some(&overlay));
    ed.panels.filter = "01002228".into();
    assert!(ed.browser_list().is_empty(), "{:?}", ed.browser_list());
    let town = ed.session.statics(HOLTBURG).unwrap();
    let standing = |m: DataId| town.buildings.iter().any(|b| b.id == m);
    let offered = ed.session.buildings().unwrap().gallery();
    assert!(!offered.is_empty() && offered.iter().all(|e| standing(e.model)));
    assert!(ed.pull.dungeons.is_empty(), "{:?}", ed.pull.dungeons);
    ed.wait_for_pieces();
    let looks = ed.kit.families.iter().flat_map(|f| &f.landblocks);
    let looks: Vec<u16> = looks.map(|(lb, _)| *lb).collect();
    assert!(looks.contains(&DUNGEON), "{looks:04X?}");
    let month = [DUNGEON, HOLTBURG];
    assert!(looks.iter().all(|lb| month.contains(lb)), "{looks:04X?}");
}

/// Edit Content downloads it in its own window.
#[test]
fn a_missing_database_is_told_of_and_looked_for_again_when_the_person_comes_back() {
    let _gpu = gpu_lock();
    let here = Arc::new(AtomicBool::new(false));
    let is_here = Arc::clone(&here);
    let (_dir, file, mut ed) = begun_read("editor-no-database", "", None, |whole| {
        Reader::new(move || match is_here.load(Ordering::Relaxed) {
            true => whole.read(),
            false => Reading {
                stands: Err("known.sql is not in C:/".to_owned()),
                mistakes: Vec::new(),
                to_get: true,
            },
        })
    });
    let said = ed.mistake_words().unwrap();
    assert!(said.contains("Click Edit Content to download it"), "{said}");
    assert!(ed.content.mistake_rect.is_some(), "and in the window");

    // The world may have no rows of its own yet.
    std::fs::remove_file(file).unwrap();
    here.store(true, Ordering::Relaxed);
    ed.shell_came_back();
    until(&mut ed, "read", |ed| !ed.session.spawns().is_empty());
    assert_eq!((ed.mistake_words(), ed.content.mistake_rect), (None, None));
}

#[test]
fn a_row_with_a_wrong_name_in_it_is_shown_with_its_line() {
    let _gpu = gpu_lock();
    let right = standing_at(0x7A9B_4901, 95.0);
    let begins = |line: u32| {
        format!("Line {line} of patches/2003-07-one/packs/own/rows.toml has a mistake: ")
    };
    let hidden = " Spawns and doors aren't shown until this is fixed.";
    for (tag, rows, said) in [
        (
            "field",
            format!("{right}colour = 3\n"),
            begins(7) + "a placement has no field called colour.",
        ),
        (
            "class",
            right.replace("class", "clas"),
            begins(3) + "a placement has no field called clas." + hidden,
        ),
        (
            "kind",
            right.replace("placement", "placment"),
            begins(1) + "there's no kind of row called placment.",
        ),
    ] {
        let (_dir, _, ed) = begun(&format!("editor-row-{tag}"), &rows, None);
        assert_eq!(ed.mistake_words(), Some(said));
        assert!(ed.content.mistake_rect.is_some());
    }
}
