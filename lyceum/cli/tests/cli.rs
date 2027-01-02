//! Behaviour: none (tooling: the `lyceum` command's front end)
//! The command answers its usage, refuses what is not a command, says the client layer the
//! client builds in is current, and counts what a world changes.

use std::path::Path;
use std::process::Command;

fn lyceum(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_lyceum"))
        .args(args)
        .output()
        .expect("the lyceum command runs")
}

#[test]
fn the_command_answers_its_usage_and_refuses_what_is_not_a_command() {
    let help = lyceum(&["--help"]);
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    for command in [
        "lyceum new",
        "lyceum build",
        "lyceum validate",
        "lyceum edit",
        "lyceum bake",
        "lyceum export",
        "lyceum import",
        "lyceum facts",
        "lyceum layer",
        "lyceum fit",
        "lyceum heightmap export",
    ] {
        assert!(text.contains(command), "{command}: {text}");
    }
    // A command's own help is its own lines, whatever stands before the asking.
    for asked in [&["change", "--help"][..], &["change", "write", "-h"]] {
        let help = lyceum(asked);
        assert!(help.status.success());
        let text = String::from_utf8_lossy(&help.stdout).into_owned();
        assert!(text.contains("--though-refused"), "{text}");
        assert!(text.lines().all(|l| l.starts_with("lyceum change ")));
    }
    let wrong = lyceum(&["forge"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("forge is not a command"));
}

#[test]
fn export_refuses_an_unknown_server_or_era_before_opening_files() {
    let missing = [
        "export",
        "missing/world.toml",
        "--dats",
        "missing",
        "--out",
        "missing-out",
    ];
    let server = lyceum(&[&missing[..], &["--for", "mysql"]].concat());
    assert_eq!(server.status.code(), Some(2));
    let said = String::from_utf8_lossy(&server.stderr);
    assert!(said.contains("--for is empyrean, ace or gdle"), "{said}");
    let era = lyceum(&[&missing[..], &["--for", "ace", "--era", "tod"]].concat());
    assert_eq!(era.status.code(), Some(2));
    let said = String::from_utf8_lossy(&era.stderr);
    assert!(
        said.contains("--era is launch, infiltration or eor"),
        "{said}"
    );
    let launch = lyceum(&[&missing[..], &["--for", "ace", "--era", "launch"]].concat());
    assert_eq!(launch.status.code(), Some(2));
    let said = String::from_utf8_lossy(&launch.stderr);
    assert!(
        said.contains("Launch world export is not supported yet"),
        "{said}"
    );
    let quests = lyceum(&[&missing[..], &["--for", "ace", "--gdle-quests", "q.json"]].concat());
    assert_eq!(quests.status.code(), Some(2));
    let said = String::from_utf8_lossy(&quests.stderr);
    assert!(said.contains("--gdle-quests is for --for gdle"), "{said}");
    assert!(!Path::new("missing-out").exists());
}

#[test]
fn build_refuses_a_revision_with_check_before_opening_files() {
    let out = lyceum(&[
        "build",
        "missing/world.toml",
        "--dats",
        "missing",
        "--after",
        "missing/overlay",
        "--check",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("--after writes a revision"), "{said}");
    let help = String::from_utf8_lossy(&lyceum(&["--help"]).stdout).into_owned();
    assert!(help.contains("[--after <overlay>]"), "{help}");
}

#[test]
fn the_client_layer_the_client_builds_in_is_what_its_manifest_makes() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/client-runtime/assets/classic-portal/pack.tsv");
    let check = lyceum(&["layer", manifest.to_str().unwrap(), "--check"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert!(String::from_utf8_lossy(&check.stdout).contains("the container is current"));
}

#[test]
fn the_command_names_its_version_first() {
    let out = lyceum(&["--version"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        text.lines().next(),
        Some(format!("lyceum {}", env!("CARGO_PKG_VERSION")).as_str())
    );
    assert!(text.lines().any(|l| l.starts_with("target: ")), "{text}");
}

#[test]
fn fit_refuses_invalid_model_ids_and_sampling_before_opening_files() {
    for args in [
        vec!["fit", "--dats", "absent", "--model", "not-an-id"],
        vec![
            "fit",
            "--dats",
            "absent",
            "--model",
            "02000001",
            "--against",
            "03000001",
        ],
        vec![
            "fit", "--dats", "absent", "--model", "02000001", "--grid", "0",
        ],
        vec![
            "fit",
            "--dats",
            "absent",
            "--model",
            "02000001",
            "--directions",
            "129",
        ],
    ] {
        let out = lyceum(&args);
        assert_eq!(out.status.code(), Some(2));
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains("lyceum: fit"), "{error}");
        assert!(!error.contains("No such file"), "{error}");
    }
}

#[test]
fn edit_refuses_a_drop_it_cannot_read_before_opening_files() {
    for (args, says) in [
        (
            vec![
                "edit",
                "w.toml",
                "--dats",
                "absent",
                "add-building",
                "01002228",
                "A9B4",
                "1",
            ],
            "add-building takes <model> <landblock> <x> <y> <heading>",
        ),
        (
            vec![
                "edit",
                "w.toml",
                "--dats",
                "absent",
                "--bare",
                "--furnished",
                "3DC7/1",
                "add-building",
                "01002228",
                "A9B4",
                "1",
                "2",
                "3",
            ],
            "not both",
        ),
        (
            vec!["edit", "w.toml", "--dats", "absent", "carve", "1"],
            "carve is not an edit",
        ),
        (
            vec!["edit", "w.toml", "--dats", "absent"],
            "--edits, or one edit",
        ),
    ] {
        let out = lyceum(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains(says), "{args:?}: {error}");
        assert!(!error.contains("absent"), "{error}");
    }
}

#[test]
fn facts_prints_what_the_sample_world_changes_as_one_line_of_json() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/world.toml");
    let out = lyceum(&["facts", sample.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "{\"key\":\"sample-world\",\"era\":\"eor\",\"packs\":1,\"terrain\":1,\"statics\":6,\"buildings\":0,\"dungeons\":0,\"rooms\":0,\"spawns\":1,\"weenies\":1,\"textures\":1,\"models\":0}\n"
    );
}

#[test]
fn facts_refuses_a_missing_world_and_a_wrong_command_line() {
    let missing = lyceum(&["facts", "missing/world.toml"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).starts_with("lyceum: "));
    assert!(missing.stdout.is_empty());
    for args in [
        vec!["facts"],
        vec!["facts", "a/world.toml", "b/world.toml"],
        vec!["facts", "a/world.toml", "--dats", "absent"],
    ] {
        let out = lyceum(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            error.contains("facts takes a world file"),
            "{args:?}: {error}"
        );
    }
}

/// `pull-dungeon --cells-only` takes no value and reads no server database: its command line is
/// whole, and it goes on to its schema (missing here); an option it doesn't know is refused.
#[test]
fn pull_dungeon_takes_cells_only_as_a_switch_and_reads_no_database_for_it() {
    let out = lyceum(&[
        "pull-dungeon",
        "a/world.toml",
        "018F",
        "--into",
        "b/world.toml",
        "--dats",
        "absent",
        "--schema",
        "missing-schema.json",
        "--cells-only",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("missing-schema.json"), "{error}");
    assert!(!error.contains("takes a value"), "{error}");
    assert!(!error.contains("server database"), "{error}");
    let other = lyceum(&[
        "pull-dungeon",
        "a/world.toml",
        "018F",
        "--into",
        "b/world.toml",
        "--dats",
        "absent",
        "--schema",
        "missing-schema.json",
        "--cells-alone",
    ]);
    assert_eq!(other.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&other.stderr).contains("--cells-alone takes a value"));
}

/// `name` draws people's names from a world's name table of a heritage: the same seed gives the
/// same names, `--count` draws more after the first, and a heritage without a table is refused
/// with the ones there are.
#[test]
fn name_draws_the_same_names_for_a_seed_from_the_worlds_table() {
    let dir = std::env::temp_dir().join(format!("lyceum-cli-name-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("people/name_table")).unwrap();
    std::fs::write(
        dir.join("world.toml"),
        "key = \"names\"\npacks = [\"people\"]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("people/pack.toml"),
        "name = \"people\"\nversion = \"1\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("people/name_table/Sho.toml"),
        "[[name_table]]\nheritage = \"Sho\"\n[[name_table.slot]]\nparts = { Ko = 2, Ma = 1 }\n[[name_table.slot]]\nparts = { ri = 1, sen = 1 }\n",
    )
    .unwrap();
    let world = dir.join("world.toml");
    let world = world.to_str().unwrap();
    let args = [
        "name",
        world,
        "--heritage",
        "sho",
        "--seed",
        "2012392",
        "--count",
        "3",
    ];
    let once = lyceum(&args);
    assert!(
        once.status.success(),
        "{}",
        String::from_utf8_lossy(&once.stderr)
    );
    let names = String::from_utf8_lossy(&once.stdout).into_owned();
    assert_eq!(names.lines().count(), 3, "{names}");
    for n in names.lines() {
        assert!(
            ["Kori", "Kosen", "Mari", "Masen"].contains(&n),
            "{n} is drawn from the table"
        );
    }
    assert_eq!(String::from_utf8_lossy(&lyceum(&args).stdout), names);
    let none = lyceum(&["name", world, "--heritage", "Lugian", "--seed", "x"]);
    assert!(!none.status.success());
    let why = String::from_utf8_lossy(&none.stderr);
    assert!(
        why.contains("no name table of Lugian") && why.contains("Sho"),
        "{why}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Editing a world repository takes the server's schema of rows, its spawns being the layer's
/// placement rows: without one, and with no import tool where `--empyrean` says, it is refused
/// before the world's files are opened.
#[test]
fn edit_of_a_world_repository_without_the_servers_schema_is_refused() {
    let dir = std::env::temp_dir().join(format!("lyceum-cli-edit-repo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("world.toml"),
        "format_version = 1\ngame = \"ac1\"\nkey = \"r\"\npacks = []\nlineage = []\n",
    )
    .unwrap();
    std::fs::write(dir.join("edits.toml"), "").unwrap();
    let world = dir.join("world.toml");
    let edits = dir.join("edits.toml");
    let nowhere = dir.join("no-server");
    let out = lyceum(&[
        "edit",
        world.to_str().unwrap(),
        "--dats",
        "absent",
        "--edits",
        edits.to_str().unwrap(),
        "--empyrean",
        nowhere.to_str().unwrap(),
    ]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(2));
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("the server's schema of rows"), "{error}");
    assert!(!error.contains("absent"), "{error}");
}

#[test]
fn heightmap_export_refuses_a_range_it_cannot_read_before_opening_files() {
    for (args, says) in [
        (
            &["heightmap", "import", "w.toml", "A9B4"][..],
            "heightmap export takes",
        ),
        (
            &["heightmap", "export", "w.toml"][..],
            "heightmap export takes",
        ),
        (
            &["heightmap", "export", "w.toml", "A9B"][..],
            "four hex digits",
        ),
        (
            &["heightmap", "export", "w.toml", "A9B4", "FFB4"][..],
            "four hex digits",
        ),
        (
            &["heightmap", "export", "w.toml", "A9B4"][..],
            "takes --dats",
        ),
    ] {
        let out = lyceum(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(says), "{args:?}: {err}");
    }
}

#[test]
fn a_month_or_a_change_is_refused_when_its_line_says_too_little_or_too_much() {
    for (line, says) in [
        (
            &["month"][..],
            "month takes list, find, show, faults, rows, get or play",
        ),
        (&["month", "list"], "list takes a world file"),
        (&["month", "get"], "get takes a world file"),
        (
            &["month", "get", "world.toml", "--fetch"],
            "--fetch is not a flag here",
        ),
        (
            &["month", "find", "world.toml", "2012-02"],
            "find takes a world file, a month and a question",
        ),
        (
            &["month", "list", "world.toml", "--most", "4"],
            "--most is not a flag here",
        ),
        (
            &[
                "month",
                "find",
                "world.toml",
                "2012-02",
                "",
                "--most",
                "few",
            ],
            "--most must be a whole number",
        ),
        (
            &["month", "rows", "world.toml", "2012-02"],
            "rows takes a world file, a month and a new folder",
        ),
        (
            &[
                "month",
                "rows",
                "world.toml",
                "2012-02",
                "out",
                "--with",
                "a.toml",
                "--yours",
                "settings",
            ],
            "rows takes --with or --yours, not both",
        ),
        (
            &["month", "play", "world.toml"],
            "play takes a world file and a month",
        ),
        (
            &["change", "apply"],
            "change takes add, take, check, write, make, answer or of",
        ),
        (
            &["change", "take", "world.toml", "work.toml", "a.es"],
            "take takes --month <month>",
        ),
        (
            &["change", "answer", "world.toml", "a.zip"],
            "answer takes a world file, a change file and a review",
        ),
        (
            &["change", "check", "world.toml", "a.zip", "--dry-run"],
            "--dry-run is not a flag here",
        ),
        (
            &["change", "make", "world.toml", "work.toml"],
            "change make takes --out <file>",
        ),
        (
            &["change", "of", "world.toml", "--release", "world.toml"],
            "change of takes --release",
        ),
    ] {
        let out = lyceum(line);
        assert_eq!(out.status.code(), Some(2), "{line:?}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(said.contains(says), "{line:?}: {said}");
    }
}

/// What is done in a change set after its merge was stopped would be taken for merged with it.
#[test]
fn a_change_set_that_is_only_partly_merged_is_left_as_it_is() {
    let dir = std::env::temp_dir().join(format!("lyceum-cli-partly-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("work.toml");
    std::fs::write(&file, "format = 1\n").unwrap();
    std::fs::write(dir.join("work.toml.writing"), "").unwrap();
    let given = dir.join("a.txt");
    std::fs::write(&given, "").unwrap();
    let (name, given) = (file.to_str().unwrap(), given.to_str().unwrap());
    for what in ["add", "take"] {
        let mut args = vec!["change", what, "world.toml", name, given];
        if what == "take" {
            args.extend(["--month", "2001-01"]);
        }
        let out = lyceum(&args);
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success());
        assert!(
            said.contains("merging it was interrupted"),
            "{what}: {said}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "format = 1\n");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Some files of a world whose update was cut short are in another folder: read as it is, it would
/// seem to lack them.
#[test]
fn a_world_whose_update_isnt_finished_is_not_read() {
    let dir = std::env::temp_dir().join(format!("lyceum-cli-updated-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("mine")).unwrap();
    let world = dir.join("mine/world.toml");
    std::fs::write(&world, "key = \"mine\"\n").unwrap();
    let into = dir.join("rows");
    let rows = || {
        let (world, into) = (world.to_str().unwrap(), into.to_str().unwrap());
        let out = lyceum(&["month", "rows", world, "2001-06", into]);
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let words = "an update of this world isn't finished";
    assert!(!rows().contains(words));
    std::fs::create_dir_all(dir.join(".mine-fetching")).unwrap();
    let said = rows();
    assert!(said.contains(words), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn new_from_a_month_prints_the_new_worlds_file_and_says_in_one_line_why_it_cant() {
    let dir = std::env::temp_dir().join(format!("lyceum-cli-from-{}", std::process::id()));
    let other = dir.join("other/world.toml");
    std::fs::create_dir_all(dir.join("other/base")).unwrap();
    std::fs::write(
        &other,
        "key = \"other\"\npacks = [\"base\"]\n[base]\ndate = \"1999-11-02\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("other/base/pack.toml"), "name = \"base\"\n").unwrap();
    let new = |month: &str| {
        let (to, from) = (dir.join("mine"), other.to_str().unwrap());
        let to = to.to_str().unwrap();
        Command::new(env!("CARGO_BIN_EXE_lyceum"))
            .args([
                "new", to, "--from", from, "--month", month, "--title", "Mine",
            ])
            .env("LOCALAPPDATA", dir.join("user"))
            .env("XDG_DATA_HOME", dir.join("user"))
            .env("HOME", dir.join("user"))
            .output()
            .expect("the lyceum command runs")
    };
    let out = new("2003-06");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(said, "lyceum: other has no month 2003-06\n");
    let out = new("base");
    assert!(out.status.success());
    let said = String::from_utf8_lossy(&out.stdout);
    let world = dir.join("mine/world.toml");
    assert_eq!(std::path::Path::new(said.trim_end()), world);
    // Where the other world is is kept in the user's folder, and not in the new one.
    let text = std::fs::read_to_string(&world).unwrap();
    assert!(!text.contains("world ="), "{text}");
    assert!(dir.join("user").is_dir());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The sample world is found where this program is, in the checkout it was built in.
#[test]
fn new_with_the_sample_says_in_one_line_why_it_cant_be_copied() {
    let dir = std::env::temp_dir().join(format!("lyceum-cli-sample-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("other/base")).unwrap();
    let other = dir.join("other/world.toml");
    std::fs::write(&other, "key = \"other\"\npacks = [\"base\"]\n").unwrap();
    std::fs::write(dir.join("other/base/pack.toml"), "name = \"base\"\n").unwrap();
    let (to, from) = (dir.join("mine"), other.to_str().unwrap());
    let to = to.to_str().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_lyceum"))
        .args(["new", to, "--sample", "--from", from, "--title", "Mine"])
        .env("LOCALAPPDATA", dir.join("user"))
        .env("XDG_DATA_HOME", dir.join("user"))
        .env("HOME", dir.join("user"))
        .output()
        .expect("the lyceum command runs");
    assert_eq!(out.status.code(), Some(2));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.ends_with("world.toml isn't Dereth\n"), "{said}");
    assert_eq!(said.lines().count(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Without this the commands answer with a list of the fields a world of packs has.
#[test]
fn a_command_for_a_world_of_packs_says_so_of_one_that_starts_from_a_month() {
    let dir = std::env::temp_dir().join(format!("lyceum-cli-packs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("world.toml");
    std::fs::write(
        &file,
        "key = \"mine\"\ntitle = \"Mine\"\n[from]\nkey = \"dereth\"\nmonth = \"2014-05\"\n",
    )
    .unwrap();
    let world = file.to_str().unwrap();
    for args in [
        &["build", world, "--dats", "missing"][..],
        &["facts", world],
        &["upgrade", world, "--check"],
    ] {
        let out = lyceum(args);
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(said.contains("starts from a month"), "{args:?}: {said}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A mistyped folder would otherwise be checked as an overlay that changes nothing.
#[test]
fn an_overlay_folder_that_isnt_there_is_refused() {
    let said = |args: &[&str]| {
        let out = lyceum(args);
        assert_eq!(out.status.code(), Some(2));
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let bake = [
        "bake",
        "--overlay",
        "missing-overlay",
        "--dats",
        "missing",
        "--to",
        "missing-out",
    ];
    for args in [
        &[
            "validate",
            "--overlay",
            "missing-overlay",
            "--dats",
            "missing",
        ][..],
        &bake,
    ] {
        let said = said(args);
        assert!(said.contains("missing-overlay isn't a folder"), "{said}");
    }
    assert!(!Path::new("missing-out").exists());
}
