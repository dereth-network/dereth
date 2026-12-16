//! Plugins in processes of their own, over the local socket: the core cases played by a Python
//! program and by a Rust one, a package that starts a program, in the test kit's driver and in the
//! desktop's, a plugin in mirror mode that keeps its own copy of the game, joins late, falls behind
//! or stops reading, an entry past its budget, and a program the player starts or that ends.

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use dereth_plugin_api::{Manifest, Value};
use dereth_plugin_host::Package;
use dereth_plugin_process::{Connection, Launcher, Started};
use dereth_plugin_remote::{Frame, Hello, Mode, Pace, PROTOCOL};
use dereth_testkit::behaviours::note_asserted;
use dereth_testkit::conformance::{assert_case_on, workspace_root};
use dereth_testkit::plugins::{read_package, PluginRun};
use dereth_testkit::remote::{engine, python_reference, RustStandIn, ThreadPlugin};

dereth_testkit::scenarios! {
    scenario_a_python_plugin_in_its_own_process_passes_the_core_cases_over_the_socket => a_python_plugin_in_its_own_process_passes_the_core_cases_over_the_socket ["plugins.remote.a-python-plugin-in-its-own-process-passes-the-core-cases-over-the-socket"],
    scenario_a_rust_plugin_in_its_own_process_passes_the_core_cases_over_the_socket => a_rust_plugin_in_its_own_process_passes_the_core_cases_over_the_socket ["plugins.remote.a-rust-plugin-in-its-own-process-passes-the-core-cases-over-the-socket"],
    scenario_a_package_that_runs_as_a_program_starts_it_as_it_loads => a_package_that_runs_as_a_program_starts_it_as_it_loads ["plugins.remote.a-package-that-runs-as-a-program-starts-it-as-it-loads"],
    scenario_the_desktop_starts_a_packages_program_as_it_is_enabled_and_it_answers => the_desktop_starts_a_packages_program_as_it_is_enabled_and_it_answers ["plugins.remote.the-desktop-starts-a-packages-program-as-it-is-enabled-and-it-answers"],
    scenario_a_mirror_plugin_keeps_its_own_copy_and_its_action_is_carried_out_and_answered => a_mirror_plugin_keeps_its_own_copy_and_its_action_is_carried_out_and_answered ["plugins.remote.a-mirror-plugin-keeps-its-own-copy-and-its-action-is-carried-out-and-answered"],
    scenario_an_entry_past_its_budget_fails_and_its_late_calls_are_answered_late => an_entry_past_its_budget_fails_and_its_late_calls_are_answered_late ["plugins.remote.an-entry-past-its-budget-fails-and-its-late-calls-are-answered-late"],
    scenario_a_mirror_plugin_is_read_every_frame_whether_or_not_the_host_enters_it => a_mirror_plugin_is_read_every_frame_whether_or_not_the_host_enters_it ["plugins.remote.a-mirror-plugin-is-read-every-frame-whether-or-not-the-host-enters-it"],
    scenario_a_host_frame_too_large_for_one_frame_reaches_a_mirror_plugin_whole => a_host_frame_too_large_for_one_frame_reaches_a_mirror_plugin_whole ["plugins.remote.a-host-frame-too-large-for-one-frame-reaches-a-mirror-plugin-whole"],
    scenario_a_suspended_plugin_in_its_own_process_is_let_go => a_suspended_plugin_in_its_own_process_is_let_go ["plugins.remote.a-suspended-plugin-in-its-own-process-is-let-go"],
    scenario_a_mirror_plugin_that_sends_faster_than_the_host_answers_is_slowed_not_stopped => a_mirror_plugin_that_sends_faster_than_the_host_answers_is_slowed_not_stopped ["plugins.remote.a-mirror-plugin-that-sends-faster-than-the-host-answers-is-slowed-not-stopped"],
    scenario_a_mirror_plugin_that_stalls_is_kept_and_catches_up_on_merged_frames => a_mirror_plugin_that_stalls_is_kept_and_catches_up_on_merged_frames ["plugins.remote.a-mirror-plugin-that-stalls-is-kept-and-catches-up-on-merged-frames"],
    scenario_a_mirror_plugin_joining_late_reads_the_snapshot_before_the_stream => a_mirror_plugin_joining_late_reads_the_snapshot_before_the_stream ["plugins.remote.a-mirror-plugin-joining-late-reads-the-snapshot-before-the-stream"],
    scenario_a_mirror_plugin_that_stops_reading_is_dropped_once_its_backlog_passes_the_bound => a_mirror_plugin_that_stops_reading_is_dropped_once_its_backlog_passes_the_bound ["plugins.remote.a-mirror-plugin-that-stops-reading-is-dropped-once-its-backlog-passes-the-bound"],
    scenario_a_mirror_plugin_sending_large_calls_while_behind_is_read_and_answered_in_order => a_mirror_plugin_sending_large_calls_while_behind_is_read_and_answered_in_order ["plugins.remote.a-mirror-plugin-sending-large-calls-while-behind-is-read-and-answered-in-order"],
    scenario_a_plugin_in_lockstep_may_take_longer_than_an_entrys_budget => a_plugin_in_lockstep_may_take_longer_than_an_entrys_budget ["plugins.remote.a-plugin-in-lockstep-may-take-longer-than-an-entrys-budget"],
    scenario_an_in_frame_programs_output_reaches_its_console_on_the_next_frame_without_an_event => an_in_frame_programs_output_reaches_its_console_on_the_next_frame_without_an_event ["plugins.remote.a-programs-output-reaches-its-console-each-frame-and-what-waits-is-capped"],
    scenario_only_a_connection_that_proves_the_token_is_let_in => only_a_connection_that_proves_the_token_is_let_in ["plugins.remote.only-a-connection-that-proves-the-token-is-let-in"],
    scenario_a_program_that_ended_connects_again_in_its_place_and_one_refused_is_told_why => a_program_that_ended_connects_again_in_its_place_and_one_refused_is_told_why ["plugins.remote.a-program-that-ended-connects-again-in-its-place-and-one-refused-is-told-why"],
    scenario_a_program_the_player_starts_connects_to_the_desktop_through_its_endpoint_file_with_its_token => a_program_the_player_starts_connects_to_the_desktop_through_its_endpoint_file_with_its_token ["plugins.remote.a-program-the-player-starts-connects-to-the-desktop-through-its-endpoint-file-with-its-token"],
    scenario_programs_that_connect_together_each_arrive_and_are_welcomed_with_what_the_desktop_offers => programs_that_connect_together_each_arrive_and_are_welcomed_with_what_the_desktop_offers ["plugins.remote.a-program-the-player-starts-connects-to-the-desktop-through-its-endpoint-file-with-its-token"],
}

fn package(id: &str, extra: &str) -> Package {
    Package {
        origin: "test".into(),
        files: [
            (
                "plugin.toml".to_owned(),
                format!(
                    "id = \"{id}\"\nname = \"Slow\"\nversion = \"1.0.0\"\napi = \"0.8\"\n{extra}"
                )
                .into_bytes(),
            ),
            ("main.lua".to_owned(), Vec::new()),
        ]
        .into(),
    }
}

/// A plugin that claims `/slow` and `/fast`. `/slow` never finishes in time: it waits for the
/// host to give up on it, then calls the host from the entry given up on, and finishes it. Its
/// answer reaches it once the host is in its next entry, `/fast`, which prints what it was.
#[derive(Debug, Default)]
struct Slow;

fn slow_plugin(endpoint: &str, token: &str) -> Result<(), String> {
    let mut link = Connection::connect(endpoint).map_err(|e| e.to_string())?;
    let send = |link: &mut Connection, f: Frame| link.send(&f).map_err(|e| e.to_string());
    let recv = |link: &mut Connection| link.recv(None).map_err(|e| e.to_string());
    send(
        &mut link,
        Frame::Hello(Hello {
            protocol: vec![PROTOCOL],
            token: Some(token.to_owned()),
            mode: Mode::InFrame,
            pace: Pace::Free,
            ..Hello::default()
        }),
    )?;
    let mut id = 0;
    let mut call = |link: &mut Connection, entry: u64, op: &str, args: Value| {
        id += 1;
        send(
            link,
            Frame::Call {
                id,
                entry: Some(entry),
                op: op.into(),
                args,
            },
        )
    };
    let mut late = String::new();
    let mut waiting = None;
    loop {
        let frame = match waiting.take() {
            Some(f) => f,
            None => recv(&mut link)?,
        };
        match frame {
            Frame::Init { entry } => {
                for verb in ["slow", "fast"] {
                    call(
                        &mut link,
                        entry,
                        "commands.add",
                        Value::map().with("verb", verb).with("help", ""),
                    )?;
                    recv(&mut link)?;
                }
                send(
                    &mut link,
                    Frame::Done {
                        entry,
                        answer: Ok(Value::Nil),
                    },
                )?;
            }
            Frame::Deliver { entry, data, .. } if data.get("name").as_str() == Some("slow") => {
                // Wait for the host to give up, then call from the entry it gave up on.
                while !matches!(recv(&mut link)?, Frame::Over { entry: e } if e == entry) {}
                call(
                    &mut link,
                    entry,
                    "console.print",
                    Value::map().with("text", "never"),
                )?;
                loop {
                    match recv(&mut link)? {
                        Frame::Result { answer: Err(f), .. } => {
                            late = format!("{} {}", f.kind.name(), f.text);
                            break;
                        }
                        Frame::Result { .. } => return Err("a late call was answered".into()),
                        other => waiting = Some(other),
                    }
                }
                send(
                    &mut link,
                    Frame::Done {
                        entry,
                        answer: Ok(Value::Nil),
                    },
                )?;
            }
            Frame::Deliver { entry, .. } => {
                call(
                    &mut link,
                    entry,
                    "console.print",
                    Value::map().with("text", format!("fast; the late call: {late}")),
                )?;
                recv(&mut link)?;
                send(
                    &mut link,
                    Frame::Done {
                        entry,
                        answer: Ok(Value::Nil),
                    },
                )?;
            }
            Frame::Bye { .. } => return Ok(()),
            _ => {}
        }
    }
}

impl Launcher for Slow {
    fn start(
        &self,
        _manifest: &Manifest,
        _origin: &str,
        endpoint: &str,
        token: &str,
    ) -> Result<Box<dyn Started>, String> {
        let (endpoint, token) = (endpoint.to_owned(), token.to_owned());
        Ok(Box::new(ThreadPlugin::spawn(move || {
            slow_plugin(&endpoint, &token)
        })))
    }
}

fn an_entry_past_its_budget_fails_and_its_late_calls_are_answered_late() {
    // The plugin never finishes `/slow` until the host has given up on it, however fast the
    // machine: the budget decides, not the machine's speed.
    let mut run = PluginRun::with_engine(engine(Rc::new(Slow)), |c| {
        c.limits.call_budget_ms = 50.0;
    });
    run.load(package(
        "test.slow",
        "contexts = [\"pregame\", \"world\"]\n",
    ));
    run.frame();
    run.type_line("/slow");
    run.type_line("/fast");
    run.frame();
    let console = run.console("test.slow");
    assert!(
        console.iter().any(|l| l.contains("over its time budget")),
        "{console:?}"
    );
    assert_eq!(
        console.last().map(String::as_str),
        Some("fast; the late call: late the entry this call belongs to is over"),
        "{console:?}"
    );
    assert_eq!(run.status("test.slow"), "running");
    note_asserted(
        "plugins.remote.an-entry-past-its-budget-fails-and-its-late-calls-are-answered-late",
    );
}

/// A hello with `token` (none when `None`) on a fresh connection to `endpoint`, for `id`.
fn knock(endpoint: &str, token: Option<&str>, id: &str) -> Connection {
    let mut link = Connection::connect(endpoint).expect("a connection");
    link.send(&Frame::Hello(Hello {
        protocol: vec![PROTOCOL],
        token: token.map(str::to_owned),
        mode: Mode::InFrame,
        plugin: Some(
            Value::map()
                .with("id", id)
                .with("name", "Knock")
                .with("version", "1.0.0")
                .with("api", "0.8"),
        ),
        pace: Pace::Free,
        ..Hello::default()
    }))
    .expect("the hello");
    link
}

/// Whether the host closed `link` with nothing said: the first thing read is its end.
fn closed_unanswered(mut link: Connection) -> bool {
    matches!(
        link.recv(None),
        Err(dereth_plugin_process::RecvError::Closed)
    )
}

/// A plugin that first knocks with a wrong token and with none, telling whether each was closed
/// unanswered, and then connects with the right one and prints what it found.
#[derive(Debug)]
struct Knocker;

impl Launcher for Knocker {
    fn start(
        &self,
        _manifest: &Manifest,
        _origin: &str,
        endpoint: &str,
        token: &str,
    ) -> Result<Box<dyn Started>, String> {
        let (endpoint, token) = (endpoint.to_owned(), token.to_owned());
        Ok(Box::new(ThreadPlugin::spawn(move || {
            let wrong = closed_unanswered(knock(&endpoint, Some(&"0".repeat(64)), "test.knock"));
            let none = closed_unanswered(knock(&endpoint, None, "test.knock"));
            let said = format!("wrong token closed {wrong}, no token closed {none}");
            dereth_plugin_process::client::serve(&endpoint, &token, move |_| {
                Box::new(Says(said.clone()))
            })
            .map(|_| ())
        })))
    }
}

/// A plugin whose load prints one line.
#[derive(Debug)]
struct Says(String);

impl dereth_plugin_process::client::Handler for Says {
    fn entry(
        &mut self,
        host: &mut dereth_plugin_process::client::Host<'_>,
        event: Option<(&str, &Value)>,
    ) -> Result<Value, String> {
        if event.is_none() {
            host.print(&self.0);
        }
        Ok(Value::Nil)
    }
}

/// A started program whose output is what the test writes into `writes`.
#[derive(Debug)]
struct Writing {
    plugin: ThreadPlugin,
    writes: Arc<Mutex<Vec<String>>>,
}

impl Started for Writing {
    fn ended(&mut self) -> Option<String> {
        self.plugin.ended()
    }

    fn stop(&mut self) {
        self.plugin.stop();
    }

    fn output(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.writes.lock().expect("the lines"))
    }
}

/// Starts an in-frame plugin that hears no events, whose program writes what the test gives it.
#[derive(Debug)]
struct Writer(Arc<Mutex<Vec<String>>>);

impl Launcher for Writer {
    fn start(
        &self,
        _manifest: &Manifest,
        _origin: &str,
        endpoint: &str,
        token: &str,
    ) -> Result<Box<dyn Started>, String> {
        let (endpoint, token) = (endpoint.to_owned(), token.to_owned());
        Ok(Box::new(Writing {
            plugin: ThreadPlugin::spawn(move || {
                dereth_plugin_process::client::serve(&endpoint, &token, |_| {
                    Box::new(Says("ready".into()))
                })
                .map(|_| ())
            }),
            writes: Arc::clone(&self.0),
        }))
    }
}

fn an_in_frame_programs_output_reaches_its_console_on_the_next_frame_without_an_event() {
    let writes = Arc::new(Mutex::new(Vec::new()));
    let mut run = PluginRun::with_engine(engine(Rc::new(Writer(Arc::clone(&writes)))), |_| {});
    run.load(package(
        "test.writes",
        "contexts = [\"pregame\", \"world\"]\n",
    ));
    run.frame();
    assert_eq!(run.status("test.writes"), "running");
    assert_eq!(run.console("test.writes"), ["ready"]);
    // The program writes while the plugin hears nothing: the next frame tells it all the same.
    writes
        .lock()
        .expect("the lines")
        .extend(["one".to_owned(), "two".to_owned()]);
    run.frame();
    assert_eq!(run.console("test.writes"), ["ready", "one", "two"]);
    note_asserted(
        "plugins.remote.a-programs-output-reaches-its-console-each-frame-and-what-waits-is-capped",
    );
}

fn only_a_connection_that_proves_the_token_is_let_in() {
    use dereth_plugin_process::{AttachPoint, RemoteEngine, StandInLauncher};
    // A plugin the host starts: its knocks without the token are closed unanswered, and it is let
    // in on the connection that proves it.
    let mut run = PluginRun::with_engine(engine(Rc::new(Knocker)), |_| {});
    run.load(package("test.knock", ""));
    run.frame();
    assert_eq!(run.status("test.knock"), "running");
    assert_eq!(
        run.console("test.knock"),
        ["wrong token closed true, no token closed true"]
    );

    // Plugins that connect of their own accord: both of the ones without the token are closed
    // unanswered and have no package made; the one with the
    // token is the only one, and runs.
    let dir = std::env::temp_dir().join(format!("dereth-remote-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let file = dir.join("endpoint.json");
    let point = AttachPoint::open(Some(&file)).expect("listening");
    let wrong = knock(point.endpoint(), Some(&"0".repeat(64)), "test.wrong");
    let none = knock(point.endpoint(), None, "test.none");
    let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
    let manifest = Value::map()
        .with("id", "test.side")
        .with("name", "Side")
        .with("version", "1.0.0")
        .with("api", "0.8");
    let side = ThreadPlugin::spawn(move || {
        dereth_plugin_process::client::serve_as(&endpoint, &token, Some(manifest), |_| {
            Box::new(Says("let in".into()))
        })
        .map(|_| ())
    });
    let package = point
        .accept(std::time::Duration::from_secs(10))
        .expect("the one with the token connects");
    assert_eq!(package.origin, "attached:test.side");
    assert!(closed_unanswered(wrong));
    assert!(closed_unanswered(none));
    assert_eq!(
        point.attached().borrow().keys().collect::<Vec<_>>(),
        ["test.side"]
    );
    let engine = RemoteEngine::new(
        Rc::new(StandInLauncher { argv: Vec::new() }),
        dereth_plugin_process::Admits::Host,
        dereth_headless::plugins::host_facts(&dereth_testkit::plugins::conformance_config()),
    )
    .with_attached(point.attached());
    let mut run = PluginRun::with_engine(Box::new(engine), |_| {});
    run.load(package);
    run.frame();
    assert_eq!(run.console("test.side"), ["let in"]);

    // The endpoint file names where and how to connect, is the player's alone, and goes when the
    // host stops listening.
    let written =
        Value::from_json(&std::fs::read_to_string(&file).expect("the file")).expect("JSON");
    assert_eq!(written.get("endpoint").as_str(), Some(point.endpoint()));
    assert_eq!(written.get("token").as_str(), Some(point.token()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&file)
            .expect("the file")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    drop(run);
    drop(point);
    assert!(!file.exists());
    let _ = std::fs::remove_dir(&dir);
    let mut side = side;
    Started::stop(&mut side);
    note_asserted("plugins.remote.only-a-connection-that-proves-the-token-is-let-in");
}

/// The host's side of a measured plugin's calls: each answered at once.
#[derive(Debug, Default)]
struct Answering;

impl dereth_plugin_api::HostCalls for Answering {
    fn call(&mut self, _op: &str, _args: &[Value]) -> Result<Value, dereth_plugin_api::CallError> {
        Ok(Value::Num(1.0))
    }
    fn console(&mut self, _line: &str) {}
    fn module_source(&mut self, _name: &str) -> Option<String> {
        None
    }
}

/// A plugin in Rust that answers `measure` ({ calls }) by calling the host that many times.
#[derive(Debug)]
struct Measured;

impl dereth_plugin_process::client::Handler for Measured {
    fn entry(
        &mut self,
        host: &mut dereth_plugin_process::client::Host<'_>,
        event: Option<(&str, &Value)>,
    ) -> Result<Value, String> {
        if let Some(("measure", e)) = event {
            for _ in 0..e.get("calls").as_i64().unwrap_or(0) {
                host.call("time.clock", Value::map()).map_err(|f| f.text)?;
            }
        }
        Ok(Value::Nil)
    }
}

#[derive(Debug)]
struct MeasuredRust;

impl Launcher for MeasuredRust {
    fn start(
        &self,
        _manifest: &Manifest,
        _origin: &str,
        endpoint: &str,
        token: &str,
    ) -> Result<Box<dyn Started>, String> {
        let (endpoint, token) = (endpoint.to_owned(), token.to_owned());
        Ok(Box::new(ThreadPlugin::spawn(move || {
            dereth_plugin_process::client::serve(&endpoint, &token, |_| Box::new(Measured))
                .map(|_| ())
        })))
    }
}

/// Microseconds of `samples`, at the median, the 99th percentile and the most.
fn spread(mut samples: Vec<f64>) -> String {
    samples.sort_by(f64::total_cmp);
    let at = |permille: usize| samples[(samples.len() - 1) * permille / 1000];
    format!(
        "median {:7.1}  p99 {:7.1}  max {:7.1}",
        at(500),
        at(990),
        at(1000)
    )
}

#[test]
#[ignore = "a measure of in-frame round trips against the machine's clock; prints it"]
fn in_frame_round_trips_measured_against_the_entry_budget() {
    let python = {
        let mut argv = dereth_testkit::remote::python();
        argv.push("-I".into());
        argv.push("-B".into());
        argv.push(
            workspace_root()
                .join("dereth/testkit/tests/fixtures/remote-plugin/measure.py")
                .display()
                .to_string(),
        );
        Rc::new(dereth_plugin_process::StandInLauncher { argv }) as Rc<dyn Launcher>
    };
    for (who, launcher) in [
        ("rust", Rc::new(MeasuredRust) as Rc<dyn Launcher>),
        ("python", python),
    ] {
        let engine = engine(launcher);
        let mut vm = engine
            .instantiate(dereth_plugin_api::Limits {
                call_budget_ms: 10_000.0,
                ..dereth_plugin_api::Limits::default()
            })
            .expect("an instance");
        let p = package("test.measure", "");
        let m = p.manifest().expect("a manifest");
        vm.package(&m, &p.origin, &p.files);
        let mut host = Answering;
        vm.load_bytes(&mut host, "main.lua", b"").expect("loaded");
        for calls in [0, 1, 10, 100] {
            let mut took = Vec::new();
            for i in 0..2_000 {
                let e = dereth_plugin_api::Event::new("measure", Value::map().with("calls", calls));
                let start = std::time::Instant::now();
                vm.deliver(&mut host, &e).expect("delivered");
                if i >= 100 {
                    took.push(start.elapsed().as_secs_f64() * 1e6);
                }
            }
            println!(
                "{who:6} an entry with {calls:3} calls, in us: {}",
                spread(took)
            );
        }
    }
}

/// A fresh folder for a desktop client's settings.
fn settings_folder(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("dereth-desktop-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    dir
}

/// Frames of `run` until `done` holds, the frames going on meanwhile; a guard against a hang
/// only.
fn frames_until(run: &mut PluginRun, mut done: impl FnMut(&mut PluginRun) -> bool) {
    let guard = std::time::Instant::now();
    while !done(run) {
        assert!(
            guard.elapsed() < std::time::Duration::from_secs(60),
            "it never happened: {:?} {:?}",
            run.printed(),
            run.host()
                .plugins()
                .into_iter()
                .map(|p| format!("{}: {}", p.id, p.status))
                .collect::<Vec<_>>()
        );
        run.frame();
        std::thread::yield_now();
    }
}

/// A plugin that claims `/hello` and answers it in the chat, as the .NET example does.
#[derive(Debug)]
struct SaysHello;

impl dereth_plugin_process::client::Handler for SaysHello {
    fn entry(
        &mut self,
        host: &mut dereth_plugin_process::client::Host<'_>,
        event: Option<(&str, &Value)>,
    ) -> Result<Value, String> {
        match event {
            None => {
                host.call(
                    "commands.add",
                    Value::map()
                        .with("verb", "hello")
                        .with("help", "/hello says hello"),
                )
                .map_err(|f| f.text)?;
            }
            Some(("command", e)) if e.get("name").as_str() == Some("hello") => {
                host.call(
                    "chat.print",
                    Value::map().with("text", "Hello from a program of the player's."),
                )
                .map_err(|f| f.text)?;
            }
            _ => {}
        }
        Ok(Value::Nil)
    }
}

fn a_program_the_player_starts_connects_to_the_desktop_through_its_endpoint_file_with_its_token() {
    let settings = settings_folder("sidecar");
    // The file of a client no longer running: nothing listens where it says.
    let folder = settings.join(dereth_plugin_process::ENDPOINTS_DIR_NAME);
    std::fs::create_dir_all(&folder).expect("the folder");
    let stale = folder.join("1.json");
    std::fs::write(
        &stale,
        Value::map()
            .with("endpoint", "tcp:127.0.0.1:1")
            .with("token", "0")
            .to_json(),
    )
    .expect("written");
    // A budget no busy machine runs past, as above.
    let desktop = dereth_client::plugins::DesktopPlugins {
        settings_dir: Some(settings.clone()),
        call_budget_ms: Some(60_000.0),
        ..Default::default()
    };
    let mut run = PluginRun::on_host(desktop.host());
    assert!(!stale.exists(), "a client no longer running leaves no file");
    let file = folder.join(format!("{}.json", std::process::id()));
    let written =
        Value::from_json(&std::fs::read_to_string(&file).expect("the file")).expect("JSON");
    assert_eq!(written.get("host").as_str(), Some("dereth-desktop"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode =
            |p: &std::path::Path| std::fs::metadata(p).expect("there").permissions().mode() & 0o777;
        assert_eq!((mode(&folder), mode(&file)), (0o700, 0o600));
    }
    let endpoint = written
        .get("endpoint")
        .as_str()
        .expect("an endpoint")
        .to_owned();
    let token = written.get("token").as_str().expect("a token").to_owned();
    run.login("long-solo-play", Some("+Aldric"));
    // A knock without the token, read across frames, is closed unanswered and loads nothing.
    let mut wrong = knock(&endpoint, Some(&"0".repeat(64)), "test.side");
    frames_until(&mut run, |_| {
        matches!(
            wrong.try_recv(),
            Err(dereth_plugin_process::RecvError::Closed)
        )
    });
    assert_eq!(run.status("test.side"), "absent");
    let manifest = Value::map()
        .with("id", "test.side")
        .with("name", "Side")
        .with("version", "1.0.0")
        .with("api", "0.8");
    let mut side = ThreadPlugin::spawn(move || {
        dereth_plugin_process::client::serve_as(&endpoint, &token, Some(manifest), |_| {
            Box::new(SaysHello)
        })
        .map(|_| ())
    });
    // With the token it is let in, nothing asked of the player.
    frames_until(&mut run, |r| r.status("test.side") == "running");
    assert!(run.host().question().is_none());
    run.type_line("/hello");
    assert!(
        run.printed()
            .iter()
            .any(|l| l == "Hello from a program of the player's."),
        "{:?}",
        run.printed()
    );
    drop(run);
    Started::stop(&mut side);
    assert!(!file.exists(), "the endpoint file goes with the client");
    let _ = std::fs::remove_dir_all(&settings);
    note_asserted(
        "plugins.remote.a-program-the-player-starts-connects-to-the-desktop-through-its-endpoint-file-with-its-token",
    );
}

/// A program that ended, still listed, connects again with its id and takes its place unasked;
/// one refused (another of its id runs) is told why and let go, never left waiting.
fn a_program_that_ended_connects_again_in_its_place_and_one_refused_is_told_why() {
    let settings = settings_folder("rejoin");
    let desktop = dereth_client::plugins::DesktopPlugins {
        settings_dir: Some(settings.clone()),
        call_budget_ms: Some(60_000.0),
        ..Default::default()
    };
    let mut run = PluginRun::on_host(desktop.host());
    let file = settings
        .join(dereth_plugin_process::ENDPOINTS_DIR_NAME)
        .join(format!("{}.json", std::process::id()));
    let written =
        Value::from_json(&std::fs::read_to_string(&file).expect("the file")).expect("JSON");
    let endpoint = written
        .get("endpoint")
        .as_str()
        .expect("an endpoint")
        .to_owned();
    let token = written.get("token").as_str().expect("a token").to_owned();
    run.login("long-solo-play", Some("+Aldric"));
    // Each connection's hello on a thread of its own, its welcome or refusal kept; the host's
    // frames go on meanwhile.
    let connect = || {
        let (endpoint, token) = (endpoint.clone(), token.clone());
        std::thread::spawn(move || {
            let mut link = Connection::connect(&endpoint).expect("a connection");
            let said = mirror_hello(&mut link, &token, "test.rejoin");
            (link, said)
        })
    };
    // The first, let in with the token.
    let first = connect();
    frames_until(&mut run, |r| r.status("test.rejoin") == "running");
    let (first_link, said) = first.join().expect("its thread");
    said.expect("welcomed");
    // A second of its id while it runs: refused, told why, its connection closed.
    let second = connect();
    let (mut second_link, said) = {
        let mut out = None;
        let mut second = Some(second);
        frames_until(&mut run, |_| {
            if second
                .as_ref()
                .is_some_and(std::thread::JoinHandle::is_finished)
            {
                out = second.take().map(|t| t.join().expect("its thread"));
            }
            out.is_some()
        });
        out.expect("it ended")
    };
    let why = said.expect_err("refused");
    assert!(why.contains("already loaded"), "{why}");
    assert!(closed_unanswered_after_refusal(&mut second_link));
    // The first ends: listed still, no longer running.
    drop(first_link);
    frames_until(&mut run, |r| r.status("test.rejoin") != "running");
    // It connects again with its id: let in at once, in its place.
    let again = connect();
    frames_until(&mut run, |r| r.status("test.rejoin") == "running");
    let (_link, said) = again.join().expect("its thread");
    said.expect("welcomed again");
    assert_eq!(
        run.host()
            .plugins()
            .iter()
            .filter(|p| p.id == "test.rejoin")
            .count(),
        1
    );
    drop(run);
    let _ = std::fs::remove_dir_all(&settings);
    note_asserted(
        "plugins.remote.a-program-that-ended-connects-again-in-its-place-and-one-refused-is-told-why",
    );
}

/// Whether the host closed `link` after the refusal it was told: nothing more comes but its end.
fn closed_unanswered_after_refusal(link: &mut Connection) -> bool {
    matches!(
        link.recv(None),
        Err(dereth_plugin_process::RecvError::Closed)
    )
}

/// Two programs the player starts that connect before the desktop's next frame both arrive and are
/// let in, nothing asked of the player; each is welcomed as the desktop's: its game, its name and
/// version, how far it backs each capability, the operations it lacks, and the frame facts it
/// fills.
fn programs_that_connect_together_each_arrive_and_are_welcomed_with_what_the_desktop_offers() {
    let settings = settings_folder("sidecars");
    let desktop = dereth_client::plugins::DesktopPlugins {
        settings_dir: Some(settings.clone()),
        call_budget_ms: Some(60_000.0),
        ..Default::default()
    };
    let mut run = PluginRun::on_host(desktop.host());
    let file = settings
        .join(dereth_plugin_process::ENDPOINTS_DIR_NAME)
        .join(format!("{}.json", std::process::id()));
    let written =
        Value::from_json(&std::fs::read_to_string(&file).expect("the file")).expect("JSON");
    let endpoint = written.get("endpoint").as_str().expect("an endpoint");
    let token = written.get("token").as_str().expect("a token");
    run.login("long-solo-play", Some("+Aldric"));
    // Each program keeps its connection until the test has read what it was welcomed with.
    let done = std::sync::Arc::new(std::sync::Barrier::new(3));
    let connect = |id: &'static str| {
        let (endpoint, token) = (endpoint.to_owned(), token.to_owned());
        let done = done.clone();
        std::thread::spawn(move || {
            let mut link = Connection::connect(&endpoint).map_err(|e| e.to_string())?;
            link.send(&Frame::Hello(Hello {
                protocol: vec![PROTOCOL],
                token: Some(token),
                mode: Mode::Mirror,
                plugin: Some(
                    Value::map()
                        .with("id", id)
                        .with("name", id)
                        .with("version", "1.0.0")
                        .with("api", "0.8"),
                ),
                feeds: vec!["frame.facts".into()],
                pace: Pace::Free,
                sdk: None,
            }))
            .map_err(|e| e.to_string())?;
            let welcome = match link.recv(None) {
                Ok(Frame::Welcome(w)) => Ok(*w),
                other => Err(format!("no welcome: {other:?}")),
            };
            done.wait();
            welcome
        })
    };
    let (one, two) = (connect("test.one"), connect("test.two"));
    frames_until(&mut run, |r| {
        assert!(r.host().question().is_none(), "nothing is asked");
        ["test.one", "test.two"]
            .iter()
            .all(|id| r.status(id) == "running")
    });
    let config = run.host().config().clone();
    done.wait();
    for (id, plugin) in [("test.one", one), ("test.two", two)] {
        let w = plugin.join().expect("its thread").expect("a welcome");
        assert_eq!(w.plugin, id);
        assert_eq!(
            (
                w.game.as_str(),
                w.host_name.as_str(),
                w.host_version.as_str()
            ),
            ("dereth", "dereth-desktop", config.version.as_str())
        );
        assert_eq!(w.capabilities, config.backings());
        assert_eq!(
            w.unavailable,
            config
                .unavailable
                .iter()
                .map(|s| (*s).to_owned())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            w.facts,
            [
                "time",
                "selection",
                "player_place",
                "player_input",
                "pick",
                "window",
                "input",
                "camera",
                "radar",
                "drag"
            ]
        );
    }
    drop(run);
    let _ = std::fs::remove_dir_all(&settings);
    note_asserted(
        "plugins.remote.a-program-the-player-starts-connects-to-the-desktop-through-its-endpoint-file-with-its-token",
    );
}

/// The host's clock for a lockstep plugin's frames, which the plugin moves on: each frame it
/// takes a fifth of a second of it, four times its entry budget.
#[derive(Debug, Clone, Default)]
struct PluginTime(std::sync::Arc<std::sync::atomic::AtomicU64>);

impl dereth_plugin_api::VmClock for PluginTime {
    fn now(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.0.load(std::sync::atomic::Ordering::SeqCst))
    }
}

/// A mirror plugin in lockstep that, each frame, asks two things, taking 200 ms of the host's
/// clock between them, then says the frame is done; it goes after `frames` frames.
fn slow_lockstep(
    endpoint: &str,
    token: &str,
    time: &PluginTime,
    frames: u64,
) -> Result<(), String> {
    let mut link = Connection::connect(endpoint).map_err(|e| e.to_string())?;
    let send = |link: &mut Connection, f: Frame| link.send(&f).map_err(|e| e.to_string());
    send(
        &mut link,
        Frame::Hello(Hello {
            protocol: vec![PROTOCOL],
            token: Some(token.to_owned()),
            mode: Mode::Mirror,
            plugin: Some(
                Value::map()
                    .with("id", "test.lockstep")
                    .with("name", "Lockstep")
                    .with("version", "1.0.0")
                    .with("api", "0.8")
                    .with(
                        "contexts",
                        Value::List(vec![Value::from("pregame"), Value::from("world")]),
                    ),
            ),
            feeds: vec!["frame.facts".into()],
            pace: Pace::Lockstep,
            sdk: None,
        }),
    )?;
    let mut done = 0;
    loop {
        match link.recv(None).map_err(|e| e.to_string())? {
            Frame::Frame(f) => {
                // The host is waiting on the plugin once its first call is answered; the time
                // the plugin takes then is seen when its second call comes.
                for (i, text) in [(1, "frame"), (2, "done")] {
                    send(
                        &mut link,
                        Frame::Call {
                            id: f.n * 2 + i,
                            entry: None,
                            op: "console.print".into(),
                            args: Value::map().with("text", format!("{text} {}", f.n)),
                        },
                    )?;
                    loop {
                        if let Frame::Result { .. } = link.recv(None).map_err(|e| e.to_string())? {
                            break;
                        }
                    }
                    if i == 1 {
                        time.0.fetch_add(200, std::sync::atomic::Ordering::SeqCst);
                    }
                }
                send(&mut link, Frame::FrameDone { n: f.n })?;
                done += 1;
                if done == frames {
                    return Ok(());
                }
            }
            Frame::Bye { .. } => return Ok(()),
            _ => {}
        }
    }
}

/// A mirror plugin's side: say a hello as `id` asking for the raw messages and the snapshot, then
/// read everything until the host lets go. Answers the feeds the welcome granted and the frames.
fn snapshot_reader(endpoint: &str, token: &str, id: &str) -> Result<(Vec<String>, Caught), String> {
    let mut link = Connection::connect(endpoint).map_err(|e| e.to_string())?;
    link.send(&Frame::Hello(Hello {
        protocol: vec![PROTOCOL],
        token: Some(token.to_owned()),
        mode: Mode::Mirror,
        plugin: Some(
            Value::map()
                .with("id", id)
                .with("name", "Snapshot")
                .with("version", "1.0.0")
                .with("api", "0.8")
                .with(
                    "contexts",
                    Value::List(vec!["pregame".into(), "world".into()]),
                ),
        ),
        feeds: vec!["messages.raw".into(), "snapshot".into()],
        pace: Pace::Free,
        sdk: None,
    }))
    .map_err(|e| e.to_string())?;
    let feeds = match link.recv(None) {
        Ok(Frame::Welcome(w)) => w.feeds.clone(),
        other => return Err(format!("no welcome: {other:?}")),
    };
    let mut caught = Caught::default();
    read_all(&mut link, &mut caught, |_| {});
    Ok((feeds, caught))
}

fn a_mirror_plugin_joining_late_reads_the_snapshot_before_the_stream() {
    use dereth_headless::remote::{AttachPoint, RemoteEngine, StandInLauncher};
    let point = AttachPoint::open(None).expect("listening");
    let facts =
        dereth_headless::plugins::host_facts(&dereth_testkit::plugins::conformance_config());
    let engine = RemoteEngine::new(
        Rc::new(StandInLauncher { argv: Vec::new() }),
        dereth_headless::remote::Admits::Host,
        facts,
    )
    .with_attached(point.attached());
    let mut run = PluginRun::with_engine(Box::new(engine), |_| {});
    let reader = |id: &'static str| {
        let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
        std::thread::spawn(move || snapshot_reader(&endpoint, &token, id))
    };
    // One joins before the world: its snapshot is empty.
    let early = reader("test.early");
    run.load(
        point
            .accept(std::time::Duration::from_secs(10))
            .expect("it connects"),
    );
    run.login("long-solo-play", None);
    run.advance(60.0);
    // One joins a minute into the world: the state so far, then the stream.
    let late = reader("test.late");
    let package = point
        .accept(std::time::Duration::from_secs(10))
        .expect("it connects");
    let so_far = run.joining_snapshot().messages();
    run.load(package);
    run.advance(2.0);
    drop(run);
    let (feeds, early) = early.join().expect("its thread").expect("it read");
    assert!(feeds.contains(&"snapshot".to_owned()), "{feeds:?}");
    let first = &early.frames[0];
    assert!(
        first.snapshot && first.messages.is_empty() && !first.more,
        "{first:?}"
    );
    assert!(early.frames[1..].iter().all(|f| !f.snapshot));
    let (_, late) = late.join().expect("its thread").expect("it read");
    let pieces = late.frames.iter().take_while(|f| f.snapshot).count();
    assert!(pieces >= 1, "a snapshot first");
    assert!(late.frames[..pieces - 1].iter().all(|f| f.more));
    assert!(!late.frames[pieces - 1].more, "the snapshot ends");
    let sent: Vec<Vec<u8>> = late.frames[..pieces]
        .iter()
        .flat_map(|f| f.messages.iter())
        .map(|m| m.bytes.clone())
        .collect();
    assert!(!so_far.is_empty());
    assert_eq!(
        sent, so_far,
        "the snapshot is the host's, whole and in order"
    );
    let live = &late.frames[pieces..];
    assert!(!live.is_empty() && live.iter().all(|f| !f.snapshot));
    assert_eq!(live[0].n, 1, "the stream from the plugin's first frame");
    note_asserted(
        "plugins.remote.a-mirror-plugin-joining-late-reads-the-snapshot-before-the-stream",
    );
}

fn a_plugin_in_lockstep_may_take_longer_than_an_entrys_budget() {
    use dereth_headless::remote::{AttachPoint, RemoteEngine, StandInLauncher};
    let point = AttachPoint::open(None).expect("listening");
    let time = PluginTime::default();
    let (endpoint, token, theirs) = (
        point.endpoint().to_owned(),
        point.token().to_owned(),
        time.clone(),
    );
    let plugin = std::thread::spawn(move || slow_lockstep(&endpoint, &token, &theirs, 10));
    let package = point
        .accept(std::time::Duration::from_secs(10))
        .expect("it connects");
    let facts =
        dereth_headless::plugins::host_facts(&dereth_testkit::plugins::conformance_config());
    let engine = RemoteEngine::new(
        Rc::new(StandInLauncher { argv: Vec::new() }),
        dereth_headless::remote::Admits::Host,
        facts,
    )
    .with_attached(point.attached())
    .with_clock(Rc::new(time));
    let mut run = PluginRun::with_engine(Box::new(engine), |c| c.limits.call_budget_ms = 50.0);
    run.load(package);
    for _ in 0..10 {
        run.frame();
    }
    let console = run.console("test.lockstep");
    // Unloaded, it is told goodbye and goes, whatever became of its frames.
    drop(run);
    plugin.join().expect("its thread").expect("it ran");
    assert_eq!(
        console.iter().filter(|l| l.starts_with("done ")).count(),
        10,
        "{console:?}"
    );
    assert!(!console.iter().any(|l| l.contains("budget")), "{console:?}");
    note_asserted("plugins.remote.a-plugin-in-lockstep-may-take-longer-than-an-entrys-budget");
}

/// The host's side of a mirror plugin a test drives frame by frame: in the pre-game, every call
/// answered at once, `x-test.size` with how many bytes it was sent.
#[derive(Debug, Default)]
struct Mirrored;

impl dereth_plugin_api::HostCalls for Mirrored {
    fn call(&mut self, op: &str, args: &[Value]) -> Result<Value, dereth_plugin_api::CallError> {
        let named = args.first().cloned().unwrap_or_default();
        Ok(match op {
            "session.info" => Value::map().with("phase", "pregame"),
            "x-test.size" => {
                let n = named.get("data").as_bytes().map_or(0, <[u8]>::len);
                Value::Int(i64::try_from(n).unwrap_or(-1))
            }
            _ => Value::Nil,
        })
    }
    fn console(&mut self, _line: &str) {}
    fn module_source(&mut self, _name: &str) -> Option<String> {
        None
    }
}

/// The host's clock moves this many milliseconds each frame a test drives: 250 frames a second.
const MS_PER_FRAME: u64 = 4;

/// A plugin in mirror mode at its own pace, driven by a test frame by frame on the host's
/// clock, which moves [`MS_PER_FRAME`] each frame.
struct MirrorDriver {
    vm: Box<dyn dereth_plugin_api::engine::ScriptInstance>,
    host: Mirrored,
    time: PluginTime,
    /// The frames driven so far.
    n: i64,
    _point: dereth_plugin_process::AttachPoint,
}

impl MirrorDriver {
    /// Let in the plugin `plugin` runs on a thread of its own, handed the endpoint and the token,
    /// and welcome it.
    fn connect<T: Send + 'static>(
        plugin: impl FnOnce(String, String) -> T + Send + 'static,
    ) -> (Self, std::thread::JoinHandle<T>) {
        use dereth_plugin_api::ScriptEngine as _;
        use dereth_plugin_process::{
            Admits, AttachPoint, HostFacts, RemoteEngine, StandInLauncher,
        };
        let point = AttachPoint::open(None).expect("listening");
        let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
        let thread = std::thread::spawn(move || plugin(endpoint, token));
        let package = point
            .accept(std::time::Duration::from_secs(10))
            .expect("it connects");
        let time = PluginTime::default();
        let facts = HostFacts {
            game: "dereth".into(),
            host_name: "dereth-test".into(),
            host_version: "1".into(),
            capabilities: Value::map().with("core", "full").with("messages", "full"),
            unavailable: Vec::new(),
            facts: vec!["time".into()],
        };
        let engine = RemoteEngine::new(
            Rc::new(StandInLauncher { argv: Vec::new() }),
            Admits::Host,
            facts,
        )
        .with_attached(point.attached())
        .with_clock(Rc::new(time.clone()));
        let mut vm = engine
            .instantiate(dereth_plugin_api::engine::Limits::default())
            .expect("an instance");
        let m = package.manifest().expect("its manifest");
        vm.package(&m, &package.origin, &package.files);
        let mut host = Mirrored;
        vm.load_bytes(&mut host, "attached", b"").expect("welcomed");
        (
            Self {
                vm,
                host,
                time,
                n: 0,
                _point: point,
            },
            thread,
        )
    }

    /// One host frame: `messages` received, a chat line, then the frame's facts, which close it;
    /// then, as a host does at the end of each frame, the plugin's calls are answered and what
    /// waits for it written.
    fn frame(&mut self, messages: &[Vec<u8>]) -> Result<(), dereth_plugin_api::ScriptError> {
        use dereth_plugin_api::Event;
        self.n += 1;
        self.time
            .0
            .fetch_add(MS_PER_FRAME, std::sync::atomic::Ordering::SeqCst);
        for m in messages {
            let e = Event::new("messages.raw.received", Value::Bytes(m.clone()));
            self.vm.deliver(&mut self.host, &e)?;
        }
        let line = Event::new("chat.line", Value::map().with("seq", self.n));
        self.vm.deliver(&mut self.host, &line)?;
        let facts = Event::new("frame.facts", Value::map().with("seq", self.n));
        self.vm.deliver(&mut self.host, &facts)?;
        self.vm.service(&mut self.host)
    }

    /// Write what waits for the plugin, as the host does each frame, without a frame of its own.
    fn flush(&mut self) -> Result<(), dereth_plugin_api::ScriptError> {
        self.vm.service(&mut self.host)
    }

    /// The host's clock, in seconds.
    fn seconds(&self) -> f64 {
        use dereth_plugin_api::VmClock as _;
        self.time.now().as_secs_f64()
    }
}

/// Message `j` of frame `k`, `len` bytes long: the two numbers first.
fn numbered(k: i64, j: usize, len: usize) -> Vec<u8> {
    let mut m = k.to_le_bytes().to_vec();
    m.extend_from_slice(&u32::try_from(j).unwrap_or(u32::MAX).to_le_bytes());
    m.resize(len.max(12), 0xA5);
    m
}

/// The frame and the number a message of [`numbered`] carries.
fn numbers(m: &[u8]) -> (i64, u32) {
    let k = i64::from_le_bytes(m[..8].try_into().expect("eight bytes"));
    let j = u32::from_le_bytes(m[8..12].try_into().expect("four bytes"));
    (k, j)
}

/// Say a mirror plugin's hello as `id`, for the pre-game and the world, at its own pace, asking for
/// the messages, the frame facts and the chat lines, and read the welcome.
fn mirror_hello(link: &mut Connection, token: &str, id: &str) -> Result<(), String> {
    mirror_hello_in(link, token, id, &["pregame", "world"])
}

/// [`mirror_hello`], the plugin active in `contexts`.
fn mirror_hello_in(
    link: &mut Connection,
    token: &str,
    id: &str,
    contexts: &[&str],
) -> Result<(), String> {
    link.send(&Frame::Hello(Hello {
        protocol: vec![PROTOCOL],
        token: Some(token.to_owned()),
        mode: Mode::Mirror,
        plugin: Some(
            Value::map()
                .with("id", id)
                .with("name", "Mirror")
                .with("version", "1.0.0")
                .with("api", "0.8")
                .with(
                    "contexts",
                    Value::List(contexts.iter().map(|c| Value::from(*c)).collect()),
                ),
        ),
        feeds: vec![
            "messages.raw".into(),
            "frame.facts".into(),
            "chat.lines".into(),
        ],
        pace: Pace::Free,
        sdk: None,
    }))
    .map_err(|e| e.to_string())?;
    match link.recv(None) {
        Ok(Frame::Welcome(_)) => Ok(()),
        other => Err(format!("no welcome: {other:?}")),
    }
}

/// What a mirror plugin read: its frames, and the answers to its calls, in the order they came.
#[derive(Debug, Default)]
struct Caught {
    frames: Vec<dereth_plugin_remote::MirrorFrame>,
    results: Vec<(u64, Result<Value, String>)>,
}

impl Caught {
    /// Every message of every frame, as the frame and number it carries.
    fn messages(&self) -> Vec<(i64, u32)> {
        self.frames
            .iter()
            .flat_map(|f| f.messages.iter().map(|m| numbers(&m.bytes)))
            .collect()
    }

    /// The `seq` of every chat line of every frame.
    fn lines(&self) -> Vec<i64> {
        self.frames
            .iter()
            .flat_map(|f| f.events.iter().filter_map(|(_, d)| d.get("seq").as_i64()))
            .collect()
    }
}

/// Read frames and answers into `caught` until the host says goodbye or the connection ends,
/// calling `each` after every one; a frame cut off by the end is not one.
fn read_all(link: &mut Connection, caught: &mut Caught, mut each: impl FnMut(&Caught)) {
    loop {
        match link.recv(None) {
            Ok(Frame::Frame(f)) => caught.frames.push(f),
            Ok(Frame::Result { id, answer }) => {
                caught.results.push((id, answer.map_err(|f| f.text)));
            }
            Ok(_) => {}
            Err(_) => return,
        }
        each(caught);
    }
}

/// Run `f` on a thread of its own and answer what it answers: a guard against a hang only, never
/// what a test asserts.
fn hang_guard<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)));
    });
    match rx.recv_timeout(std::time::Duration::from_secs(300)) {
        Ok(Ok(v)) => v,
        Ok(Err(panic)) => std::panic::resume_unwind(panic),
        Err(_) => panic!("the host or the plugin hung: one waited on the other"),
    }
}

/// A plugin that reads nothing for more than a second of the host's clock, while the host sends
/// it a world-entry burst and then a busy world's messages at 250 frames a second, is kept, and
/// once it reads it is sent every message and every event once, in order, with the latest facts:
/// the frames that waited for it merged, each carrying the `n` of the last frame it holds.
fn a_mirror_plugin_that_stalls_is_kept_and_catches_up_on_merged_frames() {
    use std::sync::atomic::{AtomicI64, Ordering};
    /// The frames it reads nothing in.
    const STALL: i64 = 1000;
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let seen = std::sync::Arc::new(AtomicI64::new(0));
    let theirs = seen.clone();
    let (caught, sent, last, stalled) = hang_guard(move || {
        let (mut d, plugin) = MirrorDriver::connect(move |endpoint, token| {
            let mut link = Connection::connect(&endpoint).map_err(|e| e.to_string())?;
            mirror_hello(&mut link, &token, "test.stall")?;
            // It reads nothing until the host has sent the whole stall.
            wait.recv().map_err(|e| e.to_string())?;
            let mut caught = Caught::default();
            read_all(&mut link, &mut caught, |c| {
                if let Some(f) = c.frames.last() {
                    theirs.store(i64::try_from(f.n).unwrap_or(-1), Ordering::SeqCst);
                }
            });
            Ok::<_, String>(caught)
        });
        let mut sent = Vec::new();
        let mut drive = |d: &mut MirrorDriver, count: usize, len: usize| {
            let k = d.n + 1;
            let messages: Vec<Vec<u8>> = (0..count).map(|j| numbered(k, j, len)).collect();
            sent.extend((0..count).map(|j| (k, u32::try_from(j).unwrap_or(u32::MAX))));
            d.frame(&messages)
                .map_err(|e| format!("frame {k}: {}", e.message))
        };
        for k in 1..=STALL {
            // A world-entry burst, then a busy world.
            let count = if k <= 5 { 400 } else { 20 };
            drive(&mut d, count, 1024).expect("the host's frame goes on");
        }
        let stalled = d.seconds();
        go.send(()).expect("the plugin waits");
        let mut caught_up = false;
        for _ in 0..1_000_000 {
            drive(&mut d, 1, 64).expect("the host's frame goes on");
            if seen.load(Ordering::SeqCst) == d.n {
                caught_up = true;
                break;
            }
        }
        assert!(caught_up, "the plugin never caught up");
        let last = d.n;
        drop(d);
        let caught = plugin.join().expect("its thread").expect("it ran");
        (caught, sent, last, stalled)
    });
    assert!(
        stalled > 1.0,
        "the stall is {stalled} s of the host's clock"
    );
    assert_eq!(caught.messages(), sent, "every message once, in order");
    assert_eq!(
        caught.lines(),
        (1..=last).collect::<Vec<_>>(),
        "every event once, in order"
    );
    for f in &caught.frames {
        let n = i64::try_from(f.n).unwrap_or(-1);
        assert_eq!(
            f.facts.get("seq").as_i64(),
            Some(n),
            "its facts are its last frame's"
        );
        let newest = f.messages.last().map(|m| numbers(&m.bytes).0);
        assert_eq!(newest, Some(n), "its n is its last frame's");
    }
    assert_eq!(
        caught.frames.last().map(|f| f.n),
        u64::try_from(last).ok(),
        "the latest facts"
    );
    assert!(
        caught.frames.len() < usize::try_from(last).unwrap_or(0)
            && caught.frames.iter().any(|f| f.events.len() > 1),
        "{} frames for {last}: the frames that waited merged",
        caught.frames.len()
    );
    note_asserted(
        "plugins.remote.a-mirror-plugin-that-stalls-is-kept-and-catches-up-on-merged-frames",
    );
}

/// A plugin that never reads past its welcome is dropped, as having stopped reading, once more
/// than the host's bound waits for it, and not before; each host frame until then goes on. What
/// it was sent is whole: no frame written twice, none skipped.
///
/// The first frame is small, so the connection takes it whole however little the system lets the
/// connection hold: what reaches a plugin that stopped reading is only the frames the connection
/// took whole before the host let it go, and a mebibyte frame fits only when the system has grown
/// the connection's buffers that far.
fn a_mirror_plugin_that_stops_reading_is_dropped_once_its_backlog_passes_the_bound() {
    use dereth_plugin_process::engine::MIRROR_BACKLOG;
    /// Each frame's messages after the first: a mebibyte.
    const MESSAGES: usize = 16;
    const LEN: usize = 64 << 10;
    /// The first frame's one message.
    const FIRST: usize = 1 << 10;
    let per_frame = MESSAGES * LEN;
    let (stop, wait) = std::sync::mpsc::channel::<()>();
    let (caught, sent, dropped) = hang_guard(move || {
        let (mut d, plugin) = MirrorDriver::connect(move |endpoint, token| {
            let mut link = Connection::connect(&endpoint).map_err(|e| e.to_string())?;
            mirror_hello(&mut link, &token, "test.deaf")?;
            wait.recv().map_err(|e| e.to_string())?;
            // Once it is gone, what reached it is read.
            let mut caught = Caught::default();
            read_all(&mut link, &mut caught, |_| {});
            Ok::<_, String>(caught)
        });
        let mut sent = Vec::new();
        let mut dropped = None;
        for k in 1..=3 * (MIRROR_BACKLOG / per_frame) {
            let k = i64::try_from(k).unwrap_or(-1);
            let messages: Vec<Vec<u8>> = if k == 1 {
                vec![numbered(k, 0, FIRST)]
            } else {
                (0..MESSAGES).map(|j| numbered(k, j, LEN)).collect()
            };
            if let Err(e) = d.frame(&messages) {
                dropped = Some((k, e));
                break;
            }
            sent.extend((0..messages.len()).map(|j| (k, u32::try_from(j).unwrap_or(u32::MAX))));
        }
        let after = d.frame(&[]);
        assert!(after.is_err(), "it stays gone");
        stop.send(()).expect("the plugin waits");
        drop(d);
        let caught = plugin.join().expect("its thread").expect("it ran");
        (caught, sent, dropped)
    });
    let (k, e) = dropped.expect("it is dropped");
    assert_eq!(e.kind, dereth_plugin_api::ScriptErrorKind::Ended, "{e:?}");
    assert!(e.message.contains("stopped reading"), "{}", e.message);
    let made = FIRST + (usize::try_from(k).unwrap_or(1) - 1) * per_frame;
    assert!(
        made > MIRROR_BACKLOG,
        "dropped at frame {k}, {made} bytes made: not past the bound"
    );
    let got = caught.messages();
    assert!(!got.is_empty(), "it was sent frames");
    assert_eq!(
        got,
        sent[..got.len()],
        "nothing written twice, nothing skipped"
    );
    note_asserted(
        "plugins.remote.a-mirror-plugin-that-stops-reading-is-dropped-once-its-backlog-passes-the-bound",
    );
}

/// A plugin that is behind, the connection full of the host's frames, and then sends calls far
/// larger than the connection holds, reading nothing meanwhile, while the host keeps sending it
/// frames: neither waits on the other. The host's frames go on and it reads and answers every call;
/// once the plugin reads, it is sent every frame and every answer, in order.
fn a_mirror_plugin_sending_large_calls_while_behind_is_read_and_answered_in_order() {
    use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
    /// Its calls, each a mebibyte.
    const CALLS: u64 = 24;
    const LEN: usize = 1 << 20;
    /// The frames, 32 KiB each, the host sends before the plugin starts its calls: many times what
    /// the connection holds, and well within the host's bound.
    const BEHIND: i64 = 600;
    /// The last frame that carries messages, so what waits for the plugin stays well under the
    /// host's bound however slowly the plugin's thread runs; the frames after it carry only facts.
    const LAST_FULL: i64 = 2 * BEHIND;
    let (behind, wait) = std::sync::mpsc::channel::<()>();
    // Told each of the host's frames from the one the plugin starts its calls at, so the plugin
    // can wait for frames to go by while its first call sits in the connection.
    let (tick, ticks) = std::sync::mpsc::channel::<()>();
    let host_frames = std::sync::Arc::new(AtomicI64::new(0));
    let done = std::sync::Arc::new(AtomicBool::new(false));
    let (frames_seen, all_in) = (host_frames.clone(), done.clone());
    let (caught, sent, during) = hang_guard(move || {
        let (mut d, plugin) = MirrorDriver::connect(move |endpoint, token| {
            let mut link = Connection::connect(&endpoint).map_err(|e| e.to_string())?;
            mirror_hello(&mut link, &token, "test.busy")?;
            wait.recv().map_err(|e| e.to_string())?;
            let from = frames_seen.load(Ordering::SeqCst);
            for id in 1..=CALLS {
                let data = vec![u8::try_from(id).unwrap_or(0); LEN];
                link.send(&Frame::Call {
                    id,
                    entry: None,
                    op: "x-test.size".into(),
                    args: Value::map().with("data", Value::Bytes(data)),
                })
                .map_err(|e| e.to_string())?;
                if id == 1 {
                    // Two of the host's frames go by, written to a plugin that reads nothing,
                    // while its first call waits in the connection.
                    let first = frames_seen.load(Ordering::SeqCst);
                    while frames_seen.load(Ordering::SeqCst) < first + 2 {
                        ticks.recv().map_err(|e| e.to_string())?;
                    }
                }
            }
            let during = frames_seen.load(Ordering::SeqCst) - from;
            let mut caught = Caught::default();
            read_all(&mut link, &mut caught, |c| {
                if c.results.len() as u64 == CALLS {
                    all_in.store(true, Ordering::SeqCst);
                }
            });
            Ok::<_, String>((caught, during))
        });
        let mut sent = Vec::new();
        let mut answered = false;
        for _ in 0..1_000_000 {
            let k = d.n + 1;
            let messages: Vec<Vec<u8>> = if k <= LAST_FULL {
                (0..8).map(|j| numbered(k, j, 4096)).collect()
            } else {
                Vec::new()
            };
            sent.extend((0..u32::try_from(messages.len()).unwrap_or(0)).map(|j| (k, j)));
            d.frame(&messages).expect("the host's frame goes on");
            host_frames.store(d.n, Ordering::SeqCst);
            if d.n >= BEHIND {
                let _ = tick.send(());
            }
            if d.n == BEHIND {
                behind.send(()).expect("the plugin waits");
            }
            if done.load(Ordering::SeqCst) {
                answered = true;
                break;
            }
        }
        assert!(answered, "its calls were never all answered");
        drop(d);
        let (caught, during) = plugin.join().expect("its thread").expect("it ran");
        (caught, sent, during)
    });
    assert!(
        during >= 2,
        "the host's frames went on while the plugin sent: {during}"
    );
    let want: Vec<(u64, Result<Value, String>)> = (1..=CALLS)
        .map(|id| (id, Ok(Value::Int(i64::try_from(LEN).unwrap_or(-1)))))
        .collect();
    assert_eq!(caught.results, want, "every call answered once, in order");
    // The answers came behind the frames they were answered after: reading them all, it read
    // those frames too.
    let got = caught.messages();
    assert!(!got.is_empty(), "it was sent frames");
    assert_eq!(got, sent[..got.len()], "its frames in order, none lost");
    note_asserted(
        "plugins.remote.a-mirror-plugin-sending-large-calls-while-behind-is-read-and-answered-in-order",
    );
}

/// A mirror plugin's windows of its own drawing, as a sidecar sends them each tick: a mebibyte
/// of vertices.
fn drawing(id: u64) -> Frame {
    Frame::Call {
        id,
        entry: None,
        op: "ui.immediate.frame".into(),
        args: Value::map()
            .with("frame", Value::map())
            .with("data", Value::Bytes(vec![0x5A; 1 << 20])),
    }
}

/// A host that offers what the headless client offers, running the plugin that connects to
/// `point`, configured by `f`.
fn attached_run(
    point: &dereth_plugin_process::AttachPoint,
    f: impl FnOnce(&mut dereth_plugin_host::HostConfig),
) -> PluginRun {
    use dereth_plugin_process::{Admits, RemoteEngine, StandInLauncher};
    let facts =
        dereth_headless::plugins::host_facts(&dereth_testkit::plugins::conformance_config());
    let engine = RemoteEngine::new(
        Rc::new(StandInLauncher { argv: Vec::new() }),
        Admits::Host,
        facts,
    )
    .with_attached(point.attached());
    PluginRun::with_engine(Box::new(engine), f)
}

/// A sidecar welcomed at the character list, active in `contexts`, that sends its windows'
/// drawing `calls` times without reading, then reads until all are answered: on the plugin host's
/// own path, each of its calls is answered and neither side waits on the other.
fn draws_before_the_world(id: &'static str, contexts: &'static [&'static str]) {
    use std::sync::atomic::{AtomicBool, Ordering};
    const CALLS: u64 = 24;
    let all_in = std::sync::Arc::new(AtomicBool::new(false));
    let theirs = all_in.clone();
    let (caught, status) = hang_guard(move || {
        let point = dereth_plugin_process::AttachPoint::open(None).expect("listening");
        let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
        let plugin = std::thread::spawn(move || {
            let mut link = Connection::connect(&endpoint).map_err(|e| e.to_string())?;
            mirror_hello_in(&mut link, &token, id, contexts)?;
            for call in 1..=CALLS {
                link.send(&drawing(call)).map_err(|e| e.to_string())?;
            }
            let mut caught = Caught::default();
            read_all(&mut link, &mut caught, |c| {
                if c.results.len() as u64 == CALLS {
                    theirs.store(true, Ordering::SeqCst);
                }
            });
            Ok::<_, String>(caught)
        });
        let package = point
            .accept(std::time::Duration::from_secs(10))
            .expect("it connects");
        let mut run = attached_run(&point, |_| {});
        run.load(package);
        let mut answered = false;
        for _ in 0..1_000_000 {
            run.frame();
            if all_in.load(Ordering::SeqCst) {
                answered = true;
                break;
            }
        }
        let status = run.status(id);
        assert!(
            answered,
            "{id}: its calls were never all answered: {status}"
        );
        drop(run);
        let caught = plugin.join().expect("its thread").expect("it ran");
        (caught, status)
    });
    assert_eq!(status, "running", "{id}");
    let ids: Vec<u64> = caught.results.iter().map(|(id, _)| *id).collect();
    assert_eq!(
        ids,
        (1..=CALLS).collect::<Vec<_>>(),
        "{id}: each answered once, in order"
    );
}

/// A sidecar welcomed at the character list sends its windows' drawing, more than its connection
/// holds, reading nothing: the plugin host reads and answers its calls every frame, whether it
/// enters the plugin with an event (active before the world) or not (active in the world alone),
/// and neither side waits on the other.
fn a_mirror_plugin_is_read_every_frame_whether_or_not_the_host_enters_it() {
    draws_before_the_world("test.pregame", &["pregame", "world"]);
    draws_before_the_world("test.inworld", &["world"]);
    note_asserted(
        "plugins.remote.a-mirror-plugin-is-read-every-frame-whether-or-not-the-host-enters-it",
    );
}

/// The welcome a plugin in its own process reads names the API version the host implements, and
/// no extensions: the desktop and headless hosts offer none.
/// Behaviour: plugins.remote.the-welcome-names-the-hosts-api-version
#[test]
fn the_welcome_names_the_hosts_api_version() {
    let welcome = hang_guard(|| {
        let id = "test.welcome";
        let point = dereth_plugin_process::AttachPoint::open(None).expect("listening");
        let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
        let plugin = std::thread::spawn(move || {
            let mut link = Connection::connect(&endpoint).map_err(|e| e.to_string())?;
            link.send(&Frame::Hello(Hello {
                protocol: vec![PROTOCOL],
                token: Some(token),
                mode: Mode::Mirror,
                plugin: Some(
                    Value::map()
                        .with("id", id)
                        .with("name", "Welcome")
                        .with("version", "1.0.0")
                        .with("api", "0.10"),
                ),
                feeds: vec!["frame.facts".into()],
                pace: Pace::Free,
                sdk: None,
            }))
            .map_err(|e| e.to_string())?;
            match link.recv(None) {
                Ok(Frame::Welcome(w)) => Ok(*w),
                other => Err(format!("no welcome: {other:?}")),
            }
        });
        let package = point
            .accept(std::time::Duration::from_secs(10))
            .expect("it connects");
        let mut run = attached_run(&point, |c| {
            c.api = dereth_plugin_api::ApiVersion::new(1, 2);
        });
        run.load(package);
        run.frame();
        let welcome = plugin.join().expect("its thread").expect("a welcome");
        drop(run);
        welcome
    });
    assert_eq!(welcome.api, "1.2");
    assert!(welcome.extensions.is_empty(), "{:?}", welcome.extensions);
}

/// A clock moved on a fixed step at each reading: whatever reads it twice around some work finds
/// the work took the step.
#[derive(Debug, Default)]
struct Stepped(std::cell::Cell<u64>);

/// What each reading of a [`Stepped`] clock moves it on, in milliseconds.
const STEP_MS: u64 = 20;

impl dereth_plugin_api::VmClock for Stepped {
    fn now(&self) -> std::time::Duration {
        self.0.set(self.0.get() + STEP_MS);
        std::time::Duration::from_millis(self.0.get())
    }
}

/// A clock that never moves: nothing takes any time on it.
#[derive(Debug, Default)]
struct Still;

impl dereth_plugin_api::VmClock for Still {
    fn now(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

/// A host offering what the headless client offers, with entries of 4 ms, running the plugin that
/// connects to `point`: the plugin host's own clock (each entry's time) and the clock the plugin's
/// calls are answered against, each moved [`STEP_MS`] at every reading when `heavy`, still
/// otherwise.
fn clocked_run(point: &dereth_plugin_process::AttachPoint, heavy: bool) -> PluginRun {
    use dereth_plugin_host::{MemoryStorage, PluginHost, StaticSource};
    let clock = || -> Rc<dyn dereth_plugin_api::VmClock> {
        if heavy {
            Rc::new(Stepped::default())
        } else {
            Rc::new(Still)
        }
    };
    let facts =
        dereth_headless::plugins::host_facts(&dereth_testkit::plugins::conformance_config());
    let engine = dereth_plugin_process::RemoteEngine::new(
        Rc::new(dereth_plugin_process::StandInLauncher { argv: Vec::new() }),
        dereth_plugin_process::Admits::Host,
        facts,
    )
    .with_attached(point.attached())
    .with_clock(clock());
    let mut config = dereth_testkit::plugins::conformance_config();
    config.limits.call_budget_ms = 4.0;
    let host_clock: Box<dyn dereth_plugin_api::VmClock> = if heavy {
        Box::new(Stepped::default())
    } else {
        Box::new(Still)
    };
    let host = PluginHost::new(
        config,
        Box::new(engine),
        Box::new(StaticSource::default()),
        Box::new(MemoryStorage::default()),
    )
    .with_vm_clock(host_clock);
    PluginRun::on_host(host)
}

/// What a mirror plugin read, in the order it came: each frame, and each answer by its call.
#[derive(Debug)]
enum Read {
    Frame(dereth_plugin_remote::MirrorFrame),
    Answer(u64),
}

/// A sidecar's run over the recorded login, welcomed at the character list: with `calls`, it first
/// sends its windows' drawing that many times without reading, then reads. What it read, and the
/// plugin's status once its calls are answered.
fn over_the_login(id: &'static str, calls: u64, heavy: bool) -> (Vec<Read>, String) {
    use std::sync::atomic::{AtomicU64, Ordering};
    let answered = std::sync::Arc::new(AtomicU64::new(0));
    let theirs = answered.clone();
    let point = dereth_plugin_process::AttachPoint::open(None).expect("listening");
    let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
    let plugin = std::thread::spawn(move || {
        let mut link = Connection::connect(&endpoint).map_err(|e| e.to_string())?;
        mirror_hello(&mut link, &token, id)?;
        for call in 1..=calls {
            link.send(&drawing(call)).map_err(|e| e.to_string())?;
        }
        let mut read = Vec::new();
        loop {
            match link.recv(None) {
                Ok(Frame::Frame(f)) => read.push(Read::Frame(f)),
                Ok(Frame::Result { id, .. }) => {
                    read.push(Read::Answer(id));
                    theirs.fetch_add(1, Ordering::SeqCst);
                }
                Ok(_) => {}
                Err(_) => return Ok::<_, String>(read),
            }
        }
    });
    let package = point
        .accept(std::time::Duration::from_secs(10))
        .expect("it connects");
    let mut run = clocked_run(&point, heavy);
    run.load(package);
    run.login("long-solo-play", Some("+Aldric"));
    let mut frames = 0;
    while answered.load(Ordering::SeqCst) < calls && frames < 1_000_000 {
        run.frame();
        frames += 1;
    }
    let status = run.status(id);
    drop(run);
    let read = plugin.join().expect("its thread").expect("it ran");
    (read, status)
}

/// Every message of every frame `read` holds, and the last frame's number.
fn heard(read: &[Read]) -> (Vec<dereth_plugin_remote::Message>, u64) {
    let frames = read.iter().filter_map(|r| match r {
        Read::Frame(f) => Some(f),
        Read::Answer(_) => None,
    });
    let mut messages = Vec::new();
    let mut last = 0;
    for f in frames {
        assert!(f.n > last, "frame {} after {last}", f.n);
        last = f.n;
        messages.extend(f.messages.iter().cloned());
    }
    (messages, last)
}

/// A mirror plugin that sends its windows' drawing faster than the host answers it, each answer
/// taking more than its share of a frame on the host's clock, through the whole login: it is
/// never suspended nor held, its calls are answered once and in order, no more than one a frame
/// (the one started is finished, the rest wait in its connection), and it is handed every game
/// message and every frame's facts, as a plugin that asks nothing is.
fn a_mirror_plugin_that_sends_faster_than_the_host_answers_is_slowed_not_stopped() {
    const CALLS: u64 = 12;
    let (light, _) = hang_guard(|| over_the_login("test.light", 0, false));
    let (heavy, status) = hang_guard(|| over_the_login("test.heavy", CALLS, true));
    assert_eq!(status, "running", "never suspended");
    let answers: Vec<u64> = heavy
        .iter()
        .filter_map(|r| match r {
            Read::Answer(id) => Some(*id),
            Read::Frame(_) => None,
        })
        .collect();
    assert_eq!(
        answers,
        (1..=CALLS).collect::<Vec<_>>(),
        "once each, in order"
    );
    // Between one frame and the next, what the host answered in one frame's share.
    let mut in_a_frame = 0;
    for r in &heavy {
        match r {
            Read::Frame(_) => in_a_frame = 0,
            Read::Answer(id) => {
                in_a_frame += 1;
                assert!(
                    in_a_frame <= 1,
                    "call {id}: {in_a_frame} answered in one frame"
                );
            }
        }
    }
    let (light_messages, light_last) = heard(&light);
    let (heavy_messages, heavy_last) = heard(&heavy);
    assert!(!light_messages.is_empty(), "the login's messages");
    assert!(
        heavy_messages.starts_with(&light_messages),
        "every game message, as a plugin that asks nothing hears them: {} of {}",
        heavy_messages.len(),
        light_messages.len()
    );
    assert!(
        heavy_last >= light_last,
        "every frame's facts: {heavy_last} of {light_last}"
    );
    note_asserted(
        "plugins.remote.a-mirror-plugin-that-sends-faster-than-the-host-answers-is-slowed-not-stopped",
    );
}

/// A plugin in its own process, in-frame, hearing every frame's facts, each entry taking more than
/// its share of a frame on the host's clock: suspended, it is told why and its connection closes,
/// so it is not left waiting on a host that will never enter it again.
fn a_suspended_plugin_in_its_own_process_is_let_go() {
    let (told, status) = hang_guard(|| {
        let point = dereth_plugin_process::AttachPoint::open(None).expect("listening");
        let (endpoint, token) = (point.endpoint().to_owned(), point.token().to_owned());
        let plugin = std::thread::spawn(move || {
            let mut link = Connection::connect(&endpoint).map_err(|e| e.to_string())?;
            link.send(&Frame::Hello(Hello {
                protocol: vec![PROTOCOL],
                token: Some(token),
                mode: Mode::InFrame,
                plugin: Some(
                    Value::map()
                        .with("id", "test.slow")
                        .with("name", "Slow")
                        .with("version", "1.0.0")
                        .with("api", "0.8")
                        .with(
                            "contexts",
                            Value::List(vec![Value::from("pregame"), Value::from("world")]),
                        ),
                ),
                feeds: Vec::new(),
                pace: Pace::Free,
                sdk: None,
            }))
            .map_err(|e| e.to_string())?;
            loop {
                match link.recv(None) {
                    Ok(Frame::Init { entry }) => {
                        link.send(&Frame::Call {
                            id: 1,
                            entry: Some(entry),
                            op: "events.subscribe".into(),
                            args: Value::map().with("event", "frame.facts"),
                        })
                        .map_err(|e| e.to_string())?;
                        while !matches!(link.recv(None), Ok(Frame::Result { .. }) | Err(_)) {}
                        link.send(&Frame::Done {
                            entry,
                            answer: Ok(Value::Nil),
                        })
                        .map_err(|e| e.to_string())?;
                    }
                    Ok(Frame::Deliver { entry, .. }) => link
                        .send(&Frame::Done {
                            entry,
                            answer: Ok(Value::Nil),
                        })
                        .map_err(|e| e.to_string())?,
                    Ok(Frame::Bye { reason }) => return Ok::<_, String>(reason),
                    Ok(_) => {}
                    Err(e) => return Ok(format!("no goodbye: {e}")),
                }
            }
        });
        let package = point
            .accept(std::time::Duration::from_secs(10))
            .expect("it connects");
        use dereth_plugin_host::{MemoryStorage, PluginHost, StaticSource};
        let facts =
            dereth_headless::plugins::host_facts(&dereth_testkit::plugins::conformance_config());
        // Its entries' budgets are read from a clock that never moves: only the host's own clock
        // finds it past its share.
        let engine = dereth_plugin_process::RemoteEngine::new(
            Rc::new(dereth_plugin_process::StandInLauncher { argv: Vec::new() }),
            dereth_plugin_process::Admits::Host,
            facts,
        )
        .with_attached(point.attached())
        .with_clock(Rc::new(Still));
        let mut config = dereth_testkit::plugins::conformance_config();
        config.limits.call_budget_ms = 4.0;
        let host = PluginHost::new(
            config,
            Box::new(engine),
            Box::new(StaticSource::default()),
            Box::new(MemoryStorage::default()),
        )
        .with_vm_clock(Box::new(Stepped::default()));
        let mut run = PluginRun::on_host(host);
        run.load(package);
        let mut frames = 0;
        while run.status("test.slow") == "running" && frames < 1000 {
            run.frame();
            frames += 1;
        }
        let status = run.status("test.slow");
        // Kept loaded, as a suspended plugin is: it is told all the same.
        let mut gone = false;
        for _ in 0..1_000_000 {
            if plugin.is_finished() {
                gone = true;
                break;
            }
            run.frame();
        }
        assert!(gone, "a suspended plugin was never let go: {status}");
        let told = plugin.join().expect("its thread").expect("it ran");
        drop(run);
        (told, status)
    });
    assert_eq!(status, "suspended");
    assert!(
        told.starts_with("suspended: over its share of a frame"),
        "{told}"
    );
    note_asserted("plugins.remote.a-suspended-plugin-in-its-own-process-is-let-go");
}

/// A host frame with more messages than one frame on the wire carries (a world's first moments),
/// and one with more bytes, reach a mirror plugin whole, through the client's own reading of the
/// frames each is split into: every message and every frame's chat line once, in order, the
/// latest facts, and the plugin kept.
fn a_host_frame_too_large_for_one_frame_reaches_a_mirror_plugin_whole() {
    use dereth_plugin_remote::wire::{MAX_ATTACHMENTS, MAX_FRAME};
    use std::sync::atomic::{AtomicU64, Ordering};
    // More messages than one frame carries; then more bytes than one frame carries.
    let many = 2 * MAX_ATTACHMENTS + 500;
    let (large, large_len) = (5, MAX_FRAME / 4);
    let seen = std::sync::Arc::new(AtomicU64::new(0));
    let theirs = seen.clone();
    let (got, sent) = hang_guard(move || {
        let (mut d, plugin) = MirrorDriver::connect(move |endpoint, token| {
            let manifest = Value::map()
                .with("id", "test.burst")
                .with("name", "Burst")
                .with("version", "1.0.0")
                .with("api", "0.8")
                .with(
                    "contexts",
                    Value::List(vec![Value::from("pregame"), Value::from("world")]),
                );
            let mut got = Vec::new();
            dereth_plugin_process::client::mirror(
                &endpoint,
                &token,
                manifest,
                &["messages.raw", "frame.facts", "chat.lines"],
                |f| {
                    theirs.store(f.n, Ordering::SeqCst);
                    got.push(f.clone());
                    true
                },
            )?;
            Ok::<_, String>(got)
        });
        let mut sent = Vec::new();
        for (count, len) in [(many, 64), (large, large_len), (3, 64)] {
            let k = d.n + 1;
            let messages: Vec<Vec<u8>> = (0..count).map(|j| numbered(k, j, len)).collect();
            sent.extend(messages.iter().map(|m| numbers(m)));
            d.frame(&messages).expect("the plugin is kept");
        }
        let last = u64::try_from(d.n).unwrap_or(0);
        let mut whole = false;
        for _ in 0..1_000_000 {
            if seen.load(Ordering::SeqCst) == last {
                whole = true;
                break;
            }
            d.flush().expect("the plugin is kept");
        }
        assert!(whole, "the plugin never had the last frame");
        drop(d);
        let got = plugin.join().expect("its thread").expect("it ran");
        (got, sent)
    });
    assert!(got.iter().all(|f| !f.more), "each handed over whole");
    let have: Vec<(i64, u32)> = got
        .iter()
        .flat_map(|f| f.messages.iter().map(|m| numbers(&m.bytes)))
        .collect();
    assert!(
        have == sent,
        "every message once, in order: {} of {}",
        have.len(),
        sent.len()
    );
    let lines: Vec<Option<i64>> = got
        .iter()
        .flat_map(|f| f.events.iter().map(|(_, d)| d.get("seq").as_i64()))
        .collect();
    assert_eq!(
        lines,
        [Some(1), Some(2), Some(3)],
        "every chat line once, in order"
    );
    for f in &got {
        let n = i64::try_from(f.n).unwrap_or(-1);
        assert_eq!(
            f.facts.get("seq").as_i64(),
            Some(n),
            "its facts are its last frame's"
        );
    }
    assert_eq!(got.last().map(|f| f.n), Some(3), "the latest facts");
    note_asserted(
        "plugins.remote.a-host-frame-too-large-for-one-frame-reaches-a-mirror-plugin-whole",
    );
}

/// The reference plugin, a package that runs as a Python program.
const EXAMPLE: &str = "docs/plugins/examples/remote-python";

/// The core cases a plugin in its own process plays, as each case's own Lua does.
const CASES: [&str; 4] = ["commands", "chat-lines", "events-order", "store"];

fn a_python_plugin_in_its_own_process_passes_the_core_cases_over_the_socket() {
    let launcher = python_reference();
    for case in CASES {
        assert_case_on("core", case, Some(engine(launcher.clone())));
    }
    note_asserted(
        "plugins.remote.a-python-plugin-in-its-own-process-passes-the-core-cases-over-the-socket",
    );
}

fn a_rust_plugin_in_its_own_process_passes_the_core_cases_over_the_socket() {
    for case in CASES {
        assert_case_on("core", case, Some(engine(Rc::new(RustStandIn))));
    }
    note_asserted(
        "plugins.remote.a-rust-plugin-in-its-own-process-passes-the-core-cases-over-the-socket",
    );
}

/// The headless client starts a package that runs as a program as it loads: its own command, in
/// its folder, and it answers, having heard the five chat lines of the login: the welcome, the
/// three channels' and the tunnel's first.
fn a_package_that_runs_as_a_program_starts_it_as_it_loads() {
    let example = read_package(&workspace_root().join(EXAMPLE));
    let config = dereth_testkit::plugins::conformance_config();
    let engine = dereth_headless::plugins::process_engine(&config);
    let mut run = PluginRun::with_engine(Box::new(engine), |_| {});
    run.load(example);
    run.login("long-solo-play", Some("+Aldric"));
    run.type_line("/pyhello");
    assert!(
        run.printed()
            .iter()
            .any(|l| l == "Hello from Python: 5 lines heard."),
        "{:?} {:?}",
        run.printed(),
        run.console("example.remote-hello")
    );
    note_asserted("plugins.remote.a-package-that-runs-as-a-program-starts-it-as-it-loads");
}

/// A package in the desktop client's plugins folder that runs as a program starts as it is
/// enabled, nothing asked of the player, and answers its command; at the next start it starts
/// again.
fn the_desktop_starts_a_packages_program_as_it_is_enabled_and_it_answers() {
    // The example package in the desktop's plugins folder, started with the Python this machine
    // has.
    let settings = settings_folder("process");
    let example = workspace_root().join(EXAMPLE);
    let folder = settings.join("plugins").join("remote-python");
    std::fs::create_dir_all(&folder).expect("the plugins folder");
    for f in ["main.py", "remote_plugin.py"] {
        std::fs::copy(example.join(f), folder.join(f)).expect("copied");
    }
    let argv: Vec<String> = dereth_testkit::remote::python()
        .into_iter()
        .chain(["-B".to_owned(), "main.py".to_owned()])
        .collect();
    let manifest = std::fs::read_to_string(example.join("plugin.toml"))
        .expect("the manifest")
        .lines()
        .take_while(|l| !l.starts_with("[process]"))
        .map(|l| format!("{l}\n"))
        .collect::<String>();
    let command = Value::List(argv.iter().map(|a| Value::from(a.as_str())).collect()).to_json();
    std::fs::write(
        folder.join("plugin.toml"),
        format!("{manifest}[process]\ncommand = {command}\nwindows = {command}\n"),
    )
    .expect("written");
    // A budget no busy machine runs past: what is tested is the start and the answer, not how fast
    // a program answers.
    let desktop = dereth_client::plugins::DesktopPlugins {
        settings_dir: Some(settings.clone()),
        call_budget_ms: Some(60_000.0),
        ..Default::default()
    };
    let mut run = PluginRun::on_host(desktop.host());
    run.frame();
    run.host()
        .set_ticked("example.remote-hello", true)
        .expect("found");
    run.frame();
    assert!(run.host().question().is_none(), "nothing is asked");
    // Told as started when its program came up over frames, as loaded when it was ready at once.
    frames_until(&mut run, |r| {
        r.status("example.remote-hello") == "running"
            && r.printed().iter().any(|l| {
                l.ends_with("Hello from Python started.")
                    || l.ends_with("Hello from Python loaded.")
            })
    });
    run.login("long-solo-play", Some("+Aldric"));
    run.type_line("/pyhello");
    frames_until(&mut run, |r| {
        r.printed()
            .iter()
            .any(|l| l.starts_with("Hello from Python: "))
    });
    // The next start: it starts again.
    drop(run);
    let mut again = PluginRun::on_host(desktop.host());
    frames_until(&mut again, |r| {
        r.status("example.remote-hello") == "running"
    });
    assert!(again.host().question().is_none());
    drop(again);
    let _ = std::fs::remove_dir_all(&settings);
    note_asserted(
        "plugins.remote.the-desktop-starts-a-packages-program-as-it-is-enabled-and-it-answers",
    );
}

fn a_mirror_plugin_keeps_its_own_copy_and_its_action_is_carried_out_and_answered() {
    use dereth_plugin_process::{spawn, Admits, AttachPoint, RemoteEngine, StandInLauncher};
    let point = AttachPoint::open(None).expect("listening");
    let mut argv = dereth_testkit::remote::python();
    argv.extend(["-I".to_owned(), "-B".to_owned()]);
    argv.push(
        workspace_root()
            .join("dereth/testkit/tests/fixtures/remote-plugin/mirror.py")
            .display()
            .to_string(),
    );
    let mut child = spawn(&argv, None, point.endpoint(), point.token()).expect("started");
    // It connects of its own accord, before the character enters the world, in lockstep: the
    // host waits for it each frame, so what it sees does not turn on its speed.
    let package = point
        .accept(std::time::Duration::from_secs(10))
        .expect("it connects");
    let facts =
        dereth_headless::plugins::host_facts(&dereth_testkit::plugins::conformance_config());
    let engine = RemoteEngine::new(
        Rc::new(StandInLauncher { argv: Vec::new() }),
        Admits::Host,
        facts,
    )
    .with_attached(point.attached());
    let mut run = PluginRun::with_engine(Box::new(engine), |_| {});
    run.load(package);
    run.login("long-solo-play", Some("+Aldric"));
    run.advance(5.0);
    let console = run.console("test.mirror");
    let told = console
        .iter()
        .find(|l| l.starts_with("replica: player 0x"))
        .unwrap_or_else(|| panic!("{console:?} {:?}", run.status("test.mirror")));
    assert!(told.contains("some ordered events"), "{told}");
    // The events of its own windows reach it without its subscribing: the area they are drawn in.
    assert!(
        console.iter().any(|l| l == "screen 800x600, unasked"),
        "{console:?}"
    );
    let selected = run
        .world_mut()
        .selected
        .map(|s| format!("selected 0x{:08X},", s.0));
    assert!(
        selected.is_some_and(|s| told.contains(&s)),
        "{told} {:?}",
        run.world_mut().selected
    );
    // A game error: its message, then the line the client prints for it, from the client's own
    // table, in the same frame and in that order.
    let code = 0x0401;
    run.server_says(&[dereth_testkit::plugins::ui_event(
        &dereth_protocol::comms::CommunicationWeenieError { error_type: code },
    )]);
    run.advance(0.5);
    let line = dereth_client_contract::chat::failure::handle_failure_event(code, "")
        .expect("a line for the error")
        .body;
    let console = run.console("test.mirror");
    assert!(
        console.iter().any(
            |l| l.starts_with(&format!("error 0x{code:04X}; the frame's lines: "))
                && l.contains(&line)
        ),
        "{line:?} {console:?}"
    );
    drop(run);
    dereth_plugin_process::Started::stop(&mut child);
    note_asserted("plugins.remote.a-mirror-plugin-keeps-its-own-copy-and-its-action-is-carried-out-and-answered");
}
