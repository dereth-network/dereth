//! Behaviour: none (the starter's command line, as the host's own settings and plugins read it)

use std::path::PathBuf;

use dereth_plugin_host_retail::settings::{HostSettings, StartPlan};

fn plan(args: &[&str]) -> Result<StartPlan, String> {
    StartPlan::parse(args.iter().map(|a| (*a).to_owned()))
}

#[test]
fn a_tests_plugins_are_folders_given_after_test_and_read_whole() {
    let p = plan(&[
        "--test",
        "--plugin",
        "C:\\t\\one",
        "--plugin",
        "two",
        "a.exe",
    ])
    .unwrap();
    assert_eq!(
        p.settings.plugins,
        [PathBuf::from("C:\\t\\one"), PathBuf::from("two")]
    );
    let dir = std::env::temp_dir().join(format!("dereth-retail-plugin-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("ui")).unwrap();
    std::fs::write(dir.join("plugin.toml"), "id = \"test.x\"").unwrap();
    std::fs::write(dir.join("ui").join("main.lua"), "print(1)").unwrap();
    let package = dereth_plugin_host_retail::host::package_in(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    let package = package.expect("the folder reads");
    assert_eq!(
        package.files.keys().map(String::as_str).collect::<Vec<_>>(),
        ["plugin.toml", "ui/main.lua"]
    );
    assert_eq!(package.files["ui/main.lua"], b"print(1)");
}

/// `--high-memory`, a test's only, has the host keep the client out of the address space below
/// two gigabytes: each free stretch there, cut to whole multiples of the system's allocation
/// granularity, and none above it.
/// A player's start hands the host no plugin to run outright, so none comes with the host: only a
/// test's start names its own.
#[test]
fn a_players_start_runs_no_plugin_of_the_hosts_own_and_a_tests_runs_its_named_ones() {
    let player = plan(&["--settings-folder", "C:\\s", "a.exe"]).unwrap();
    assert!(dereth_plugin_host_retail::host::named(&player.settings)
        .unwrap()
        .is_empty());
    let dir = std::env::temp_dir().join(format!("dereth-retail-named-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plugin.toml"), "id = \"test.named\"").unwrap();
    let test = plan(&["--test", "--plugin", dir.to_str().unwrap(), "a.exe"]).unwrap();
    let named = dereth_plugin_host_retail::host::named(&test.settings).unwrap();
    assert_eq!(named.len(), 1);
    assert!(named[0].files.contains_key("plugin.toml"));
    let _ = std::fs::remove_dir_all(&dir);
    let missing = plan(&["--test", "--plugin", "no-such-folder", "a.exe"]).unwrap();
    assert!(dereth_plugin_host_retail::host::named(&missing.settings)
        .unwrap_err()
        .starts_with("a test's plugin: "));
}

#[test]
fn high_memory_is_a_tests_and_reserves_every_free_stretch_below_two_gigabytes() {
    use dereth_plugin_host_retail::fixes::low_reservations;
    let p = plan(&["--test", "--high-memory", "a.exe"]).expect("it reads");
    assert!(p.settings.high_memory);
    assert_eq!(HostSettings::parse(&p.settings.to_text()), p.settings);
    let e = plan(&["--high-memory", "a.exe"]).unwrap_err();
    assert!(e.contains("--high-memory is only for --test"), "{e}");
    const G: u32 = 0x1_0000;
    const TWO_GB: u32 = 0x8000_0000;
    assert_eq!(
        low_reservations(
            &[
                // Whole already.
                (0x0002_0000, 0x0003_0000),
                // Starts and ends inside a granule: cut in from both ends.
                (0x0005_1000, 0x0003_0000),
                // Smaller than a granule once cut: nothing.
                (0x0009_1000, 0x0000_F000),
                // Across two gigabytes: up to it.
                (0x7FFF_0000, 0x0002_0000),
                // Above it: nothing.
                (0x8001_0000, 0x0001_0000),
            ],
            G,
            TWO_GB
        ),
        [
            (0x0002_0000, 0x0003_0000),
            (0x0006_0000, 0x0002_0000),
            (0x7FFF_0000, 0x0001_0000),
        ]
    );
}

/// `--count-palettes`, a test's only, counts the palettes the client's two modified-palette makers
/// make (told by where the palettes' maker returns to; the data files' own aren't counted) and
/// those it frees (let go of at a count of one; a palette still referenced isn't freed, and one
/// not counted is ignored), and says so once a minute.
#[test]
fn a_tests_palette_count_counts_the_makers_palettes_made_and_freed() {
    use dereth_plugin_host_retail::fixes::{PaletteCount, PALETTE_LINE_EVERY};
    let p = plan(&["--test", "--count-palettes", "a.exe"]).expect("it reads");
    assert!(p.settings.count_palettes);
    assert_eq!(HostSettings::parse(&p.settings.to_text()), p.settings);
    let e = plan(&["--count-palettes", "a.exe"]).unwrap_err();
    assert!(e.contains("--count-palettes is only for --test"), "{e}");
    const COPY: u32 = 0x10;
    const SWAPS: u32 = 0x20;
    let mut c = PaletteCount::new(COPY, SWAPS);
    assert_eq!(
        c.due(0.0).as_deref(),
        Some("palettes: made 0+0, freed 0, live 0")
    );
    c.made(0x100, COPY);
    c.made(0x200, SWAPS);
    c.made(0x300, SWAPS);
    // The data files' own palette: not counted, nor its letting go.
    c.made(0x400, 0x30);
    assert!(!c.tracked(0x400));
    c.let_go(0x400, 1);
    // Still referenced: not freed.
    c.let_go(0x200, 2);
    assert!(c.tracked(0x200));
    // The last reference: freed, and no longer counted.
    c.let_go(0x200, 1);
    c.let_go(0x100, 1);
    assert!(!c.tracked(0x100));
    c.let_go(0x100, 1);
    assert_eq!(c.line(), "palettes: made 1+2, freed 2, live 1");
    assert_eq!(c.due(PALETTE_LINE_EVERY - 1.0), None);
    assert_eq!(
        c.due(PALETTE_LINE_EVERY).as_deref(),
        Some("palettes: made 1+2, freed 2, live 1")
    );
}

/// The host's log opens with the library's build, the commit it was built from, and how many
/// entries its hook table has, so a log says which host wrote it.
#[test]
fn the_hosts_log_opens_with_its_build_and_its_hook_tables_size() {
    let entries = dereth_plugin_host_retail::table::Table::built_in()
        .expect("the table")
        .entries
        .len();
    let build = dereth_plugin_host_retail::BUILD;
    assert!(!build.is_empty());
    assert_eq!(
        dereth_plugin_host_retail::build_line(),
        format!("Dereth's plugin host, build {build}: {entries} hook table entries.")
    );
}
