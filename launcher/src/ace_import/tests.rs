//! Behaviour: none (tooling: an ACE server imported into a hosted world, against a stand-in for the import tool).

use super::*;
use std::cell::RefCell;

/// An answer of the command, with everything in it.
const ANSWER: &str = r#"{"counts":{"accounts":2,"characters":5,"items":900,"houses":1,"allegiances":1,"deleted_characters":3},
"world":{"release":"ACE-World v0.9.281","changes":143,"changes_unknown":null},
"settings":[{"name":"xp_modifier","value":2.5,"default":1}],"new_defaults":[{"name":"chess","value":false,"default":true}],
"stays_behind":{"mods":["Bank"],"mods_sought":null,"tables":[{"name":"vote","rows":12}],"other":["A file"]},
"needs":[{"kind":"character-name","what":"Two are named Rae","then":"One is renamed","was":"Rae","is":"Rae II"}],
"warnings":["ACE is running"],"loose_ends":["An item is nobody's"],"port":9000,"world_name":"Frostfell","folder":null,"text":"Everything","later":1}"#;

fn answer() -> String {
    ANSWER.replace('\n', "")
}

/// A command that prints `lines` and ends as `ended`, and what it was asked.
#[allow(clippy::type_complexity)]
fn command<'a>(
    lines: &'a [String],
    ended: Result<(), &'a str>,
    asked: &'a RefCell<Vec<String>>,
) -> impl Fn(&[OsString], &mut dyn FnMut(&str)) -> Result<(), String> + 'a {
    move |args, line| {
        *asked.borrow_mut() = args.iter().map(|a| a.to_string_lossy().into()).collect();
        lines.iter().for_each(|l| line(l));
        ended.map_err(str::to_owned)
    }
}

/// An ACE server's folder with a `Config.js`, and three dumps beside it.
fn ace() -> (tempfile::TempDir, From, From) {
    let temp = tempfile::tempdir().unwrap();
    let file = |name: &str| {
        let file = temp.path().join(name);
        std::fs::write(&file, "").unwrap();
        file
    };
    let folder = From::Folder {
        folder: temp.path().to_path_buf(),
    };
    let files = From::Files {
        accounts: file("auth.sql"),
        characters: file("shard.sql"),
        world: file("world.sql"),
        settings: Some(file(CONFIG)),
    };
    (temp, folder, files)
}

/// The command is given ACE's settings file, or the three dumps with it.
#[test]
fn a_check_reads_the_databases_config_js_names_or_the_dumps() {
    let (temp, folder, files) = ace();
    let at = |name: &str| temp.path().join(name).display().to_string();
    let asked = RefCell::new(Vec::new());
    let lines = [answer()];
    let run = command(&lines, Ok(()), &asked);
    let rest = ["--dats", "dats", "--check", "--json", "--progress"];

    check(&run, &folder, Path::new("dats"), &|_| {}).unwrap();
    let config = at(CONFIG);
    assert_eq!(
        *asked.borrow(),
        [&["ace", "--config", &config], &rest[..]].concat()
    );

    check(&run, &files, Path::new("dats"), &|_| {}).unwrap();
    let (auth, shard, world) = (at("auth.sql"), at("shard.sql"), at("world.sql"));
    let dumps = [
        "ace", "--auth", &auth, "--shard", &shard, "--world", &world, "--config", &config,
    ];
    assert_eq!(*asked.borrow(), [&dumps[..], &rest[..]].concat());
}

/// The page gives the two kinds of source as it has them.
#[test]
fn the_pages_choice_is_a_folder_or_files() {
    let folder = serde_json::from_str(r#"{"by":"folder","folder":"C:\\ACE"}"#);
    assert_eq!(
        folder.ok(),
        Some(From::Folder {
            folder: r"C:\ACE".into()
        })
    );
    let files = r#"{"by":"files","accounts":"a","characters":"c","world":"w","settings":null}"#;
    let wanted = From::Files {
        accounts: "a".into(),
        characters: "c".into(),
        world: "w".into(),
        settings: None,
    };
    assert_eq!(serde_json::from_str(files).ok(), Some(wanted));
}

/// The folder may be the one above the server's. One with no `Config.js`, or with two servers, is
/// refused before anything is run.
#[test]
fn the_folder_needs_one_config_js() {
    let temp = tempfile::tempdir().unwrap();
    let asked = RefCell::new(Vec::new());
    let run = command(&[], Ok(()), &asked);
    let from = From::Folder {
        folder: temp.path().to_path_buf(),
    };
    let refused = || check(&run, &from, Path::new("dats"), &|_| {}).unwrap_err();
    assert!(refused().contains("There is no Config.js in"));
    for (name, one) in [("Server", true), ("Old", false)] {
        std::fs::create_dir(temp.path().join(name)).unwrap();
        std::fs::write(temp.path().join(name).join(CONFIG), "").unwrap();
        let found = config_in(temp.path());
        assert_eq!(found.is_ok(), one, "{found:?}");
    }
    assert!(refused().contains("More than one folder"));
    assert!(asked.borrow().is_empty());
}

/// The steps are told as they come, what is printed for a person is passed over, and the last line
/// is the answer, also when something in it needs a yes, which the command ends as a failure for.
#[test]
fn the_answer_is_the_last_line_and_may_need_a_yes() {
    let (_temp, folder, _) = ace();
    let asked = RefCell::new(Vec::new());
    let lines = [
        r#"{"step":"reading-characters","done":5,"total":10}"#.to_owned(),
        "2 accounts".into(),
        answer(),
    ];
    let told = RefCell::new(Vec::new());
    let run = command(&lines, Err("Something needs a yes."), &asked);
    let report = check(&run, &folder, Path::new("dats"), &|s| {
        told.borrow_mut().push(s)
    })
    .unwrap();
    assert_eq!((told.borrow()[0].done, told.borrow().len()), (Some(5), 1));
    assert_eq!((report.counts.items, report.port), (900, Some(9000)));
    assert_eq!(report.world.changes, Some(143));
    assert_eq!(report.stays_behind.mods, Some(vec!["Bank".into()]));
    assert_eq!(report.needs[0].is.as_deref(), Some("Rae II"));
    assert_eq!(report.settings[0].value, 2.5);
    // Mods that weren't looked for aren't none.
    let unsought = answer().replace(r#""mods":["Bank"]"#, r#""mods":null"#);
    let report: Report = serde_json::from_str(&unsought).unwrap();
    assert_eq!(report.stays_behind.mods, None);
}

/// A check that fails says why, in words a person can use.
#[test]
fn a_check_that_fails_says_why() {
    let (_temp, folder, _) = ace();
    let asked = RefCell::new(Vec::new());
    let fails = |lines: &[String], ended| {
        check(
            &command(lines, ended, &asked),
            &folder,
            Path::new("dats"),
            &|_| {},
        )
        .unwrap_err()
    };
    assert_eq!(
        fails(&[], Err("MySQL isn't running.")),
        "MySQL isn't running."
    );
    assert_eq!(
        fails(&[], Err("empyrean-import ace: No MySQL answers.")),
        "No MySQL answers."
    );
    assert!(fails(&[], Err(TOO_OLD)).contains("update Empyrean first"));
    assert_eq!(fails(&[], Ok(())), NO_ANSWER);
    assert_eq!(fails(&[], Err("")), NO_ANSWER);
    assert_eq!(fails(&[answer()], Err(STOPPED)), STOPPED);
    // An answer with nothing to say yes to isn't why it failed.
    let clean = serde_json::to_string(&Report::default()).unwrap();
    assert_eq!(
        fails(&[clean], Err("The disk is full.")),
        "The disk is full."
    );
}

/// A full path on the computer the tests run on.
const GAMES: &str = if cfg!(windows) {
    "C:/Games/AC"
} else {
    "/games/ac"
};

fn settings() -> Settings {
    Settings {
        name: "Frostfell".into(),
        bind: "0.0.0.0".into(),
        port: 9002,
        status_port: 9107,
        dats: GAMES.into(),
        ..Settings::default()
    }
}

/// The yes is passed on only when it was given; without it, a world that needs one now wasn't made,
/// and the person checks again.
#[test]
fn what_the_operator_agreed_to_is_passed_on_and_nothing_else() {
    let (_temp, folder, _) = ace();
    let asked = RefCell::new(Vec::new());
    let lines = [answer()];
    let run = command(&lines, Ok(()), &asked);
    write(&run, &folder, &settings(), true, Path::new("out"), &|_| {}).unwrap();
    let args = asked.borrow().clone();
    let given = [
        "--out",
        "out",
        "--name",
        "Frostfell",
        "--listen",
        "0.0.0.0:9002",
        "--dats",
        GAMES,
        "--json",
        "--progress",
        "--yes",
    ];
    assert_eq!(args[3..], given);

    let run = command(&lines, Err("It needs a yes."), &asked);
    let why = write(&run, &folder, &settings(), false, Path::new("out"), &|_| {});
    assert_eq!(why.unwrap_err(), CHANGED);
    assert!(!asked.borrow().contains(&"--yes".to_owned()));
    let why = write(&run, &folder, &settings(), true, Path::new("out"), &|_| {});
    assert_eq!(why.unwrap_err(), "It needs a yes.");
}

/// A hosted world's folder with what the command wrote in it.
fn written() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let made = temp.path().join(FOLDER);
    std::fs::create_dir(&made).unwrap();
    std::fs::write(temp.path().join("empyrean.toml"), "").unwrap();
    for file in ["world.pack", "auth.db", "shard.db", "report.txt"] {
        std::fs::write(made.join(file), file).unwrap();
    }
    let config = "[server]\nworld_name = \"Old\"\nworld_pack_path = \"world.pack\"\n\
        [server.network]\nport = 9000\nmaximum_allowed_sessions = 77\n\
        [server.accounts]\nallow_auto_account_creation = false\n\
        [properties.double]\nxp_modifier = 2.5\n";
    std::fs::write(made.join("empyrean.toml"), config).unwrap();
    temp
}

/// What the command wrote becomes the world's own, with the operator's settings kept and the name,
/// the port and the data files the page asked for. No release replaces its world.
#[test]
fn an_import_becomes_the_hosted_world() {
    let temp = written();
    let dir = temp.path();
    let keep =
        |text: &str| std::fs::write(dir.join("empyrean.toml"), text).map_err(|e| e.to_string());
    take_in(dir, &settings(), Some("ACE-World v0.9.281".into()), keep).unwrap();
    for file in ["world.pack", "auth.db", "shard.db", "report.txt"] {
        assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), file);
    }
    assert!(!dir.join(FOLDER).exists());
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
    let now = Settings::from_config(&text).unwrap();
    assert_eq!(
        (now.name.as_str(), now.port, now.status_port),
        ("Frostfell", 9002, 9107)
    );
    assert_eq!((now.bind.as_str(), now.dats), ("0.0.0.0", GAMES.into()));
    assert_eq!((now.max_players, now.accounts), (77, false));
    assert!(text.contains("xp_modifier = 2.5"), "{text}");

    let shown = host_world::view(dir).unwrap().from_ace;
    assert_eq!(shown.as_deref(), Some("ACE-World v0.9.281"));
    // Its era changed, it plays another world database.
    std::fs::write(
        dir.join("empyrean.toml"),
        text.replace("world.pack", "world.pack.infiltration"),
    )
    .unwrap();
    assert_eq!(host_world::view(dir).unwrap().from_ace, None);
}

/// One whose settings don't hold, or that would write over a file, isn't taken for a world.
#[test]
fn an_import_that_cannot_be_put_in_place_is_unfinished() {
    let temp = written();
    let refused = take_in(temp.path(), &settings(), None, |_| Err("No.".into()));
    assert_eq!(refused.unwrap_err(), "No.");
    assert!(temp.path().join(FOLDER).is_dir());

    let temp = written();
    std::fs::write(temp.path().join("shard.db"), "another").unwrap();
    let refused = take_in(temp.path(), &settings(), None, |_| Ok(()));
    assert!(refused.unwrap_err().contains("is there already"));
    let kept = std::fs::read_to_string(temp.path().join("shard.db")).unwrap();
    assert_eq!(kept, "another");
}

/// One check runs at a time, says how far it is, and can be stopped.
#[test]
fn one_check_runs_at_a_time() {
    let shared = Shared::default();
    let checking = Checking::begin(&shared).unwrap();
    assert!(Checking::begin(&shared).is_err());
    checking.at(Step::named("comparing"));
    assert_eq!(view(&shared).checking, Some(Step::named("comparing")));
    drop(checking);
    assert_eq!(view(&shared).checking, None);
    Checking::begin(&shared).unwrap();
}

/// Behaviour: none (the page's own link).
#[test]
fn the_guide_the_page_opens_has_the_section_it_names() {
    let page = include_str!("../../ui/ace.js");
    let guide = include_str!("../../../empyrean/SETUP.md");
    let section = page
        .split_once("/blob/main/empyrean/SETUP.md#")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(section, _)| section)
        .expect("the page links the guide");
    let anchor = |title: &str| -> String {
        title
            .to_lowercase()
            .chars()
            .filter_map(|c| match c {
                ' ' => Some('-'),
                c if c.is_alphanumeric() || c == '-' => Some(c),
                _ => None,
            })
            .collect()
    };
    assert!(
        guide
            .lines()
            .filter(|l| l.starts_with('#'))
            .any(|l| anchor(l.trim_start_matches('#').trim_start()) == section),
        "SETUP.md has no section {section}"
    );
}
