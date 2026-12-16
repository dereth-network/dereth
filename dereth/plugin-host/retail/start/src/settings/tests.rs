//! Behaviour: none (tooling: the starter's command line, and the settings the host is handed)

use std::path::PathBuf;

use super::{HostSettings, StartPlan};

fn plan(args: &[&str]) -> Result<StartPlan, String> {
    StartPlan::parse(args.iter().map(|a| (*a).to_owned()))
}

#[test]
fn the_options_come_before_the_client_and_the_rest_is_the_clients() {
    let p = plan(&[
        "--test",
        "--endpoint",
        "C:\\t\\ep.json",
        "--host",
        "host.dll",
        "C:\\AC\\acclient.exe",
        "-a",
        "--test",
        "-h",
        "127.0.0.1:9000",
    ])
    .expect("it reads");
    assert_eq!(p.client, PathBuf::from("C:\\AC\\acclient.exe"));
    assert_eq!(p.client_args, ["-a", "--test", "-h", "127.0.0.1:9000"]);
    assert_eq!(p.host, Some(PathBuf::from("host.dll")));
    assert!(p.settings.test);
    assert_eq!(p.settings.endpoint, Some(PathBuf::from("C:\\t\\ep.json")));
    let p = plan(&["--test", "--conformance", "C:\\t\\c.json", "a.exe"]).expect("it reads");
    assert_eq!(p.settings.conformance, Some(PathBuf::from("C:\\t\\c.json")));
    // `--` ends the options even before a client whose name starts like one.
    let p = plan(&["--", "--odd.exe", "x"]).expect("it reads");
    assert_eq!(p.client, PathBuf::from("--odd.exe"));
    assert!(!p.settings.test);
}

#[test]
fn a_missing_client_an_unknown_option_or_an_endpoint_without_a_test_is_refused() {
    for (args, says) in [
        (&[][..], "no client"),
        (&["--test"][..], "no client"),
        (&["--host"][..], "--host needs a value"),
        (&["--fast", "a.exe"][..], "unknown option --fast"),
        (&["--endpoint", "e.json", "a.exe"][..], "only for --test"),
        (
            &["--conformance", "c.json", "a.exe"][..],
            "--conformance is only for --test",
        ),
        (
            &["--plugin", "p", "a.exe"][..],
            "--plugin is only for --test",
        ),
    ] {
        let e = plan(args).unwrap_err();
        assert!(e.contains(says), "{args:?}: {e}");
        assert!(e.contains("usage:"), "{e}");
    }
}

#[test]
fn the_hosts_settings_cross_as_text_and_read_back_the_same() {
    let s = HostSettings {
        test: true,
        endpoint: Some(PathBuf::from("C:\\t\\ep.json")),
        conformance: Some(PathBuf::from("C:\\t\\conformance.json")),
        log: Some(PathBuf::from("C:\\t\\host.log")),
        plugins: vec![PathBuf::from("C:\\t\\one"), PathBuf::from("C:\\t\\two")],
        crash_dump: true,
        nav_hints: Some(PathBuf::from("C:\\t\\hints")),
        ..HostSettings::default()
    };
    assert_eq!(HostSettings::parse(&s.to_text()), s);
    assert_eq!(HostSettings::parse(""), HostSettings::default());
    assert_eq!(
        HostSettings::parse("later=1\ntest"),
        HostSettings {
            test: true,
            ..HostSettings::default()
        }
    );
}

/// The host's settings folder is the user's own (`Dereth\retail` in their application data, or
/// `DERETH_SETTINGS_DIR`), and never inside the retail client's folder: one that would be there,
/// letter case aside, or that is not an absolute path, is none, and the host keeps nothing on disk.
#[test]
fn the_hosts_settings_folder_is_the_users_own_and_never_inside_the_retail_clients_folder() {
    use super::settings_folder;
    use std::ffi::OsStr;
    let root = std::env::temp_dir().join("dereth-retail-settings-rule");
    let install = root.join("Turbine").join("Asheron's Call");
    let app_data = root
        .join("Users")
        .join("player")
        .join("AppData")
        .join("Roaming");
    let os = |p: &std::path::Path| p.as_os_str().to_owned();
    // The user's application data.
    assert_eq!(
        settings_folder(None, Some(&os(&app_data)), &install),
        Some(app_data.join("Dereth").join("retail"))
    );
    // A settings folder named for it, wherever the user keeps it.
    let own = root.join("elsewhere");
    assert_eq!(
        settings_folder(Some(&os(&own)), Some(&os(&app_data)), &install),
        Some(own)
    );
    // Never inside the client's folder, however it is named or written.
    for inside in [
        install.join("settings"),
        install.clone(),
        root.join("turbine").join("asheron's call").join("x"),
    ] {
        assert_eq!(
            settings_folder(Some(&os(&inside)), Some(&os(&app_data)), &install),
            None,
            "{}",
            inside.display()
        );
    }
    assert_eq!(settings_folder(None, Some(&os(&install)), &install), None);
    // Not a place at all: none.
    assert_eq!(
        settings_folder(Some(OsStr::new("relative")), None, &install),
        None
    );
    assert_eq!(settings_folder(None, None, &install), None);
}

/// A client fix is switched on or off for one start by its name, again for each, and the host is
/// handed the switches with its other settings; a fix there isn't, or a value that is neither on
/// nor off, is refused.
#[test]
fn a_client_fix_is_switched_for_one_start_by_name() {
    let p = plan(&[
        "--fix",
        "palette-leak=off",
        "--fix",
        "palette-leak=on",
        "a.exe",
    ])
    .expect("it reads");
    assert_eq!(
        p.settings.fixes,
        [
            ("palette-leak".to_owned(), false),
            ("palette-leak".to_owned(), true)
        ]
    );
    assert_eq!(HostSettings::parse(&p.settings.to_text()), p.settings);
    for (args, says) in [
        (
            &["--fix", "faster=on", "a.exe"][..],
            "no client fix called faster",
        ),
        (
            &["--fix", "palette-leak=yes", "a.exe"][..],
            "neither on nor off",
        ),
        (&["--fix", "palette-leak", "a.exe"][..], "<name>=on"),
        (&["--fix"][..], "--fix needs a value"),
    ] {
        let e = plan(args).unwrap_err();
        assert!(e.contains(says), "{args:?}: {e}");
    }
}

/// The player's file of client fixes sets each by name, true or false, over its default; what the
/// file gets wrong leaves the default and is said, and no file at all is every default.
#[test]
fn the_players_file_switches_each_client_fix_and_what_it_gets_wrong_is_said() {
    use crate::fixes::Switches;
    assert!(Switches::default().is_on("palette-leak"));
    let (s, said) = Switches::read("palette-leak = false\n");
    assert!(!s.is_on("palette-leak"));
    assert!(said.is_empty(), "{said:?}");
    let (s, said) = Switches::read("palette-leak = 1\nfaster = true\n");
    assert!(s.is_on("palette-leak"));
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].contains("faster") || said[1].contains("faster"),
        "{said:?}"
    );
    let (s, said) = Switches::read("palette-leak = = false");
    assert_eq!(s, Switches::default());
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(Switches::read(""), (Switches::default(), Vec::new()));
    assert!(!Switches::default().is_on("faster"));
}

/// `--start-behind`, a test's only, is handed to the host, which keeps the test's client behind.
#[test]
fn start_behind_is_a_tests_and_reaches_the_host() {
    let p = plan(&["--test", "--start-behind", "a.exe"]).expect("it reads");
    assert!(p.settings.start_behind);
    assert_eq!(HostSettings::parse(&p.settings.to_text()), p.settings);
    assert!(
        !plan(&["--test", "a.exe"])
            .expect("it reads")
            .settings
            .start_behind
    );
    let e = plan(&["--start-behind", "a.exe"]).unwrap_err();
    assert!(e.contains("--start-behind is only for --test"), "{e}");
}

/// `--refuse-exclusive`, a test's only, is handed to the host, which then refuses the client's
/// requests for exclusive full screen.
#[test]
fn refuse_exclusive_is_a_tests_and_reaches_the_host() {
    let p = plan(&["--test", "--refuse-exclusive", "a.exe"]).expect("it reads");
    assert!(p.settings.refuse_exclusive);
    assert_eq!(HostSettings::parse(&p.settings.to_text()), p.settings);
    assert!(
        !plan(&["--test", "a.exe"])
            .expect("it reads")
            .settings
            .refuse_exclusive
    );
    let e = plan(&["--refuse-exclusive", "a.exe"]).unwrap_err();
    assert!(e.contains("--refuse-exclusive is only for --test"), "{e}");
}

/// `--crash-dump`, a test's only, is handed to the host, which then writes a dump when the client
/// crashes.
#[test]
fn crash_dump_is_a_tests_and_reaches_the_host() {
    let p = plan(&["--test", "--crash-dump", "a.exe"]).expect("it reads");
    assert!(p.settings.crash_dump);
    assert_eq!(HostSettings::parse(&p.settings.to_text()), p.settings);
    assert!(
        !plan(&["--test", "a.exe"])
            .expect("it reads")
            .settings
            .crash_dump
    );
    let e = plan(&["--crash-dump", "a.exe"]).unwrap_err();
    assert!(e.contains("--crash-dump is only for --test"), "{e}");
}

/// `--depth-probe`, a test's only, is handed to the host, which then draws its depth probe under
/// the client's interface.
#[test]
fn depth_probe_is_a_tests_and_reaches_the_host() {
    let p = plan(&["--test", "--depth-probe", "a.exe"]).expect("it reads");
    assert!(p.settings.depth_probe);
    assert_eq!(HostSettings::parse(&p.settings.to_text()), p.settings);
    assert!(
        !plan(&["--test", "a.exe"])
            .expect("it reads")
            .settings
            .depth_probe
    );
    let e = plan(&["--depth-probe", "a.exe"]).unwrap_err();
    assert!(e.contains("--depth-probe is only for --test"), "{e}");
}

/// `--log-messages`, a live run's, is handed to the host, which then logs the messages both ways;
/// without it, it logs none of them.
#[test]
fn log_messages_reaches_the_host_and_is_off_without_it() {
    let p = plan(&["--log-messages", "a.exe"]).expect("it reads");
    assert!(p.settings.log_messages);
    assert_eq!(HostSettings::parse(&p.settings.to_text()), p.settings);
    assert!(!plan(&["a.exe"]).expect("it reads").settings.log_messages);
}

/// The era's place package (`--nav-hints`) and the world's status (`--world-status`) are a
/// player's, not only a test's, and reach the host; so does the server the client's own `-h`
/// names (with `-p` where `-h` carries no port), which the travel keeps each world under.
#[test]
fn the_travels_place_package_world_status_and_server_reach_the_host() {
    let p = plan(&[
        "--nav-hints",
        "C:\\places\\eor-1",
        "--world-status",
        "http://127.0.0.1:9709/status",
        "a.exe",
        "-a",
        "x",
        "-h",
        "127.0.0.1:9000",
    ])
    .expect("it reads");
    assert_eq!(
        p.settings.nav_hints,
        Some(PathBuf::from("C:\\places\\eor-1"))
    );
    assert_eq!(
        p.settings.world_status.as_deref(),
        Some("http://127.0.0.1:9709/status")
    );
    assert_eq!(p.settings.server.as_deref(), Some("127.0.0.1:9000"));
    let back = HostSettings::parse(&p.settings.to_text());
    assert_eq!(back, p.settings);
    // `-h` and `-p` apart, as some servers' clients are started; and none named.
    let apart = plan(&["a.exe", "-h", "play.example", "-p", "9050"]).expect("it reads");
    assert_eq!(apart.settings.server.as_deref(), Some("play.example:9050"));
    let none = plan(&["a.exe", "-a", "x"]).expect("it reads");
    assert_eq!(none.settings.server, None);
    assert!(plan(&["--nav-hints"]).is_err());
}

/// The folder the player's clients on this machine find each other in (`--peers`) is a player's
/// setting, not only a test's, and reaches the host; without it the host uses its settings
/// folder's own.
#[test]
fn the_peers_folder_reaches_the_host() {
    let p = plan(&["--peers", "C:\\run\\peers", "a.exe"]).expect("it reads");
    assert_eq!(p.settings.peers, Some(PathBuf::from("C:\\run\\peers")));
    let back = HostSettings::parse(&p.settings.to_text());
    assert_eq!(back, p.settings);
    assert_eq!(plan(&["a.exe"]).expect("it reads").settings.peers, None);
    assert!(plan(&["--peers"]).is_err());
}

/// The settings folder named outright and the launcher's offered plugins are a player's settings,
/// not only a test's, and reach the host; the folder named wins over the variable and the user's
/// own.
#[test]
fn the_named_settings_folder_and_the_offered_plugins_reach_the_host() {
    use super::settings_folder;
    use std::ffi::OsStr;
    let p = plan(&[
        "--settings-folder",
        "C:\\Users\\p\\AppData\\Roaming\\Dereth\\client",
        "--offer-plugins",
        "C:\\launcher\\plugins\\radar",
        "--offer-plugins",
        "C:\\mine",
        "a.exe",
    ])
    .expect("it reads");
    assert_eq!(
        p.settings.settings_folder,
        Some(PathBuf::from(
            "C:\\Users\\p\\AppData\\Roaming\\Dereth\\client"
        ))
    );
    assert_eq!(
        p.settings.offered,
        [
            PathBuf::from("C:\\launcher\\plugins\\radar"),
            PathBuf::from("C:\\mine")
        ]
    );
    assert_eq!(HostSettings::parse(&p.settings.to_text()), p.settings);
    assert!(plan(&["--offer-plugins"]).is_err());
    let root = std::env::temp_dir().join("dereth-retail-settings-named");
    let named = root.join("client");
    let install = root.join("AC");
    assert_eq!(
        settings_folder(
            Some(named.as_os_str()),
            Some(OsStr::new("ignored")),
            &install
        ),
        Some(named)
    );
}
