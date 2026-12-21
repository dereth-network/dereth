//! Behaviour: none (a test path of the host's own: the loopback socket a test drives the client through)
//!
//! The test socket, driven over loopback while a fake client stands behind the hooks: `say` goes
//! through the client's typed-line path, `printed` answers the lines shown since the last ask,
//! and a wrong token is refused. The socket is polled from the frame, so each wait here is for a
//! frame that answers, never for time.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::Mutex;

use dereth_plugin_host_retail::hooks::{on_frame, Hooks};
use dereth_plugin_host_retail::table::Table;
use dereth_plugin_host_retail::test_socket::named;
use serde_json::{json, Value};

use crate::common::{in_world, Fake};

/// The most frames a request may wait for its answer: a guard against a hang only.
const MAX_FRAMES: usize = 10_000;

/// A folder of this test's own under the system's temporary folder.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dereth-retail-host-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

/// One request sent, frames run until its answer comes.
fn ask(
    stream: &mut BufReader<TcpStream>,
    request: &Value,
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    time: &mut f64,
) -> Value {
    send(stream, request);
    answer(stream, hooks, client, || {
        *time += 0.05;
        *time
    })
}

fn send(stream: &mut BufReader<TcpStream>, request: &Value) {
    let mut line = request.to_string();
    line.push('\n');
    stream
        .get_mut()
        .write_all(line.as_bytes())
        .expect("the request is sent");
}

fn answer(
    stream: &mut BufReader<TcpStream>,
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    mut frame_time: impl FnMut() -> f64,
) -> Value {
    stream
        .get_ref()
        .set_nonblocking(true)
        .expect("non-blocking");
    let mut answer = String::new();
    for _ in 0..MAX_FRAMES {
        on_frame(hooks, client, frame_time());
        match stream.read_line(&mut answer) {
            Ok(n) if n > 0 && answer.ends_with('\n') => {
                return serde_json::from_str(&answer).expect("the answer is JSON");
            }
            Ok(0) if answer.is_empty() => return Value::Null,
            _ => {}
        }
    }
    panic!("no answer after {MAX_FRAMES} frames");
}

#[test]
fn a_test_program_says_a_line_through_the_chat_bar_path_and_reads_what_was_shown() {
    let table = Table::built_in().expect("the table");
    let dir = scratch("say");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(in_world(&table));
    let mut time = 0.0;
    // The endpoint file names a loopback address and the token.
    let ep: Value =
        serde_json::from_slice(&std::fs::read(&endpoint).expect("the endpoint file")).unwrap();
    let address = ep["address"].as_str().expect("an address").to_owned();
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    let token = ep["token"].as_str().expect("a token").to_owned();
    assert_eq!(token.len(), 32);
    let mut stream = BufReader::new(TcpStream::connect(&address).expect("it listens"));

    let said = ask(
        &mut stream,
        &json!({ "token": token, "op": "say", "line": "/hello" }),
        &hooks,
        &mut client,
        &mut time,
    );
    assert_eq!(said, json!({ "ok": true }));
    // The line went through the typed-line path, where the plugin claimed it: the client never
    // saw it, and the answer is shown at the next frame.
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    let printed = ask(
        &mut stream,
        &json!({ "token": token, "op": "printed" }),
        &hooks,
        &mut client,
        &mut time,
    );
    let lines: Vec<&str> = printed["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(lines.contains(&"[Hello] hello from Dereth"), "{lines:?}");
    assert!(
        lines.contains(&"Hello from Dereth, inside the retail client."),
        "{lines:?}"
    );
    assert!(client.to_client.is_empty(), "{:?}", client.to_client);
    // A line no plugin claims goes on to the client, as Enter would send it.
    let said = ask(
        &mut stream,
        &json!({ "token": token, "op": "say", "line": "hello there" }),
        &hooks,
        &mut client,
        &mut time,
    );
    assert_eq!(said, json!({ "ok": true }));
    on_frame(&hooks, &mut client, time + 0.05);
    assert_eq!(client.to_client, ["hello there"]);
    // `printed` is what was shown since the last ask.
    let again = ask(
        &mut stream,
        &json!({ "token": token, "op": "printed" }),
        &hooks,
        &mut client,
        &mut time,
    );
    assert_eq!(again, json!({ "ok": true, "lines": [] }));

    // A wrong token is refused, and nothing is said.
    let mut other = BufReader::new(TcpStream::connect(&address).expect("it listens"));
    let refused = ask(
        &mut other,
        &json!({ "token": "0".repeat(32), "op": "say", "line": "/hello" }),
        &hooks,
        &mut client,
        &mut time,
    );
    assert_eq!(refused["ok"], json!(false));
    assert_eq!(refused["error"], json!("wrong token"));

    // The socket goes with the hooks, and its endpoint file with it.
    drop(hooks);
    assert!(!endpoint.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_test_the_host_offers_no_socket() {
    let table = Table::built_in().expect("the table");
    let hooks = crate::common::hooks(&table, None).expect("hooks");
    assert!(hooks.socket().is_none());
}

#[test]
fn a_character_is_named_as_listed_first_then_without_an_administrators_plus() {
    let list = |names: &[&str]| -> Vec<(u32, String)> {
        (1u32..)
            .zip(names)
            .map(|(id, n)| (id, (*n).to_owned()))
            .collect()
    };
    // As listed, letter case aside.
    assert_eq!(named(&list(&["Ann", "+Bob"]), "ann"), Some(1));
    assert_eq!(named(&list(&["Ann", "+Bob"]), "+bob"), Some(2));
    // Without the leading `+`, when nothing is listed by the name itself.
    assert_eq!(named(&list(&["Ann", "+Bob"]), "Bob"), Some(2));
    // The name as listed wins over another listed under a `+`.
    assert_eq!(named(&list(&["+Ann", "Ann"]), "Ann"), Some(2));
    // Nothing more lenient: no part of a name, no other mark, nothing for nothing.
    assert_eq!(named(&list(&["+Bob"]), "ob"), None);
    assert_eq!(named(&list(&["*Bob"]), "Bob"), None);
    assert_eq!(named(&list(&["+Bob"]), ""), None);
}

#[test]
fn a_test_program_reads_a_short_account_of_the_hosts_model() {
    use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
    use dereth_plugin_host_retail::hooks::{on_message, on_sent};
    let table = Table::built_in().expect("the table");
    let dir = scratch("model");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.dialogs = Some(2);
    client.fellowship_box = Some(true);
    let mut time = 0.0;
    // The first half of a recorded session, handed over as the client hands it over.
    let blobs = &Corpus::shared("melee-attack-run").blobs;
    let mut sent = 0;
    for b in blobs.iter().take(blobs.len() / 2) {
        #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
        let t = b.t_rel_micros as f64 / 1e6;
        match b.dir {
            Direction::ServerToClient => on_message(&hooks, &b.payload),
            Direction::ClientToServer => {
                on_sent(&hooks, &b.payload, t);
                sent += 1;
            }
        }
        time = t;
        on_frame(&hooks, &mut client, time);
    }
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream =
        BufReader::new(TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"));
    let a = ask(
        &mut stream,
        &json!({ "token": token, "op": "model" }),
        &hooks,
        &mut client,
        &mut time,
    );
    assert_eq!(a["ok"], json!(true), "{a}");
    let m = &a["model"];
    assert_eq!(m["phase"], json!("InWorld"), "{m}");
    assert_eq!(m["player"]["name"], json!("+Dorsvane"), "{m}");
    assert!(m["objects"].as_u64().unwrap_or(0) > 10, "{m}");
    assert!(m["cell"].as_u64().is_some(), "{m}");
    assert_eq!(m["sent"], json!(sent), "{m}");
    assert!(m["received"].as_u64().unwrap_or(0) > 0, "{m}");
    // The dialogs the client has on screen, as read from it.
    assert_eq!(m["dialogs"], json!(2), "{m}");
    assert_eq!(m["fellowship_box"], json!(true), "{m}");
    assert_eq!(m["portal_space"], json!(false), "{m}");
    client.dialogs = None;
    client.fellowship_box = None;
    let a = ask(
        &mut stream,
        &json!({ "token": token, "op": "model" }),
        &hooks,
        &mut client,
        &mut time,
    );
    assert_eq!(a["model"]["dialogs"], Value::Null, "{a}");
    assert_eq!(a["model"]["fellowship_box"], Value::Null, "{a}");
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test's client gets no key, button or mouse move, so the client's own log-off of an idle
/// character would take it out as it enters the world: there, once, the host sets its last input
/// to the game's clock, as a player's first touch would. The host's log says what that log-off
/// goes by (the clock at the last input, and now) as the character enters, at the first frame in
/// the world past its limit and at the first log-off the client sends, each once; and a log-off
/// the host asks for is said as the host's. A player's client is never touched and says none of it.
#[test]
fn a_tests_client_is_given_input_as_it_enters_and_its_log_says_what_the_idle_log_off_goes_by() {
    use dereth_client_sdk::net::client_session::testing::{Corpus, Direction};
    use dereth_plugin_host_retail::hooks::{on_message, on_sent, take_log};
    let table = Table::built_in().expect("the table");
    let dir = scratch("idle");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.last_input = Some(0.0);
    client.game_time = Some(5000.0);
    // The client's screen already the world's as the session enters it.
    client.screen = Some(in_world(&table));
    let mut time = 0.0;
    let mut log = Vec::new();
    for b in &Corpus::shared("melee-attack-run").blobs {
        #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
        let t = b.t_rel_micros as f64 / 1e6;
        match b.dir {
            Direction::ServerToClient => on_message(&hooks, &b.payload),
            Direction::ClientToServer => on_sent(&hooks, &b.payload, t),
        }
        time = t;
        on_frame(&hooks, &mut client, time);
        log.extend(take_log(&hooks));
        if log.iter().any(|l| l == "session: in_world") {
            break;
        }
    }
    let entered = log
        .iter()
        .position(|l| l == "session: in_world")
        .expect("the world entered");
    assert_eq!(
        log.get(entered + 1).map(String::as_str),
        Some("idle (in the world): the last key, button or mouse move at 0.000 s, the game's clock 5000.000 s, 5000.000 s since")
    );
    // A test's client gets no input: its last input is set to the clock as it enters, once.
    assert!(log.iter().any(|l| l
        == "idle: a test's client entered the world; its last key, button or mouse move set to the game's clock, 5000.000 s"));
    assert_eq!(client.touched, [5000.0]);
    assert_eq!(client.last_input, Some(5000.0));
    assert!(!log.iter().any(|l| l.starts_with("idle (past")), "{log:?}");
    for _ in 0..3 {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
    }
    assert_eq!(client.touched, [5000.0]);
    assert!(!take_log(&hooks).iter().any(|l| l.starts_with("idle")));
    // Past the client's own idle limit in the world, said once; then the client's own log-off,
    // twice, said once.
    client.last_input = Some(4000.0);
    client.game_time = Some(5100.0);
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    client.game_time = Some(6000.5);
    for _ in 0..2 {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
    }
    let log_off = [0x53, 0xF6, 0, 0, 1, 0, 0, 0x50];
    on_sent(&hooks, &log_off, time);
    on_sent(&hooks, &log_off, time + 0.1);
    let said: Vec<String> = take_log(&hooks)
        .into_iter()
        .filter(|l| l.starts_with("idle") || l.contains("asks the client to log"))
        .collect();
    assert_eq!(
        said,
        [
            "idle (past twenty minutes, in the world): the last key, button or mouse move at 4000.000 s, the game's clock 6000.500 s, 2000.500 s since",
            "idle (the client asked to log off): the last key, button or mouse move at 4000.000 s, the game's clock 6000.500 s, 2000.500 s since"
        ]
    );
    // A log-off the test asks for is the host's, and said so.
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream =
        BufReader::new(TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"));
    let a = ask(
        &mut stream,
        &json!({ "token": token, "op": "logout" }),
        &hooks,
        &mut client,
        &mut time,
    );
    assert_eq!(a["ok"], json!(true), "{a}");
    time += 0.05;
    on_frame(&hooks, &mut client, time);
    assert!(take_log(&hooks)
        .iter()
        .any(|l| l == "session: the host asks the client to log the character off"));
    assert_eq!(client.left, [false]);
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
    // Not a test's client: entering the world, nothing is set and none of it is said.
    let hooks = Mutex::new(Some(crate::common::hooks(&table, None).expect("hooks")));
    let mut client = Fake::new(&hooks);
    client.screen = Some(in_world(&table));
    client.last_input = Some(0.0);
    client.game_time = Some(5000.0);
    let mut log = Vec::new();
    let mut time = 0.0;
    for b in &Corpus::shared("melee-attack-run").blobs {
        #[allow(clippy::cast_precision_loss)] // microseconds in an hour's recording
        let t = b.t_rel_micros as f64 / 1e6;
        match b.dir {
            Direction::ServerToClient => on_message(&hooks, &b.payload),
            Direction::ClientToServer => on_sent(&hooks, &b.payload, t),
        }
        time = t;
        on_frame(&hooks, &mut client, time);
        log.extend(take_log(&hooks));
        if log.iter().any(|l| l == "session: in_world") {
            break;
        }
    }
    for _ in 0..3 {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
    }
    on_sent(&hooks, &log_off, time);
    log.extend(take_log(&hooks));
    assert!(log.iter().any(|l| l == "session: in_world"));
    assert!(!log.iter().any(|l| l.starts_with("idle")), "{log:?}");
    assert!(client.touched.is_empty());
}

#[test]
fn a_test_program_shows_and_hides_a_panel_through_the_clients_own_toggle() {
    let table = Table::built_in().expect("the table");
    let dir = scratch("panel");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(in_world(&table));
    let mut time = 0.0;
    on_frame(&hooks, &mut client, time);
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream =
        BufReader::new(TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"));
    let mut ask = |request: Value, client: &mut Fake<'_>| {
        ask(&mut stream, &request, &hooks, client, &mut time)
    };
    let a = ask(
        json!({ "token": token, "op": "panel", "panel": 7, "shown": true }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true }));
    let a = ask(
        json!({ "token": token, "op": "panel", "panel": 7, "shown": false }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true }));
    let a = ask(
        json!({ "token": token, "op": "panel", "panel": 7 }),
        &mut client,
    );
    assert_eq!(a["ok"], json!(false), "{a}");
    // Each takes effect at the frame after its answer.
    on_frame(&hooks, &mut client, 99.0);
    assert_eq!(client.panels, [(7, true), (7, false)]);
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_test_program_changes_the_display_through_the_clients_own_sizing() {
    let table = Table::built_in().expect("the table");
    let dir = scratch("display");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(in_world(&table));
    let mut time = 0.0;
    on_frame(&hooks, &mut client, time);
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream =
        BufReader::new(TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"));
    let mut ask = |request: Value, client: &mut Fake<'_>| {
        ask(&mut stream, &request, &hooks, client, &mut time)
    };
    let a = ask(
        json!({ "token": token, "op": "display", "width": 800, "height": 600 }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true }));
    on_frame(&hooks, &mut client, 50.0);
    let a = ask(json!({ "token": token, "op": "display" }), &mut client);
    assert_eq!(a, json!({ "ok": true }));
    on_frame(&hooks, &mut client, 60.0);
    for bad in [
        json!({ "token": token, "op": "display", "width": 800 }),
        json!({ "token": token, "op": "display", "width": 0, "height": 600 }),
    ] {
        let a = ask(bad, &mut client);
        assert_eq!(a["ok"], json!(false), "{a}");
    }
    on_frame(&hooks, &mut client, 99.0);
    assert_eq!(client.displays, [Some((800, 600)), None]);
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    for line in [
        "the display changed to 800x600, as the test asked",
        "the display changed to the player's own size, as the test asked",
    ] {
        assert!(log.iter().any(|l| l == line), "{line}: {log:?}");
    }
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test's crash dump is named by its time and the process, sorts by time, and only the newest
/// are kept; anything else in its folder is left.
/// Behaviour: plugins.retail.a-tests-crash-leaves-a-small-dump-and-a-line-saying-the-fault
#[test]
fn a_tests_crash_dumps_are_named_by_time_and_only_the_newest_kept() {
    use dereth_plugin_host_retail::crashdump::{file_name, to_remove, KEEP};
    assert_eq!(
        file_name((2026, 12, 7, 15, 30, 5), 1234),
        "acclient-20261207-153005-1234.dmp"
    );
    let mut names: Vec<String> = (0..8)
        .map(|k| file_name((2026, 12, 7, 15, 30, k), 1234))
        .collect();
    names.push("notes.txt".to_owned());
    names.push("acclient-old.dmp".to_owned());
    names.reverse();
    let gone = to_remove(&names);
    assert_eq!(gone.len(), 8 - KEEP);
    assert_eq!(
        gone,
        (0..3)
            .map(|k| file_name((2026, 12, 7, 15, 30, k), 1234))
            .collect::<Vec<_>>()
    );
    assert!(to_remove(&names[..KEEP]).is_empty());
}

/// A test's crash says the fault by name and where it was, as a module and an offset into it.
/// Behaviour: plugins.retail.a-tests-crash-leaves-a-small-dump-and-a-line-saying-the-fault
#[test]
fn a_tests_crash_says_the_fault_by_name_and_where_it_was() {
    use dereth_plugin_host_retail::crashdump::{describe, place};
    let host = Some((0x1000_0000, "dereth_plugin_host_retail.dll"));
    let cases: [(u32, &[usize], &str); 9] = [
        (0xC000_0005, &[0, 0], "access violation reading 0x00000000"),
        (
            0xC000_0005,
            &[1, 0x10],
            "access violation writing 0x00000010",
        ),
        (
            0xC000_0005,
            &[8, 0x20],
            "access violation running code at 0x00000020",
        ),
        (0xC000_00FD, &[], "stack overflow"),
        (0xC000_001D, &[], "illegal instruction"),
        (0xC000_0094, &[], "integer divide by zero"),
        (0xC000_0374, &[], "heap corruption"),
        (0x8000_0003, &[], "breakpoint"),
        (0xE06D_7363, &[], "exception 0xe06d7363"),
    ];
    for (code, info, what) in cases {
        assert_eq!(
            describe(code, info, 0x1000_1234, host),
            format!("crash: {what} at dereth_plugin_host_retail.dll+0x1234")
        );
    }
    assert_eq!(place(0x2000_0000, None), "0x20000000 (in no module)");
    assert_eq!(
        place(0x2010_0010, Some((0x2000_0000, "some.dll"))),
        "some.dll+0x100010"
    );
}

/// A test's crash dump holds as little as a look at the fault needs: the threads, their stacks and
/// the modules, never the process's own parameters (its command line and environment), its data
/// sections, the memory its stacks point to, its handles or the whole memory.
/// Behaviour: plugins.retail.a-tests-crash-leaves-a-small-dump-and-a-line-saying-the-fault
#[test]
fn a_tests_crash_dump_leaves_out_the_process_parameters_and_its_memory() {
    use dereth_plugin_host_retail::crashdump as d;
    for left_out in [
        d::WITH_PROCESS_THREAD_DATA,
        d::WITH_DATA_SEGS,
        d::WITH_FULL_MEMORY,
        d::WITH_HANDLE_DATA,
        d::WITH_INDIRECTLY_REFERENCED_MEMORY,
        d::WITH_PRIVATE_READ_WRITE_MEMORY,
        d::WITH_FULL_MEMORY_INFO,
    ] {
        assert_eq!(d::DUMP_FLAGS & left_out, 0, "{left_out:#x}");
    }
    assert_eq!(
        d::DUMP_FLAGS,
        d::NORMAL | d::WITH_UNLOADED_MODULES | d::WITH_THREAD_INFO
    );
}

/// The system's own dump writer writes a test's crash dump: a fault the host makes on a thread
/// of its own, handled, leaves a dump file in the folder given.
/// Behaviour: plugins.retail.a-tests-crash-leaves-a-small-dump-and-a-line-saying-the-fault
#[test]
#[cfg(all(windows, target_arch = "x86"))]
fn a_rehearsed_fault_leaves_a_dump_written_by_the_systems_own_writer() {
    let dir = scratch("crash-dump");
    let path = dereth_plugin_host_retail::crashdump::rehearse(&dir).expect("a dump");
    let bytes = std::fs::read(&path).expect("the dump reads");
    assert_eq!(&bytes[..4], b"MDMP", "{}", path.display());
    assert!(path.starts_with(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_test_program_crashes_the_client_at_the_next_frame() {
    let table = Table::built_in().expect("the table");
    let dir = scratch("crash");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(in_world(&table));
    let mut time = 0.0;
    on_frame(&hooks, &mut client, time);
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream =
        BufReader::new(TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"));
    let a = ask(
        &mut stream,
        &json!({ "token": token, "op": "crash" }),
        &hooks,
        &mut client,
        &mut time,
    );
    assert_eq!(a, json!({ "ok": true }));
    on_frame(&hooks, &mut client, 99.0);
    on_frame(&hooks, &mut client, 100.0);
    assert_eq!(client.crashes, 1, "once, at the next frame");
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test program's pointer, presses, keys and typed text are taken by the test socket for the
/// client's window's own input path (the plugins' windows first), each answered at once; a request
/// missing what it needs is refused, saying what.
/// Behaviour: none (a test path of the host's own: the loopback socket a test drives the client through)
#[test]
fn a_test_programs_pointer_presses_keys_and_text_are_taken_for_the_windows_input() {
    let table = Table::built_in().expect("the table");
    let dir = scratch("input");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(in_world(&table));
    let mut time = 0.0;
    on_frame(&hooks, &mut client, time);
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream =
        BufReader::new(TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"));
    let mut ask = |request: Value, client: &mut Fake<'_>| {
        ask(&mut stream, &request, &hooks, client, &mut time)
    };
    for good in [
        json!({ "token": token, "op": "pointer", "x": 150, "y": 150 }),
        json!({ "token": token, "op": "press", "x": 150, "y": 150 }),
        json!({ "token": token, "op": "press", "x": 150, "y": 150, "button": "right" }),
        json!({ "token": token, "op": "key", "key": "a" }),
        json!({ "token": token, "op": "key", "key": "escape" }),
        json!({ "token": token, "op": "type", "text": "Asheron" }),
    ] {
        assert_eq!(
            ask(good.clone(), &mut client),
            json!({ "ok": true }),
            "{good}"
        );
    }
    for bad in [
        json!({ "token": token, "op": "pointer", "x": 150 }),
        json!({ "token": token, "op": "press", "x": 150, "y": 150, "button": "fourth" }),
        json!({ "token": token, "op": "key", "key": "no such key" }),
        json!({ "token": token, "op": "type" }),
    ] {
        let a = ask(bad.clone(), &mut client);
        assert_eq!(a["ok"], json!(false), "{bad}: {a}");
        assert!(
            a["error"].as_str().is_some_and(|e| e.contains("needs")),
            "{a}"
        );
    }
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test program's look at the pack's grid (`pack`: each item and its slot), and its mouse
/// messages for the client's own game window (`post`): moves and the left button only, posted one
/// a frame from the next in order with the button's state, each told in the host's log with how
/// long the press held the button; a down is always let go, after a failure too; the window's
/// capture is looked at a few frames after, and told; and the client's own drag is told as it
/// begins and ends.
/// Behaviour: none (a test path of the host's own: the loopback socket a test drives the client through)
#[test]
fn a_test_programs_mouse_messages_are_posted_to_the_clients_own_window_and_let_go() {
    use dereth_plugin_host_retail::posted::Kind;
    let table = Table::built_in().expect("the table");
    let dir = scratch("post");
    let endpoint = dir.join("test-endpoint.json");
    let hooks = Mutex::new(Some(
        crate::common::hooks(&table, Some(&endpoint)).expect("hooks"),
    ));
    let mut client = Fake::new(&hooks);
    client.screen = Some(in_world(&table));
    let mut time = 0.0;
    on_frame(&hooks, &mut client, time);
    let ep: Value = serde_json::from_slice(&std::fs::read(&endpoint).unwrap()).unwrap();
    let token = ep["token"].as_str().unwrap().to_owned();
    let mut stream =
        BufReader::new(TcpStream::connect(ep["address"].as_str().unwrap()).expect("it listens"));
    let mut ask = |request: Value, client: &mut Fake<'_>| {
        ask(&mut stream, &request, &hooks, client, &mut time)
    };
    // The pack's grid, as the client shows it: none, then two items.
    assert_eq!(
        ask(json!({ "token": token, "op": "pack" }), &mut client)["pack"],
        Value::Null
    );
    client.pack = Some(vec![
        (0x5000_0A01, 600.0, 400.0, 32.0, 32.0),
        (0x5000_0A02, 632.0, 400.0, 32.0, 32.0),
    ]);
    on_frame(&hooks, &mut client, 1.0);
    assert_eq!(
        ask(json!({ "token": token, "op": "pack" }), &mut client)["pack"],
        json!([
            { "item": 0x5000_0A01_u32, "x": 600.0, "y": 400.0, "width": 32.0, "height": 32.0 },
            { "item": 0x5000_0A02_u32, "x": 632.0, "y": 400.0, "width": 32.0, "height": 32.0 }
        ])
    );
    for kind in ["key", "char", "right"] {
        let a = ask(
            json!({ "token": token, "op": "post", "events": [{ "kind": kind, "x": 1, "y": 1 }] }),
            &mut client,
        );
        assert_eq!(a["ok"], json!(false), "{kind}: {a}");
    }
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    // A drag whose up is left out, and whose second move the window refuses.
    client.refuse_post_at = Some(30.0);
    send(
        &mut stream,
        &json!({ "token": token, "op": "post", "events": [
            { "kind": "move", "x": 10, "y": 10 },
            { "kind": "down", "x": 10, "y": 10 },
            { "kind": "move", "x": 20, "y": 20 },
            { "kind": "move", "x": 30, "y": 30 }] }),
    );
    // The socket's reply can arrive several frames after the first message.
    // Observe that frame directly and read the reply after the drag.
    for _ in 0..MAX_FRAMES {
        time += 0.05;
        on_frame(&hooks, &mut client, time);
        if !client.posted.is_empty() {
            break;
        }
    }
    // One message a frame: the first at the frame that took the request, the next at the next.
    assert_eq!(client.posted.len(), 1, "one message a frame");
    on_frame(&hooks, &mut client, 100.0);
    assert_eq!(client.posted.len(), 2, "one message a frame");
    // The client starts its drag as the moves come, the item pressed selected: the host tells it.
    client.selection = 0x5000_0A11;
    client.drag = Some((true, 0x0BAD_F00D));
    for _ in 0..12 {
        on_frame(&hooks, &mut client, 100.0);
    }
    client.drag = Some((false, 0));
    on_frame(&hooks, &mut client, 100.0);
    let a = answer(&mut stream, &hooks, &mut client, || 100.0);
    assert_eq!(a, json!({ "ok": true }));
    let mut ask = |request: Value, client: &mut Fake<'_>| {
        // Waiting on the socket cannot age the simulated press.
        send(&mut stream, &request);
        answer(&mut stream, &hooks, client, || 100.0)
    };
    let sent: Vec<(Kind, f32, bool)> = client
        .posted
        .iter()
        .map(|(m, d)| (m.kind, m.x, *d))
        .collect();
    assert_eq!(
        sent,
        [
            (Kind::Move, 10.0, false),
            (Kind::Down, 10.0, true),
            (Kind::Move, 20.0, true),
            (Kind::Up, 20.0, false)
        ]
    );
    let log = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let posts: Vec<&String> = log.iter().filter(|l| l.starts_with("post: ")).collect();
    assert!(
        posts.iter().any(|l| l.as_str() == "post: down at 10,10"),
        "{posts:?}"
    );
    assert!(
        posts
            .iter()
            .any(|l| l.starts_with("post: up after the failure ")),
        "{posts:?}"
    );
    assert!(
        posts
            .iter()
            .any(|l| l.as_str()
                == "post: the game window's capture after the posted messages: let go"),
        "{posts:?}"
    );
    assert!(
        posts
            .iter()
            .any(|l| l.starts_with("post: the press held the button ") && l.ends_with(" ms")),
        "{posts:?}"
    );
    let drags: Vec<&String> = log.iter().filter(|l| l.starts_with("drag: ")).collect();
    assert_eq!(
        drags,
        [
            "drag: the client is dragging 0x50000a11 (its icon at 0xbadf00d); its inventory request can't be told",
            "drag: the client is not dragging"
        ]
    );
    // A press held open for the request that goes on with it: its moves and up come after the
    // held ones; and one that goes on with no press held is told and not posted.
    client.refuse_post_at = None;
    client.posted.clear();
    let _ = dereth_plugin_host_retail::hooks::take_log(&hooks);
    let a = ask(
        json!({ "token": token, "op": "post", "continue": true, "events": [
            { "kind": "up", "x": 5, "y": 5 }] }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true }));
    on_frame(&hooks, &mut client, 100.0);
    assert!(client.posted.is_empty());
    assert!(dereth_plugin_host_retail::hooks::take_log(&hooks)
        .iter()
        .any(|l| l.starts_with("post: a request going on with a held press found none held")));
    let a = ask(
        json!({ "token": token, "op": "post", "hold": true, "events": [
            { "kind": "move", "x": 40, "y": 40 },
            { "kind": "down", "x": 40, "y": 40 },
            { "kind": "move", "x": 46, "y": 46 }] }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true }));
    for _ in 0..3 {
        on_frame(&hooks, &mut client, 100.0);
    }
    let a = ask(
        json!({ "token": token, "op": "post", "continue": true, "events": [
            { "kind": "move", "x": 90, "y": 90 },
            { "kind": "up", "x": 90, "y": 90 }] }),
        &mut client,
    );
    assert_eq!(a, json!({ "ok": true }));
    for frame in 1..=4 {
        on_frame(&hooks, &mut client, 100.0 + 0.1 * f64::from(frame));
    }
    let sent: Vec<(Kind, f32, bool)> = client
        .posted
        .iter()
        .map(|(m, d)| (m.kind, m.x, *d))
        .collect();
    assert_eq!(
        sent,
        [
            (Kind::Move, 40.0, false),
            (Kind::Down, 40.0, true),
            (Kind::Move, 46.0, true),
            (Kind::Move, 90.0, true),
            (Kind::Up, 90.0, false)
        ]
    );
    drop(hooks);
    let _ = std::fs::remove_dir_all(&dir);
}
