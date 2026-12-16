//! Behaviour: none (the engine's start across frames, and the bookkeeping of what waits to be written to a mirror plugin; the host's tests and the test kit's
//! remote cases pin what the player and a plugin see).

use std::cell::Cell;
use std::rc::Rc;

use dereth_plugin_api::engine::{Limits, ScriptEngine, Start};
use dereth_plugin_api::Manifest;
use dereth_plugin_package::Package;

use crate::{Admits, HostFacts, Launcher, RemoteEngine, Started};

/// A program that never connects, and ends once `ended` is set.
#[derive(Debug)]
struct Silent(Rc<Cell<bool>>);

impl Started for Silent {
    fn ended(&mut self) -> Option<String> {
        self.0
            .get()
            .then(|| "its program ended (exit status: 1)".to_owned())
    }

    fn stop(&mut self) {}
}

#[derive(Debug)]
struct Never(Rc<Cell<bool>>);

impl Launcher for Never {
    fn start(
        &self,
        _manifest: &Manifest,
        _origin: &str,
        _endpoint: &str,
        _token: &str,
    ) -> Result<Box<dyn Started>, String> {
        Ok(Box::new(Silent(self.0.clone())))
    }
}

fn facts() -> HostFacts {
    HostFacts {
        game: "dereth".into(),
        host_name: "dereth-test".into(),
        host_version: "1".into(),
        capabilities: dereth_plugin_api::Value::map(),
        unavailable: Vec::new(),
        facts: Vec::new(),
    }
}

fn program() -> Package {
    Package {
        origin: "/plugins/run".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                b"id = \"test.run\"\nname = \"Run\"\nversion = \"1.0.0\"\napi = \"0.8\"\nentry = \"main.py\"\n[process]\ncommand = [\"run\"]\n".to_vec(),
            ),
            ("main.py".to_owned(), Vec::new()),
        ]
        .into(),
    }
}

#[test]
fn a_program_starting_across_frames_is_not_waited_for_and_one_that_ends_fails_with_why() {
    let ended = Rc::new(Cell::new(false));
    let engine = RemoteEngine::new(Rc::new(Never(ended.clone())), Admits::Host, facts())
        .starting_across_frames();
    let p = program();
    let m = p.manifest().expect("a manifest");
    assert!(engine.handles_package(&m));
    let mut vm = engine.instantiate(Limits::default()).expect("an instance");
    vm.package(&m, &p.origin, &p.files);
    assert_eq!(vm.start().expect("starting"), Start::Starting);
    assert_eq!(vm.start().expect("starting"), Start::Starting);
    ended.set(true);
    let e = vm.start().expect_err("it ended");
    assert_eq!(e.message, "its program ended (exit status: 1)");
    assert!(vm.start().is_err(), "it stays ended");
}

fn mirror(n: u64, messages: usize, facts: i64) -> dereth_plugin_remote::MirrorFrame {
    use dereth_plugin_remote::{Dir, Message, MirrorFrame};
    MirrorFrame {
        n,
        messages: (0..messages)
            .map(|j| Message {
                dir: Dir::Received,
                bytes: vec![u8::try_from(j % 256).unwrap_or(0); 100],
            })
            .collect(),
        events: vec![("chat.line".into(), dereth_plugin_api::Value::from(facts))],
        facts: dereth_plugin_api::Value::map().with("seq", facts),
        more: false,
        snapshot: false,
    }
}

/// Every frame in `bytes`, in order.
fn frames_in(bytes: &[u8]) -> Vec<dereth_plugin_remote::Frame> {
    let mut d = dereth_plugin_remote::Decoder::new();
    d.push(bytes);
    let mut out = Vec::new();
    while let Some(raw) = d.next_frame().expect("frames") {
        out.push(dereth_plugin_remote::Frame::from_raw(raw).expect("a frame"));
    }
    assert_eq!(d.pending(), 0, "no frame left half-written");
    out
}

#[test]
fn the_snapshot_waiting_never_merges_with_the_frames_after_it_and_keeps_its_mark_when_split() {
    use dereth_plugin_remote::Frame;
    let mut out = crate::outbox::Outbox::default();
    let mut snapshot = mirror(0, 3, 0);
    snapshot.snapshot = true;
    out.push_frame(snapshot);
    out.push_frame(mirror(1, 2, 1));
    out.push_frame(mirror(2, 1, 2));
    // A snapshot too large for one frame goes as several, each marked.
    let mut large = mirror(0, 0, 0);
    large.snapshot = true;
    large.messages = (0..3)
        .map(|_| dereth_plugin_remote::Message {
            dir: dereth_plugin_remote::Dir::Received,
            bytes: vec![7; dereth_plugin_remote::wire::MAX_ATTACHMENT - 64],
        })
        .collect();
    out.push_frame(large);
    let mut wire = Vec::new();
    out.flush(|b| {
        wire.extend_from_slice(b);
        Ok(b.len())
    })
    .expect("written");
    let shape: Vec<(u64, usize, bool, bool)> = frames_in(&wire)
        .iter()
        .filter_map(|f| match f {
            Frame::Frame(m) => Some((m.n, m.messages.len(), m.snapshot, m.more)),
            _ => None,
        })
        .collect();
    assert_eq!(shape[0], (0, 3, true, false), "the snapshot alone");
    assert_eq!(
        shape[1],
        (2, 3, false, false),
        "the live frames merged after it"
    );
    assert!(
        shape[2..].iter().all(|(_, _, snapshot, _)| *snapshot),
        "{shape:?}"
    );
    assert!(shape.len() > 3, "split: {shape:?}");
}

#[test]
fn frames_waiting_merge_an_answer_keeps_them_apart_and_a_started_frame_is_finished_first() {
    use dereth_plugin_remote::Frame;
    use std::io::ErrorKind;
    let mut out = crate::outbox::Outbox::default();
    let mut wire = Vec::new();
    // The connection takes 50 bytes, then nothing.
    out.push_frame(mirror(1, 2, 1));
    out.flush(|b| {
        if wire.len() >= 50 {
            return Err(ErrorKind::WouldBlock.into());
        }
        let n = b.len().min(50);
        wire.extend_from_slice(&b[..n]);
        Ok(n)
    })
    .expect("written");
    assert_eq!(wire.len(), 50);
    // The started frame 1 is never merged; 2 and 3 merge; the answer keeps 4 apart from them.
    out.push_frame(mirror(2, 1, 2));
    out.push_frame(mirror(3, 3, 3));
    out.push(&Frame::Result {
        id: 9,
        answer: Ok(dereth_plugin_api::Value::Nil),
    })
    .expect("queued");
    out.push_frame(mirror(4, 1, 4));
    let held = out.held();
    // Then it takes 7 bytes at a time: what it took is never handed to it again.
    out.flush(|b| {
        let n = b.len().min(7);
        wire.extend_from_slice(&b[..n]);
        Ok(n)
    })
    .expect("written");
    assert!(out.is_empty());
    assert!(
        held >= wire.len() - 50,
        "held {held}, written {}",
        wire.len() - 50
    );
    let frames = frames_in(&wire);
    let shape: Vec<String> = frames
        .iter()
        .map(|f| match f {
            Frame::Frame(m) => format!(
                "frame {} {} {:?} {}",
                m.n,
                m.messages.len(),
                m.events
                    .iter()
                    .map(|(_, v)| v.as_i64().unwrap_or(0))
                    .collect::<Vec<_>>(),
                m.facts.get("seq").as_i64().unwrap_or(0)
            ),
            Frame::Result { id, .. } => format!("result {id}"),
            other => other.kind().to_owned(),
        })
        .collect();
    assert_eq!(
        shape,
        [
            "frame 1 2 [1] 1",
            "frame 3 4 [2, 3] 3",
            "result 9",
            "frame 4 1 [4] 4"
        ]
    );
}

#[test]
fn a_merged_frame_keeps_within_the_wires_bounds_and_what_is_held_is_counted() {
    use dereth_plugin_remote::wire::MAX_ATTACHMENTS;
    let mut out = crate::outbox::Outbox::default();
    let per = MAX_ATTACHMENTS / 2 + 1;
    let mut made = 0;
    for n in 1..=3 {
        let f = mirror(n, per, 0);
        made += dereth_plugin_remote::encode(&dereth_plugin_remote::Frame::Frame(f.clone()))
            .expect("a frame")
            .len();
        out.push_frame(f);
        assert!(out.held() >= made, "held, before any is written");
    }
    let mut wire = Vec::new();
    out.flush(|b| {
        wire.extend_from_slice(b);
        Ok(b.len())
    })
    .expect("written");
    assert_eq!(out.held(), 0);
    assert_eq!(wire.len(), made, "each written once");
    let frames = frames_in(&wire);
    assert_eq!(frames.len(), 3, "no two of them fit in one frame");
}

#[test]
fn a_connection_that_takes_nothing_holds_every_byte_and_one_that_closed_fails() {
    let mut out = crate::outbox::Outbox::default();
    let f = mirror(1, 1, 1);
    let made = dereth_plugin_remote::encode(&dereth_plugin_remote::Frame::Frame(f.clone()))
        .expect("a frame")
        .len();
    out.push_frame(f);
    out.flush(|_| Err(std::io::ErrorKind::WouldBlock.into()))
        .expect("nothing taken is no failure");
    assert_eq!(out.held(), made);
    assert!(out.flush(|_| Ok(0)).is_err(), "a closed connection");
}

#[test]
fn a_host_frame_too_large_for_one_frame_goes_as_several_in_order_the_facts_on_the_last() {
    use dereth_plugin_remote::wire::MAX_ATTACHMENTS;
    use dereth_plugin_remote::Frame;
    let mut out = crate::outbox::Outbox::default();
    let many = 2 * MAX_ATTACHMENTS + 500;
    out.push_frame(mirror(7, many, 7));
    // A later frame joins the last piece, as any frame joins one not yet sent.
    out.push_frame(mirror(8, 1, 8));
    let mut wire = Vec::new();
    out.flush(|b| {
        wire.extend_from_slice(b);
        Ok(b.len())
    })
    .expect("written");
    let pieces: Vec<_> = frames_in(&wire)
        .into_iter()
        .map(|f| match f {
            Frame::Frame(m) => m,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        pieces.len(),
        3,
        "{many} messages in pieces of at most {MAX_ATTACHMENTS}"
    );
    assert!(pieces.iter().all(|p| p.messages.len() <= MAX_ATTACHMENTS));
    assert_eq!(
        pieces.iter().map(|p| (p.n, p.more)).collect::<Vec<_>>(),
        [(7, true), (7, true), (8, false)]
    );
    assert!(pieces[..2]
        .iter()
        .all(|p| p.events.is_empty() && p.facts.get("seq").is_nil()));
    let firsts: Vec<u8> = pieces
        .iter()
        .flat_map(|p| p.messages.iter().map(|m| m.bytes[0]))
        .collect();
    let want: Vec<u8> = (0..many)
        .map(|j| u8::try_from(j % 256).unwrap_or(0))
        .chain([0])
        .collect();
    assert_eq!(firsts, want, "every message once, in order");
    let last = &pieces[2];
    assert_eq!(
        last.events.len(),
        2,
        "both frames' events, on the last piece"
    );
    assert_eq!(last.facts.get("seq").as_i64(), Some(8));
}

/// A host that answers every call with nothing, keeping each.
#[derive(Default)]
struct Calls(Vec<(String, Vec<dereth_plugin_api::Value>)>);

impl dereth_plugin_api::engine::HostCalls for Calls {
    fn call(
        &mut self,
        op: &str,
        args: &[dereth_plugin_api::Value],
    ) -> Result<dereth_plugin_api::Value, dereth_plugin_api::engine::CallError> {
        self.0.push((op.to_owned(), args.to_vec()));
        Ok(dereth_plugin_api::Value::Nil)
    }

    fn console(&mut self, _: &str) {}

    fn module_source(&mut self, _: &str) -> Option<String> {
        None
    }
}

#[test]
fn an_operation_takes_its_named_arguments_in_the_schemas_order() {
    use dereth_plugin_api::Value;
    let mut host = Calls::default();
    let named = Value::map().with("key", "running").with("plugin", "test.a");
    let left = std::time::Duration::from_millis(5);
    crate::engine::answer(&mut host, "status.read", &named, left).expect("answered");
    // One the schema has not goes as it came, its arguments whole.
    crate::engine::answer(&mut host, "x-example.radar.ping", &named, left).expect("answered");
    assert_eq!(
        host.0,
        [
            (
                "status.read".to_owned(),
                vec![Value::from("test.a"), Value::from("running")]
            ),
            ("x-example.radar.ping".to_owned(), vec![named.clone()]),
        ]
    );
    let wrong = Value::map().with("range", 3);
    assert!(crate::engine::answer(&mut host, "status.read", &wrong, left).is_err());
}

/// A fresh folder of this test's own.
fn folder(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("dereth-process-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).expect("a folder");
    dir
}

/// Behaviour: plugins.remote.a-packages-program-is-found-in-its-folder-and-never-outside-it
#[test]
fn a_packages_program_named_relatively_is_found_in_its_folder_and_never_outside_it() {
    let dir = folder("program");
    let package = dir.join("package");
    std::fs::create_dir_all(package.join("bin")).expect("the package's folder");
    for f in ["sidecar", "bin/helper", "sidecar.exe"] {
        std::fs::write(package.join(f), b"").expect("a file");
    }
    std::fs::write(dir.join("outside"), b"").expect("a file outside");
    let inside = |p: &str| {
        crate::program_in(&package, p, false).map(|found| {
            std::path::Path::new(&found).starts_with(package.canonicalize().expect("it is"))
        })
    };
    // A bare name or a path in the folder: the file there.
    assert_eq!(inside("sidecar"), Ok(true));
    assert_eq!(inside("./sidecar"), Ok(true));
    assert_eq!(inside("bin/helper"), Ok(true));
    // On Windows a name with no extension finds its .exe.
    let exe = crate::program_in(&package, "bin/../sidecar", true).expect("found");
    assert!(exe.ends_with("sidecar"), "{exe}");
    assert!(crate::program_in(&dir.join("bin"), "../package/sidecar", true).is_err());
    let windows = std::fs::create_dir_all(package.join("win"))
        .and_then(|()| std::fs::write(package.join("win/tool.exe"), b""));
    windows.expect("a Windows program");
    assert!(crate::program_in(&package, "win/tool", true)
        .expect("found with .exe")
        .ends_with("tool.exe"));
    // A path that lands outside the folder is refused, there or not.
    let out = crate::program_in(&package, "../outside", false).expect_err("outside");
    assert!(out.contains("outside the package's folder"), "{out}");
    assert!(crate::program_in(&package, "../nowhere", false).is_err());
    // A path to no file in the folder is refused; a bare name with none is the system's.
    assert!(crate::program_in(&package, "bin/missing", false).is_err());
    assert_eq!(
        crate::program_in(&package, "python3", false).as_deref(),
        Ok("python3")
    );
    // An absolute path is itself.
    let absolute = dir.join("outside").to_string_lossy().into_owned();
    assert_eq!(
        crate::program_in(&package, &absolute, false).as_deref(),
        Ok(absolute.as_str())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Behaviour: plugins.remote.a-packages-program-is-found-in-its-folder-and-never-outside-it
#[test]
fn what_a_started_program_writes_is_read_line_by_line_for_the_plugins_console() {
    let argv: Vec<String> = if cfg!(windows) {
        ["cmd", "/C", "echo one&& echo two 1>&2"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect()
    } else {
        ["sh", "-c", "echo one; echo two 1>&2"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect()
    };
    let mut child = crate::spawn(&argv, None, "tcp:127.0.0.1:1", "token").expect("started");
    // Each line as it comes; the minute only guards against a hang.
    let guard = std::time::Duration::from_secs(60);
    let lines: Vec<String> = (0..2).filter_map(|_| child.next_line(guard)).collect();
    let mut got: Vec<String> = lines.iter().map(|l| l.trim().to_owned()).collect();
    got.sort();
    assert_eq!(got, ["one", "two"]);
    child.stop();
}

/// Behaviour: plugins.remote.a-programs-output-reaches-its-console-each-frame-and-what-waits-is-capped
#[test]
fn a_programs_output_keeps_its_newest_lines_as_they_come_and_says_how_many_went() {
    let out = crate::Output::default();
    for i in 0..crate::OUTPUT_KEPT + 5 {
        out.push(format!("line {i}"));
        assert!(
            out.lock().lines.len() <= crate::OUTPUT_KEPT,
            "held as written"
        );
    }
    let taken = out.take();
    assert_eq!(taken.len(), crate::OUTPUT_KEPT + 1);
    assert_eq!(taken[0], "(5 earlier lines of its output were let go)");
    assert_eq!(taken[1], "line 5");
    assert_eq!(taken.last().map(String::as_str), Some("line 1004"));
    // Taken, nothing waits and nothing more is said to have gone.
    assert!(out.take().is_empty());
    out.push("again".into());
    assert_eq!(out.take(), ["again"]);
}

/// Run `runner` on a thread of its own while the host polls `point` for whoever connects: what the
/// runner made of it, and what the host's polls answered, in order.
fn while_polled<T: Send + 'static>(
    point: &crate::AttachPoint,
    runner: impl FnOnce() -> T + Send + 'static,
) -> (T, Vec<Result<(), String>>) {
    let thread = std::thread::spawn(runner);
    let mut polled = Vec::new();
    while !thread.is_finished() {
        if let Some(r) = point.poll(std::time::Duration::from_millis(50)) {
            polled.push(r.map(drop));
        }
    }
    (thread.join().expect("the runner"), polled)
}

/// Behaviour: plugins.conformance.a-host-not-started-for-conformance-refuses-the-runner
#[test]
fn a_host_not_started_for_conformance_refuses_the_runners_hello() {
    use dereth_plugin_remote::fixture::NOT_OFFERED;
    let point = crate::AttachPoint::open(None).expect("an attach point");
    let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
    let (runner, polled) = while_polled(&point, move || {
        crate::fixture::Runner::connect(&endpoint, &token).map(drop)
    });
    let refused = runner.expect_err("a player's host welcomes no runner");
    assert!(refused.contains(NOT_OFFERED), "{refused}");
    assert_eq!(polled, vec![Err(NOT_OFFERED.to_owned())]);
    assert!(point.take_fixture().is_none());
}

/// Behaviour: plugins.conformance.a-host-started-for-conformance-serves-one-runner-until-it-says-goodbye
#[test]
fn a_host_started_for_conformance_serves_the_first_runner_alone_until_it_says_goodbye() {
    use dereth_plugin_api::Value;
    use dereth_plugin_remote::fixture::{Answer, Ask};
    let dir = folder("fixture");
    let file = dir.join("endpoint.json");
    let point = crate::AttachPoint::open_for_conformance("dereth-test", &file).expect("a point");
    let runner = {
        let file = file.clone();
        std::thread::spawn(move || {
            let mut r = crate::fixture::Runner::attach(&file).expect("welcomed");
            let described = r.ask(&Ask::new("describe", Value::map()));
            let load = Ask::new(
                "plugin.load",
                Value::map().with(
                    "files",
                    Value::map().with("main.lua", Value::Bytes(b"print(1)".to_vec())),
                ),
            );
            let loaded = r.ask(&load);
            let unknown = r.ask(&Ask::new("world.elsewhere", Value::map()));
            r.bye();
            (described, loaded, unknown)
        })
    };
    let mut link = point
        .accept_fixture(std::time::Duration::from_secs(120))
        .expect("the runner connected");
    let mut asked = Vec::new();
    crate::fixture::serve(&mut link, |ask| {
        asked.push(ask.op.clone());
        match ask.op.as_str() {
            "describe" => Answer::Ok(Value::map().with("host", "dereth-test")),
            "plugin.load" => {
                let main = ask.fields.get("files").get("main.lua").clone();
                assert_eq!(
                    main,
                    Value::Bytes(b"print(1)".to_vec()),
                    "bytes cross whole"
                );
                Answer::Ok(Value::map().with("id", "test.loaded"))
            }
            other => Answer::Unsupported(format!("the op {other}")),
        }
    })
    .expect("served until goodbye");
    let (described, loaded, unknown) = runner.join().expect("the runner");
    assert_eq!(
        described,
        Ok(Answer::Ok(Value::map().with("host", "dereth-test")))
    );
    assert_eq!(
        loaded,
        Ok(Answer::Ok(Value::map().with("id", "test.loaded")))
    );
    assert_eq!(
        unknown,
        Ok(Answer::Unsupported("the op world.elsewhere".to_owned()))
    );
    assert_eq!(asked, ["describe", "plugin.load", "world.elsewhere"]);
    // A second runner finds the host taken.
    let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
    let (second, _) = while_polled(&point, move || {
        crate::fixture::Runner::connect(&endpoint, &token).map(drop)
    });
    let refused = second.expect_err("one runner at a time");
    assert!(refused.contains("connected already"), "{refused}");
    drop(point);
    assert!(!file.exists(), "the endpoint file goes with the host");
    let _ = std::fs::remove_dir_all(dir);
}
