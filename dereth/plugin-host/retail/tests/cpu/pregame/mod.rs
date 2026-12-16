//! The session in the retail client: the host is up at the character screen, the account's
//! characters come from the server's list as the client receives it, and a character is entered
//! through the client's own Enter World and logged off through its own log-off, whether a plugin or
//! a test asks. A fake client stands behind the hook table's entries.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::Mutex;

use dereth_client_sdk::plugins::Package;
use dereth_client_sdk::runtime::frame_hook::SessionPhase;
use dereth_plugin_host_retail::hooks::{on_frame, on_line_typed, on_message, Hooks};
use dereth_plugin_host_retail::table::Table;
use serde_json::{json, Value};

use crate::common::{character_set, screen, Fake};

/// The account's characters: made-up ids.
const ALT: u32 = 0x5000_0001;
const KESTREL: u32 = 0x5000_0002;

/// A plugin active before the world that enters Kestrel when the character list is up.
fn auto_login() -> Package {
    let manifest = "id = \"test.autologin\"\nname = \"Auto-login\"\nversion = \"0.1.0\"\napi = \"0.3\"\n\
                    contexts = [\"pregame\", \"world\"]\n\n[permissions]\n\"session.control\" = \"Logs in.\"\n\n\
                    [capabilities]\nrequired = [\"session.pregame\"]\n";
    let main = "on(\"session.pregame\", function(e)\n\
                \tif #e.characters == 2 and e.characters[2].name == \"Kestrel\" then\n\
                \t\tsession.select_character(\"Kestrel\")\n\
                \tend\n\
                end)\n";
    Package {
        origin: "auto-login".to_owned(),
        files: [
            ("plugin.toml".to_owned(), manifest.as_bytes().to_vec()),
            ("main.lua".to_owned(), main.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    }
}

/// Behaviour: plugins.retail.at-the-character-screen-a-plugin-reads-the-list-and-enters-a-character
#[test]
fn at_the_character_screen_a_plugin_reads_the_list_and_enters_a_character() {
    let table = Table::built_in().expect("the table");
    let hooks = Mutex::new(Some(
        Hooks::with_packages(&table, None, vec![auto_login()]).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    let mut time = 0.0;
    // Before the list: the host runs, and nothing is entered.
    for _ in 0..3 {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
    }
    assert!(client.entered.is_empty());
    // The server's list arrives as the client queues it; the character screen comes up.
    on_message(
        &hooks,
        &character_set(&[(ALT, "Alt"), (KESTREL, "Kestrel")]),
    );
    client.screen = Some(screen(&table, "character_list"));
    for _ in 0..3 {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
    }
    {
        let held = hooks.lock().unwrap();
        let facts = held.as_ref().unwrap().game().facts().clone();
        let names: Vec<&str> = facts.characters.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(names, ["Alt", "Kestrel"]);
        assert_eq!(facts.phase, SessionPhase::Entering);
    }
    // The plugin heard the list and entered its character through the client's Enter World,
    // once.
    assert_eq!(client.entered, [KESTREL]);
}

/// One request sent, frames run until its answer comes (a guard against a hang only).
fn ask(
    stream: &mut BufReader<TcpStream>,
    request: &Value,
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    time: &mut f64,
) -> Value {
    let mut line = request.to_string();
    line.push('\n');
    stream.get_mut().write_all(line.as_bytes()).expect("sent");
    stream
        .get_ref()
        .set_nonblocking(true)
        .expect("non-blocking");
    let mut answer = String::new();
    for _ in 0..10_000 {
        *time += 0.05;
        on_frame(hooks, client, *time);
        if let Ok(n) = stream.read_line(&mut answer) {
            if n > 0 && answer.ends_with('\n') {
                return serde_json::from_str(&answer).expect("JSON");
            }
        }
    }
    panic!("no answer");
}

/// Behaviour: plugins.retail.a-test-enters-a-named-character-and-logs-it-off-with-no-input
#[test]
fn a_test_enters_a_named_character_and_logs_it_off_with_no_input() {
    let table = Table::built_in().expect("the table");
    let dir = std::env::temp_dir().join(format!("dereth-retail-host-enter-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    let mut time = 0.0;
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream =
        BufReader::new(TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"));
    let mut ask = |request: Value, client: &mut Fake<'_>| {
        ask(&mut stream, &request, &hooks, client, &mut time)
    };

    // An administrator's character is listed with a leading `+`.
    on_message(
        &hooks,
        &character_set(&[(ALT, "Alt"), (KESTREL, "+Kestrel")]),
    );
    // Not yet at the character screen: refused.
    let a = ask(
        json!({ "token": token, "op": "enter", "character": "Kestrel" }),
        &mut client,
    );
    assert_eq!(
        a,
        json!({ "ok": false, "error": "not at the character screen" })
    );
    client.screen = Some(screen(&table, "character_list"));
    // No such character: refused.
    let a = ask(
        json!({ "token": token, "op": "enter", "character": "Nobody" }),
        &mut client,
    );
    assert_eq!(
        a,
        json!({ "ok": false, "error": "no character named Nobody (the list has: Alt, +Kestrel)" })
    );
    // No character in the world to log off.
    let a = ask(json!({ "token": token, "op": "logout" }), &mut client);
    assert_eq!(
        a,
        json!({ "ok": false, "error": "no character is in the world" })
    );
    assert!(client.entered.is_empty() && client.left.is_empty());
    // The named character, letter case and an administrator's `+` aside, is entered through the
    // client's Enter World.
    let a = ask(
        json!({ "token": token, "op": "enter", "character": "kestrel" }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true, "id": KESTREL }));
    assert_eq!(client.entered, [KESTREL]);
    // In the world, a log-off goes through the client's own log-off, not quitting.
    client.screen = Some(screen(&table, "in_world"));
    let a = ask(json!({ "token": token, "op": "logout" }), &mut client);
    assert_eq!(a, json!({ "ok": true }));
    assert_eq!(client.left, [false]);
    assert!(!client.ended);
    // Asked to quit: the character logs off through the same log-off, and the client is ended,
    // through its own exit, only once it is off.
    let a = ask(
        json!({ "token": token, "op": "logout", "quit": true }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true }));
    assert_eq!(client.left, [false, false]);
    assert!(
        !client.ended,
        "not while the character is still in the world"
    );
    client.screen = Some(screen(&table, "character_list"));
    let _ = ask(json!({ "token": token, "op": "model" }), &mut client);
    assert!(client.ended);
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A host started for the conformance runner makes no plugins of its own, and before the runner's
/// first case it runs none at all; a test still enters the character through the client's Enter
/// World, the session's model with it, shows a panel through the client's own toggle, and logs the
/// character off through the client's own log-off, each as without the runner.
/// Behaviour: plugins.retail.a-test-enters-a-named-character-and-logs-it-off-with-no-input
#[test]
fn with_the_conformance_runner_served_and_no_case_a_test_still_enters_and_logs_off() {
    let table = Table::built_in().expect("the table");
    let dir = std::env::temp_dir().join(format!(
        "dereth-retail-host-enter-conformance-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let endpoint = dir.join("test-endpoint.json");
    // The runner's side, held but asking nothing: no case is begun.
    let (to_frame, from_runner) =
        std::sync::mpsc::channel::<dereth_plugin_host_retail::conformance::Request>();
    let hooks = Mutex::new(Some(
        Hooks::for_conformance(&table, Some(&endpoint), from_runner).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    let mut time = 0.0;
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream =
        BufReader::new(TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"));
    let mut ask = |request: Value, client: &mut Fake<'_>| {
        ask(&mut stream, &request, &hooks, client, &mut time)
    };
    on_message(&hooks, &character_set(&[(KESTREL, "+Kestrel")]));
    client.screen = Some(screen(&table, "character_list"));
    let a = ask(
        json!({ "token": token, "op": "enter", "character": "Kestrel" }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true, "id": KESTREL }));
    // Carried out at the next frame.
    let a = ask(json!({ "token": token, "op": "model" }), &mut client);
    assert_eq!(client.entered, [KESTREL], "{a}");
    let phase = hooks
        .lock()
        .unwrap()
        .as_ref()
        .map(|h| h.game().facts().phase);
    assert_eq!(phase, Some(SessionPhase::Entering));
    client.screen = Some(screen(&table, "in_world"));
    let a = ask(
        json!({ "token": token, "op": "panel", "panel": 7, "shown": true }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true }));
    let a = ask(json!({ "token": token, "op": "logout" }), &mut client);
    assert_eq!(a, json!({ "ok": true }));
    let _ = ask(json!({ "token": token, "op": "model" }), &mut client);
    assert_eq!(client.panels, [(7, true)]);
    assert_eq!(client.left, [false]);
    drop(to_frame);
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A plugin the player puts in the host's plugins folder is found and listed off, and does not
/// run, until the player enables it (the plugin panel's Enable, `/plugin enable`); then it runs,
/// and what it saves goes to its data folder in the host's settings folder. Through all of it the
/// host writes nothing inside the retail client's own folder: its stores (the record of what the
/// player enabled among them) and the plugin's data are in the settings folder alone.
/// Behaviour: plugins.load.a-found-plugin-is-listed-off-until-the-player-ticks-it
#[test]
fn a_plugin_in_the_hosts_folder_is_off_until_enabled_and_keeps_its_data_in_the_users_folder() {
    let root =
        std::env::temp_dir().join(format!("dereth-retail-host-found-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let install = root.join("Asheron's Call");
    std::fs::create_dir_all(&install).expect("the client's folder");
    std::fs::write(install.join("acclient.exe"), b"the client").expect("the client");
    let app_data = root.join("AppData").join("Roaming");
    let folder = dereth_plugin_host_retail::settings::settings_folder(
        None,
        Some(app_data.as_os_str()),
        &install,
    )
    .expect("the user's settings folder");
    let found = folder.join("plugins").join("found");
    std::fs::create_dir_all(&found).expect("the plugin's folder");
    std::fs::write(
        found.join("plugin.toml"),
        "id = \"test.found\"\nname = \"Found\"\nversion = \"0.1.0\"\napi = \"0.3\"\n\
         contexts = [\"pregame\", \"world\"]\n",
    )
    .expect("a manifest");
    std::fs::write(
        found.join("main.lua"),
        "chat.print(\"found running\")\nfiles.save_data(\"notes/first.txt\", \"hello\")\n",
    )
    .expect("a script");

    let table = Table::built_in().expect("the table");
    let mut hooks = Hooks::with_packages(&table, None, Vec::new()).expect("hooks");
    hooks.keep_in(folder.clone());
    let hooks = Mutex::new(Some(hooks));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    let mut t = 0.0;
    let mut frames = |client: &mut Fake<'_>, n: usize| {
        for _ in 0..n {
            t += 0.1;
            client.time = t;
            on_frame(&hooks, client, t);
        }
    };
    frames(&mut client, 5);
    let state = |hooks: &Mutex<Option<Hooks>>| {
        let mut h = hooks.lock().expect("the hooks");
        let (_, host, _) = h.as_mut().expect("hooks").windows();
        let plugins = host.expect("the host").plugins();
        let found = plugins
            .found()
            .into_iter()
            .find(|f| f.id == "test.found")
            .map(|f| f.on);
        let running = plugins
            .plugins()
            .into_iter()
            .any(|p| p.id == "test.found" && p.status == "running");
        (found, running)
    };
    // Found, listed off, not run.
    assert_eq!(state(&hooks), (Some(false), false));
    assert!(!client.chat.iter().any(|l| l.contains("found running")));
    // The plugin panel opens on `/plugin`, as a window the host draws over the client.
    assert!(on_line_typed(&hooks, "/plugin"), "the host claims /plugin");
    frames(&mut client, 2);
    {
        let mut h = hooks.lock().expect("the hooks");
        let (_, host, _) = h.as_mut().expect("hooks").windows();
        let open = host
            .expect("the host")
            .plugins()
            .windows()
            .into_iter()
            .any(|(p, w, win)| {
                p == dereth_client_sdk::plugins::HOST_ID
                    && w == dereth_client_sdk::plugins::PANEL
                    && win.open
            });
        assert!(open, "the plugin panel is open");
    }
    // Enabled, it runs, and saves to its data folder in the user's settings folder.
    assert!(on_line_typed(&hooks, "/plugin enable test.found"));
    frames(&mut client, 5);
    assert_eq!(state(&hooks), (Some(true), true));
    assert!(
        client.chat.iter().any(|l| l.contains("found running")),
        "{:?}",
        client.chat
    );
    assert_eq!(
        std::fs::read_to_string(
            folder
                .join("plugin-data")
                .join("test.found")
                .join("notes")
                .join("first.txt")
        )
        .ok()
        .as_deref(),
        Some("hello")
    );
    // The player's Enable is kept in the settings folder's stores.
    assert!(folder.join("plugin-store").is_dir());
    // Nothing was written inside the retail client's folder: it holds only the client.
    let mut inside = Vec::new();
    let mut stack = vec![install.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("the folder").flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else {
                inside.push(e.path());
            }
        }
    }
    assert_eq!(inside, [install.join("acclient.exe")]);
    drop(hooks);
    let _ = std::fs::remove_dir_all(&root);
}

/// The player's plugins run in the retail client as in the Dereth client, whose settings folder
/// the launcher hands the host: one the player enabled there runs, one they disabled stays off,
/// and one the launcher installed (its zip, offered) runs the first time the host sees it.
/// Behaviour: plugins.load.a-plugin-a-launcher-offers-starts-on-and-an-untick-is-kept
#[test]
fn the_players_plugins_enabled_in_the_dereth_client_and_the_launchers_installs_run_in_retail() {
    let root =
        std::env::temp_dir().join(format!("dereth-retail-host-shared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = root.join("Dereth").join("client");
    let plugin = |id: &str, says: &str| Package {
        origin: id.to_owned(),
        files: [
            (
                "plugin.toml".to_owned(),
                format!(
                    "id = \"{id}\"\nname = \"{id}\"\nversion = \"0.1.0\"\napi = \"0.3\"\n\
                     contexts = [\"pregame\", \"world\"]\n"
                )
                .into_bytes(),
            ),
            (
                "main.lua".to_owned(),
                format!("chat.print(\"{says}\")\n").into_bytes(),
            ),
        ]
        .into_iter()
        .collect(),
    };
    // Two the player put in the plugins folder, one enabled in the Dereth client and one disabled.
    for (id, says) in [("test.on", "on running"), ("test.off", "off running")] {
        let dir = folder.join("plugins").join(id);
        std::fs::create_dir_all(&dir).expect("the plugin's folder");
        for (name, bytes) in plugin(id, says).files {
            std::fs::write(dir.join(name), bytes).expect("a file");
        }
    }
    let ticks = folder
        .join("plugin-store")
        .join(dereth_client_sdk::plugins::HOST_ID);
    std::fs::create_dir_all(&ticks).expect("the store");
    std::fs::write(
        ticks.join("ticked.json"),
        r#"{"test.on": true, "test.off": false}"#,
    )
    .expect("the Dereth client's ticks");
    // One the launcher installed, as its zip.
    let installed = root.join("launcher").join("plugins").join("test.installed");
    std::fs::create_dir_all(&installed).expect("the install's folder");
    let zip = installed.join("current.zip");
    std::fs::write(&zip, plugin("test.installed", "installed running").to_zip()).expect("the zip");

    let table = Table::built_in().expect("the table");
    let mut hooks = Hooks::with_packages(&table, None, Vec::new()).expect("hooks");
    hooks.keep_in(folder.clone());
    hooks.offer_from(vec![zip.clone()]);
    let hooks = Mutex::new(Some(hooks));
    let mut client = Fake::new(&hooks);
    client.screen = Some(screen(&table, "in_world"));
    let mut t = 0.0;
    for _ in 0..5 {
        t += 0.1;
        client.time = t;
        on_frame(&hooks, &mut client, t);
    }
    let said = |what: &str| client.chat.iter().any(|l| l.contains(what));
    assert!(said("on running"), "{:?}", client.chat);
    assert!(said("installed running"), "{:?}", client.chat);
    assert!(!said("off running"), "{:?}", client.chat);
    // Nothing but the player's own: no plugin comes with the host.
    assert_eq!(
        client
            .chat
            .iter()
            .filter(|l| l.ends_with(" loaded."))
            .count(),
        2,
        "{:?}",
        client.chat
    );
    // The host's log says where it looked and what it found, on or off.
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    for line in [
        format!("plugins: the player's plugins are in {}", folder.display()),
        format!("plugins: the launcher offers {}", zip.display()),
        "plugins: found test.installed 0.1.0 (test.installed), on".to_owned(),
        "plugins: found test.on 0.1.0 (test.on), on".to_owned(),
        "plugins: found test.off 0.1.0 (test.off), off".to_owned(),
    ] {
        assert!(log.contains(&line), "{line} in {log:?}");
    }
    drop(hooks);
    let _ = std::fs::remove_dir_all(&root);
}

/// A frame at each step's time on the screen it names, the switch on or off: the client's ends
/// asked so far at each, and the host's log.
fn on_the_disconnected_screen(
    switch: bool,
    steps: &[(f64, &str)],
) -> (Vec<(f64, u32)>, Vec<String>) {
    let table = Table::built_in().expect("the table");
    let mut hooks = Hooks::with_packages(&table, None, Vec::new()).expect("hooks");
    hooks.close_on_disconnect(switch);
    let hooks = Mutex::new(Some(hooks));
    let mut client = Fake::new(&hooks);
    let mut ends = Vec::new();
    let mut log = Vec::new();
    for &(t, on) in steps {
        client.screen = Some(screen(&table, on));
        client.time = t;
        on_frame(&hooks, &mut client, t);
        log.extend(dereth_plugin_host_retail::hooks::take_log(&hooks));
        ends.push((t, client.ends));
    }
    (ends, log)
}

/// The frames of a disconnect from `from` to `to` seconds, a tenth of a second apart.
fn disconnected_frames(from: f64, to: f64) -> Vec<(f64, &'static str)> {
    let mut out = Vec::new();
    let mut tenth = 0_u32;
    loop {
        let t = from + f64::from(tenth) / 10.0;
        if t > to + 1e-9 {
            return out;
        }
        out.push((t, "disconnected"));
        tenth += 1;
    }
}

/// With the client fix `close-on-disconnect` on, the client is ended, as its own close does, five
/// seconds into the screen it shows when its server is gone, once more at twenty-five, and at
/// sixty the host says it gave up, once.
/// Behaviour: plugins.retail.close-on-disconnect-ends-the-client-on-the-disconnected-screen-only-when-switched-on
#[test]
fn switched_on_the_client_is_ended_five_seconds_into_the_disconnected_screen_then_once_more() {
    let (ends, log) = on_the_disconnected_screen(true, &disconnected_frames(100.0, 200.0));
    let at = |t: f64| {
        ends.iter()
            .find(|(when, _)| (when - t).abs() < 1e-6)
            .map(|&(_, n)| n)
            .expect("a frame then")
    };
    assert_eq!((at(104.9), at(105.0)), (0, 1));
    assert_eq!((at(124.9), at(125.0)), (1, 2));
    assert_eq!(at(200.0), 2);
    let closing = |l: &&String| l.starts_with("close-on-disconnect:");
    assert_eq!(
        log.iter().filter(closing).collect::<Vec<_>>(),
        [
            "close-on-disconnect: closing the client, disconnected 5 s",
            "close-on-disconnect: closing the client again, disconnected 25 s",
            "close-on-disconnect: the client did not close; giving up",
        ]
    );
}

/// Leaving the disconnected screen before five seconds ends nothing, and a second visit counts
/// from its own start.
/// Behaviour: plugins.retail.close-on-disconnect-ends-the-client-on-the-disconnected-screen-only-when-switched-on
#[test]
fn leaving_the_disconnected_screen_starts_its_count_again() {
    let mut steps = disconnected_frames(0.0, 4.0);
    steps.push((4.5, "character_list"));
    steps.extend(disconnected_frames(6.0, 11.0));
    let (ends, _) = on_the_disconnected_screen(true, &steps);
    let at = |t: f64| {
        ends.iter()
            .find(|(when, _)| (when - t).abs() < 1e-6)
            .map(|&(_, n)| n)
            .expect("a frame then")
    };
    assert_eq!((at(10.9), at(11.0)), (0, 1));
}

/// With the switch off, as it is unless the player turns it on, the disconnected screen stays as
/// the client leaves it: nothing is ended and nothing logged.
/// Behaviour: plugins.retail.close-on-disconnect-ends-the-client-on-the-disconnected-screen-only-when-switched-on
#[test]
fn switched_off_the_disconnected_screen_is_left_as_it_is() {
    use dereth_plugin_host_retail::fixes::{parse_switch, Switches};
    assert!(!Switches::default().is_on("close-on-disconnect"));
    let (on, _) = Switches::read("close-on-disconnect = true");
    assert!(on.is_on("close-on-disconnect"));
    assert_eq!(
        parse_switch("close-on-disconnect=on"),
        Ok(("close-on-disconnect".to_owned(), true))
    );
    let (ends, log) = on_the_disconnected_screen(false, &disconnected_frames(0.0, 120.0));
    assert_eq!(ends.last().map(|&(_, n)| n), Some(0));
    assert!(
        !log.iter().any(|l| l.starts_with("close-on-disconnect:")),
        "{log:?}"
    );
    // The screen itself is told once, as it comes, whether or not the fix is on.
    assert_eq!(
        log.iter()
            .filter(|l| *l == "the client shows the screen it shows when its server is gone")
            .count(),
        1
    );
}
