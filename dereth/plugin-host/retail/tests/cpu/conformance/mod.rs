//! Behaviour: none (the host's conformance fixture, a test path of its own: what the plugin API's
//! conformance runner asks of it over the plugin connection, and how the client's frames carry it
//! out)
//!
//! A host started for the conformance runner, its fixture served over the plugin connection while a
//! fake client stands behind the hooks. The frame clock moves only while the run waits on it, so
//! no case's outcome turns on how fast this machine answers.

use std::sync::Mutex;

use dereth_client_sdk::plugin_api::Value as Wire;
use dereth_client_sdk::plugin_process::fixture::Runner as Link;
use dereth_client_sdk::plugin_remote::fixture::{Answer, Ask};
use dereth_plugin_host_retail::conformance::value_of;
use dereth_plugin_host_retail::game::heading_of;
use dereth_plugin_host_retail::hooks::{on_frame, Hooks};
use dereth_plugin_host_retail::table::Table;
use serde_json::{json, Value};

use crate::common::Fake;

/// A folder of this test's own under the system's temporary folder.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dereth-retail-host-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

/// The conformance runner's side, as the runner reaches a host's fixture: its requests and the
/// host's answers as JSON, `{ "t": "ok", … }`, `{ "t": "unsupported", "what" }` or
/// `{ "t": "failed", "why" }`.
struct Runner(Link);

/// A value the connection carried, as JSON.
fn json_of(v: &Wire) -> Value {
    serde_json::from_str(&v.to_json()).unwrap_or(Value::Null)
}

impl Runner {
    /// Attach through the endpoint file the host writes, as a runner with `--host-endpoint` does.
    fn attach(file: &std::path::Path) -> Self {
        Self::attach_with(file, None).expect("welcomed")
    }

    /// [`Self::attach`], proving `token` in place of the file's where one is given: `None` where
    /// the host does not welcome it.
    fn attach_with(file: &std::path::Path, token: Option<&str>) -> Option<Self> {
        let f = loop {
            // Written whole once it reads.
            if let Some(f) = std::fs::read_to_string(file)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            {
                break f;
            }
            std::thread::yield_now();
        };
        let endpoint = f["endpoint"].as_str().expect("its endpoint");
        let token = token.unwrap_or_else(|| f["token"].as_str().expect("its token"));
        Link::connect(endpoint, token).ok().map(Self)
    }

    /// Ask op `t` with `fields`, where `files` are its bytes: the answer.
    fn ask_with(&mut self, t: &str, fields: Value, files: Option<(&str, Wire)>) -> Value {
        let mut fields = value_of(&fields);
        if let Some((k, v)) = files {
            fields = fields.with(k, v);
        }
        match self.0.ask(&Ask::new(t, fields)).expect("an answer") {
            Answer::Ok(v) => {
                let mut j = json_of(&v);
                if let Value::Object(m) = &mut j {
                    m.insert("t".to_owned(), json!("ok"));
                }
                j
            }
            Answer::Unsupported(what) => json!({ "t": "unsupported", "what": what }),
            Answer::Failed(why) => json!({ "t": "failed", "why": why }),
        }
    }

    /// Ask op `t` with `fields`: the answer.
    fn ask(&mut self, t: &str, fields: Value) -> Value {
        self.ask_with(t, fields, None)
    }

    /// Ask op `t`, answered `ok`.
    fn ok(&mut self, t: &str, fields: Value) -> Value {
        let a = self.ask(t, fields);
        assert_eq!(a["t"], "ok", "{t}: {a}");
        a
    }

    fn describe(&mut self) -> Value {
        self.ok("describe", json!({}))
    }

    /// Begin case `case` (`profile/name`), unhurried, with no host table and no HTTPS answers.
    fn begin(&mut self, case: &str) {
        self.ok(
            "case.begin",
            json!({ "case": case, "budget": "unhurried", "host": {}, "bindings": null }),
        );
    }

    /// Load the package in folder `dir`, each file's bytes named by its path inside it. Its id.
    fn load(&mut self, dir: &std::path::Path) -> String {
        let mut files = std::collections::BTreeMap::new();
        for e in std::fs::read_dir(dir).expect("the package") {
            let path = e.expect("a file").path();
            let name = path
                .file_name()
                .expect("named")
                .to_string_lossy()
                .into_owned();
            files.insert(name, Wire::Bytes(std::fs::read(&path).expect("its bytes")));
        }
        let name = dir
            .file_name()
            .expect("named")
            .to_string_lossy()
            .into_owned();
        let a = self.ask_with(
            "plugin.load",
            json!({ "name": name }),
            Some(("files", Wire::Map(files))),
        );
        assert_eq!(a["t"], "ok", "{a}");
        a["id"].as_str().expect("its id").to_owned()
    }

    fn live(&mut self, ground: f64) {
        self.ok("world.live", json!({ "ground": ground }));
    }

    fn advance(&mut self, to: f64) {
        self.ok("advance", json!({ "to": to }));
    }

    /// The outcome of the case whose plugin is `plugin`.
    fn collect(&mut self, plugin: &str) -> Value {
        self.ok("collect", json!({ "plugin": plugin }))["outcome"].clone()
    }

    fn end(&mut self) {
        self.ok("case.end", json!({}));
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.0.bye();
    }
}

/// A host started for the conformance runner, its fixture served over the plugin connection through the
/// endpoint file `file` in this test's own folder `name`, with the client's own paths in `missing`
/// not found. The hooks, and where the endpoint file is.
fn fixture_host(
    table: &Table,
    name: &str,
    missing: &[&'static str],
) -> (
    Mutex<Option<Hooks>>,
    std::path::PathBuf,
    std::thread::JoinHandle<Result<(), String>>,
) {
    let (to_frame, from_runner) = std::sync::mpsc::channel();
    let mut hooks = Hooks::for_conformance(table, None, from_runner).expect("hooks");
    for m in missing {
        hooks.path_missing(m);
    }
    let file = scratch(name).join("endpoint.json");
    let _ = std::fs::remove_file(&file);
    let served = {
        let file = file.clone();
        std::thread::spawn(move || {
            let served =
                dereth_plugin_host_retail::fixture::serve(&file, "dereth-retail", &to_frame);
            // The test's folder, once the runner is done with it.
            if let Some(dir) = file.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
            served
        })
    };
    (Mutex::new(Some(hooks)), file, served)
}

/// Frames at the character screen until `done`, the frame clock moving only while the run waits
/// for it (an advance): between the runner's requests no time passes, so a case's outcome never
/// turns on how fast this machine answers. Answers the frame clock's time.
fn frames_until(
    hooks: &Mutex<Option<Hooks>>,
    client: &mut Fake<'_>,
    done: impl Fn() -> bool,
) -> f64 {
    let mut now = 0.0_f64;
    // A guard against a hang only: the whole suite takes well under a second of frames.
    let started = std::time::Instant::now();
    while !done() {
        let waiting = hooks
            .lock()
            .expect("the hooks")
            .as_ref()
            .is_some_and(Hooks::advancing);
        if waiting {
            now += 0.05;
            client.walk(0.05);
        } else {
            std::thread::yield_now();
        }
        client.time = now;
        on_frame(hooks, client, now);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(600),
            "the run never ended"
        );
    }
    now
}

/// The host started for the conformance runner serves it over the runner's own socket: the
/// runner attaches through the endpoint file the host writes, and the host describes itself as
/// the retail host, with the profiles it claims and what its fixture can do.
#[test]
fn the_conformance_runner_attaches_through_the_hosts_endpoint_file() {
    let table = Table::built_in().expect("the table");
    let (hooks, file, served) = fixture_host(&table, "conformance", &[]);
    let runner = {
        let file = file.clone();
        std::thread::spawn(move || {
            // Where the host listens, read before the runner attaches: once one is welcomed the
            // endpoint file goes and the host listens no more.
            let f: Value = loop {
                if let Some(f) = std::fs::read_to_string(&file)
                    .ok()
                    .and_then(|t| serde_json::from_str(&t).ok())
                {
                    break f;
                }
                std::thread::yield_now();
            };
            let mut runner = Runner::attach(&file);
            // One runner at a time: a second is refused while the first is served.
            let second = Link::connect(
                f["endpoint"].as_str().expect("its endpoint"),
                f["token"].as_str().expect("its token"),
            )
            .is_err();
            (runner.describe(), second)
        })
    };
    let mut client = Fake::new(&hooks);
    client.screen = Some(crate::common::screen(&table, "character_list"));
    frames_until(&hooks, &mut client, || runner.is_finished());
    let (described, second_refused) = runner.join().expect("the runner");
    assert!(second_refused, "a second runner was let in");
    assert_eq!(described["host"], "dereth-retail");
    assert_eq!(described["game"], "dereth");
    assert_eq!(described["clock"], "real");
    assert!(described["api"]
        .as_str()
        .is_some_and(|a| a.starts_with("0.")));
    assert_eq!(
        described["profiles"],
        json!(["core", "ui", "nav", "automation", "overlay"])
    );
    let has = |list: &str, name: &str| {
        described[list]
            .as_array()
            .is_some_and(|l| l.iter().any(|n| n == name))
    };
    assert!(has("needs", "input.say"));
    // Its only world is the live one, and it keeps the movements it carried out.
    let worlds: Vec<&Value> = described["needs"]
        .as_array()
        .expect("its needs")
        .iter()
        .filter(|n| n.as_str().is_some_and(|n| n.starts_with("world.")))
        .collect();
    assert_eq!(worlds, [&json!("world.live")]);
    assert!(has("needs", "outcome.moves"));
    // The player's own movement, by the client's movement keys.
    assert!(has("needs", "input.player_moves"));
    // The plugins' own HTTPS, and a case's answers for it.
    assert!(has("capabilities", "net.http"));
    assert!(has("needs", "host.net"));
    assert!(described["extensions"].is_object());
    // The runner said goodbye; the host's connection is done, and its endpoint file gone.
    frames_until(&hooks, &mut client, || served.is_finished());
    served.join().expect("the server").expect("served");
    assert!(!file.exists());
}

/// Only a runner that proves the host's token in its first frame is let in: a wrong token, or a
/// first frame that is no `hello`, closes the connection with nothing said, and the endpoint file
/// stays for the runner that proves it.
#[test]
fn only_a_runner_that_proves_the_token_is_let_in_to_the_fixture() {
    let table = Table::built_in().expect("the table");
    let (hooks, file, served) = fixture_host(&table, "conformance-token", &[]);
    let runner = {
        let file = file.clone();
        std::thread::spawn(move || {
            let wrong = Runner::attach_with(&file, Some(&"0".repeat(64))).is_none();
            let stays = file.exists();
            // A first frame that is no hello, though the token is in it.
            let text = std::fs::read_to_string(&file).expect("the file");
            let f: Value = serde_json::from_str(&text).expect("JSON");
            let addr = f["endpoint"]
                .as_str()
                .and_then(|e| e.strip_prefix("tcp:"))
                .expect("TCP");
            let mut other = std::net::TcpStream::connect(addr).expect("connected");
            let first = Wire::map()
                .with("t", "describe")
                .with("token", f["token"].as_str().unwrap_or_default());
            let bytes =
                dereth_client_sdk::plugin_remote::wire::encode(&first, &[]).expect("a frame");
            std::io::Write::write_all(&mut other, &bytes).expect("sent");
            let mut one = [0u8; 1];
            let not_hello = matches!(std::io::Read::read(&mut other, &mut one), Ok(0) | Err(_));
            let mut runner = Runner::attach(&file);
            (wrong, stays, not_hello, runner.describe()["host"].clone())
        })
    };
    let mut client = Fake::new(&hooks);
    client.screen = Some(crate::common::screen(&table, "character_list"));
    frames_until(&hooks, &mut client, || runner.is_finished());
    let (wrong, stays, not_hello, host) = runner.join().expect("the runner");
    assert!(wrong, "a wrong token was answered");
    assert!(
        stays,
        "the file went for a runner that did not prove the token"
    );
    assert!(not_hello, "a first frame that is no hello was answered");
    assert_eq!(host, "dereth-retail");
    frames_until(&hooks, &mut client, || served.is_finished());
    served.join().expect("the server").expect("served");
}

/// Each of the runner's ops is answered as the conformance page says: a case begun, its plugin
/// loaded from the frame's attachments (its id answered), the time advanced and the player's
/// line taken, and what came out collected (its status, console, the lines it printed by its id,
/// the host's events); a scripted world, a recorded session, a scripted character list, a scripted
/// server's step, a case's key bindings, a step this host does not take and an op it does not
/// know are answered unsupported, naming what it lacks; and a malformed op failed.
#[test]
fn the_fixture_answers_each_of_the_runners_ops_over_the_plugin_connection() {
    let table = Table::built_in().expect("the table");
    let (hooks, file, served) = fixture_host(&table, "conformance-ops", &[]);
    let dir = scratch("conformance-ops").join("echo");
    std::fs::create_dir_all(&dir).expect("a folder");
    std::fs::write(
        dir.join("plugin.toml"),
        "id = \"test.echo\"\nname = \"Echo\"\nversion = \"0.1.0\"\napi = \"0.3\"\n\
         contexts = [\"pregame\", \"world\"]\n",
    )
    .expect("a manifest");
    std::fs::write(
        dir.join("main.lua"),
        "print(\"started\")\ncommands.add(\"echo\", \"\", function(args) chat.print(\"echo \" .. args) end)\n",
    )
    .expect("a script");
    let runner = std::thread::spawn(move || {
        let mut r = Runner::attach(&file);
        let mut answers = Vec::new();
        let mut note = |a: Value| answers.push(a);
        // Not this host's, each naming what it lacks.
        note(r.ask(
            "case.begin",
            json!({ "case": "core/x", "bindings": { "f1": "/x" } }),
        ));
        r.begin("core/echo");
        let id = r.load(&dir);
        note(r.ask("world.scripted", json!({ "world": {} })));
        note(r.ask("world.replay", json!({ "session": "s", "character": null })));
        note(r.ask("world.pregame", json!({ "pregame": {}, "world": {} })));
        note(r.ask(
            "server",
            json!({ "step": { "after": 0, "kind": "die", "args": {} } }),
        ));
        note(r.ask(
            "input",
            json!({ "step": { "after": 0, "kind": "canvas", "args": {} } }),
        ));
        note(r.ask("dance", json!({})));
        note(r.ask("advance", json!({})));
        r.advance(0.5);
        r.ok(
            "input",
            json!({ "step": { "after": 0.5, "kind": "say", "args": { "say": "/echo hi" } } }),
        );
        r.advance(1.0);
        let outcome = r.collect(&id);
        r.end();
        (id, answers, outcome)
    });
    let mut client = Fake::new(&hooks);
    client.screen = Some(crate::common::screen(&table, "character_list"));
    frames_until(&hooks, &mut client, || runner.is_finished());
    let (id, answers, outcome) = runner.join().expect("the runner");
    assert_eq!(id, "test.echo");
    let said: Vec<(String, String)> = answers
        .iter()
        .map(|a| {
            (
                a["t"].as_str().unwrap_or_default().to_owned(),
                a["what"]
                    .as_str()
                    .or(a["why"].as_str())
                    .unwrap_or_default()
                    .to_owned(),
            )
        })
        .collect();
    let pair = |t: &str, w: &str| (t.to_owned(), w.to_owned());
    assert_eq!(
        said,
        [
            pair("unsupported", "host.bindings"),
            pair("unsupported", "world.scripted"),
            pair("unsupported", "world.replay"),
            pair("unsupported", "world.pregame"),
            pair("unsupported", "server.die"),
            pair("unsupported", "input.canvas"),
            pair("unsupported", "the op dance"),
            pair("failed", "a malformed advance"),
        ]
    );
    assert_eq!(outcome["status"], "running");
    assert_eq!(outcome["console"], json!(["started"]));
    assert_eq!(
        outcome["printed"],
        json!([
            { "by": "host", "text": "Echo loaded." },
            { "by": "test.echo", "text": "echo hi" }
        ])
    );
    assert_eq!(
        outcome["events"],
        json!([{ "kind": "loaded", "plugin": "test.echo", "detail": null }])
    );
    // Every list and text an outcome names is there, those this host does not keep empty.
    for k in ["hidden", "sent", "copied", "keys", "played", "moves"] {
        assert_eq!(outcome[k], json!([]), "{k}");
    }
    assert_eq!(outcome["overlays"], "");
    // The plugins' windows of their own drawing: none drawn, the runner's screen told.
    assert_eq!(outcome["immediate"], "screen 800x600 scale=1\n");
    assert!(outcome["place"].is_null());
    assert!(
        outcome["bar"].is_array() && outcome["ui"].is_string() && outcome["layout"].is_string()
    );
    frames_until(&hooks, &mut client, || served.is_finished());
    served.join().expect("the server").expect("served");
}

/// A conformance run's advance is answered at the first frame at or past its time, counted from
/// the frame its case's host was made, and never before that host has run a frame; the frames
/// before it run on, never waiting for the runner.
#[test]
fn a_conformance_advance_answers_at_the_first_frame_past_its_time() {
    let table = Table::built_in().expect("the table");
    let (hooks, file, _served) = fixture_host(&table, "advance-endpoint", &[]);
    let dir = scratch("advance");
    std::fs::write(
        dir.join("plugin.toml"),
        "id = \"test.advance\"\nname = \"Advance\"\nversion = \"0.1.0\"\napi = \"0.3\"\n",
    )
    .expect("a manifest");
    std::fs::write(dir.join("main.lua"), "print(\"hi\")\n").expect("a script");
    let (advanced, heard) = std::sync::mpsc::channel();
    let runner = std::thread::spawn(move || {
        let mut r = Runner::attach(&file);
        r.begin("core/advance");
        let id = r.load(&dir);
        r.advance(2.0);
        advanced.send(()).expect("told");
        r.end();
        id
    });
    let mut client = Fake::new(&hooks);
    client.screen = Some(crate::common::screen(&table, "character_list"));
    let mut now = 0.0_f64;
    let mut answered_at = None;
    // Frames until the runner is done, however slowly its thread is let run; the bound only ends a
    // hang, and a runner not done by then fails the test rather than leaving it waiting.
    let give_up = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while std::time::Instant::now() < give_up {
        on_frame(&hooks, &mut client, now);
        if answered_at.is_none() && heard.try_recv().is_ok() {
            answered_at = Some(now);
        }
        if runner.is_finished() {
            break;
        }
        std::thread::yield_now();
        // Time moves only once the case's host waits on it.
        if hooks
            .lock()
            .expect("the hooks")
            .as_ref()
            .is_some_and(Hooks::advancing)
        {
            now += 0.5;
        }
    }
    assert!(
        runner.is_finished(),
        "the runner was not done in two minutes"
    );
    assert_eq!(runner.join().expect("the runner"), "test.advance");
    let at = answered_at.expect("the advance was answered");
    // The host was made at time zero; the advance came at the first frame at or past 2 s (the
    // answer is seen at the frame after the one that sent it).
    assert!((2.0..=3.0).contains(&at), "answered at {at}");
}

/// A place in Holtburg, facing north.
fn at_holtburg() -> dereth_client_sdk::primitives::Position {
    use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};
    Position::new(
        CellId(0xA9B4_0019),
        Frame::new(Vec3::new(70.0, 30.0, 94.0), Quat::from_heading(0.0)),
    )
}

/// What one case leaves never reaches the next in the live world: a case whose plugin left the run
/// lock on and a movement control held, with a vendor and a trade open and something selected,
/// is followed by a case made ready with all of it undone through the client's own paths (the
/// controls let go, the run lock off, the vendor closed, the trade window hidden, nothing
/// selected) and the character back at its spot facing north, though the first left it turned
/// away; and the next case's moves are its own alone.
#[test]
fn a_live_case_leaves_nothing_held_open_or_selected_for_the_next() {
    const VENDOR: u32 = 0x5000_0077;
    const PARTNER: u32 = 0x5000_0099;
    const TRADE_PANEL: u32 = 20;
    let table = Table::built_in().expect("the table");
    let (hooks, file, _served) = fixture_host(&table, "live-reset-endpoint", &[]);
    let mut client = Fake::new(&hooks);
    let (_, stamp) = crate::common::enter_world(&hooks, &mut client, &table, at_holtburg());
    let dir = scratch("live-reset");
    let plugin = |name: &str, main: &str| {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).expect("a folder");
        std::fs::write(
            d.join("plugin.toml"),
            format!(
                "id = \"test.{name}\"\nname = \"{name}\"\nversion = \"0.1.0\"\napi = \"0.7\"\n\
                 contexts = [\"world\"]\n[permissions]\n\"act.interactive\" = \"Moves.\"\n"
            ),
        )
        .expect("a manifest");
        std::fs::write(d.join("main.lua"), main).expect("a script");
        d
    };
    // The run lock on and the sidestep held, never let go, and the character turned away from
    // north.
    let leaky = plugin(
        "leaky",
        "on(\"session.login\", function() nav.autorun(true) nav.motion(\"strafe_right\") \
         nav.face(120, { at_once = true }) end)\n",
    );
    let quiet = plugin("quiet", "print(\"here\")\n");
    let (running, heard) = std::sync::mpsc::channel();
    let runner = std::thread::spawn(move || {
        let mut r = Runner::attach(&file);
        r.begin("nav/leaky");
        r.load(&leaky);
        r.live(30.0);
        r.advance(1.0);
        running.send(()).expect("told");
        r.advance(3.0);
        let left = r.collect("test.leaky");
        r.end();
        r.begin("nav/quiet");
        r.load(&quiet);
        r.live(30.0);
        r.advance(1.0);
        let next = r.collect("test.quiet");
        r.end();
        (left, next)
    });
    // While the first case runs, the player has a vendor open, a trade under way and something
    // selected.
    let mut now = client.time;
    let mut opened = false;
    let started = std::time::Instant::now();
    while !runner.is_finished() {
        if !opened && heard.try_recv().is_ok() {
            opened = true;
            let turned = client.body.map(|b| heading_of(b.frame.rotation));
            assert!(
                turned.is_some_and(|h| (h - 120.0).abs() < 3.0),
                "{turned:?}"
            );
            client.open_vendor = VENDOR;
            client.selection = PARTNER;
            let player = hooks
                .lock()
                .expect("the hooks")
                .as_ref()
                .and_then(|h| h.game().world().player)
                .expect("the player");
            let register = dereth_client_sdk::protocol::events::pack_event(
                player,
                stamp + 1,
                &dereth_client_sdk::protocol::trade::TradeRegisterTrade {
                    initiator: player,
                    partner: dereth_client_sdk::primitives::ObjectId(PARTNER),
                    stamp: 0.0,
                },
            )
            .expect("the trade's registration");
            dereth_plugin_host_retail::hooks::on_message(&hooks, &register);
        }
        if hooks
            .lock()
            .expect("the hooks")
            .as_ref()
            .is_some_and(Hooks::advancing)
        {
            now += 0.05;
            client.walk(0.05);
        } else {
            std::thread::yield_now();
        }
        client.time = now;
        on_frame(&hooks, &mut client, now);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(600),
            "the run never ended"
        );
    }
    let (left, next) = runner.join().expect("the runner");
    assert!(opened);
    // The first case ran by the run lock and the sidestep, and left both on.
    assert_eq!(left["moves"], json!(["autorun on", "hold strafe_right"]));
    // Made ready for the next: each let go, closed, hidden or cleared through the client's own
    // paths, and the character back at its spot, facing north.
    assert!(!client.autorun, "the run lock");
    assert!(client.held.is_empty(), "{:?}", client.held);
    assert_eq!(client.open_vendor, 0, "the vendor");
    assert!(
        client.panels.contains(&(TRADE_PANEL, false)),
        "{:?}",
        client.panels
    );
    assert_eq!(client.selection, 0, "the selection");
    let spot = dereth_plugin_host_retail::conformance::SPOTS[0];
    let body = client.body.expect("the body");
    assert!(spot.distance(&body) < 1.0, "{body:?}");
    let heading = heading_of(body.frame.rotation).rem_euclid(360.0);
    assert!(heading.min(360.0 - heading) < 3.0, "{heading}");
    // Sent there facing north by the command itself.
    assert!(
        client.commands.iter().all(|c| c.ends_with(" 1 0 0 0")),
        "{:?}",
        client.commands
    );
    // The next case's moves are its own: none.
    assert_eq!(next["moves"], json!([]));
    assert_eq!(next["console"], json!(["here"]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A case's player moves the character themselves (`input.player_moves`) only where the client's
/// handler of the movement keys was hooked: without it, the fixture does not say it can.
#[test]
fn the_players_own_movement_is_a_step_only_where_the_clients_movement_keys_are_hooked() {
    let table = Table::built_in().expect("the table");
    let needs = |missing: bool| {
        let name = if missing {
            "moves-missing"
        } else {
            "moves-found"
        };
        let paths: &[&'static str] = if missing { &["player-moved"] } else { &[] };
        let (hooks, file, _served) = fixture_host(&table, name, paths);
        let runner = std::thread::spawn(move || Runner::attach(&file).describe());
        let mut client = Fake::new(&hooks);
        frames_until(&hooks, &mut client, || runner.is_finished());
        runner.join().expect("the runner")["needs"].clone()
    };
    let has = |l: &Value, n: &str| l.as_array().is_some_and(|l| l.iter().any(|x| x == n));
    assert!(has(&needs(false), "input.player_moves"));
    let without = needs(true);
    assert!(!has(&without, "input.player_moves"));
    assert!(has(&without, "input.say"));
}

/// A jump one live case leaves charging is put down for the next through the client's own path,
/// never leapt: the character stays on the ground at its spot.
#[test]
fn a_jump_a_live_case_leaves_charging_is_put_down_without_a_leap_for_the_next() {
    let table = Table::built_in().expect("the table");
    let (hooks, file, _served) = fixture_host(&table, "live-jump-endpoint", &[]);
    let mut client = Fake::new(&hooks);
    crate::common::enter_world(&hooks, &mut client, &table, at_holtburg());
    let dir = scratch("live-jump");
    let plugin = |name: &str, main: &str| {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).expect("a folder");
        std::fs::write(
            d.join("plugin.toml"),
            format!(
                "id = \"test.{name}\"\nname = \"{name}\"\nversion = \"0.1.0\"\napi = \"0.7\"\n\
                 contexts = [\"world\"]\n[permissions]\n\"act.interactive\" = \"Jumps.\"\n"
            ),
        )
        .expect("a manifest");
        std::fs::write(d.join("main.lua"), main).expect("a script");
        d
    };
    // A full second's charge, the case over long before it.
    let charger = plugin(
        "charger",
        "on(\"session.login\", function() nav.jump({ ms = 1000 }) end)\n",
    );
    let quiet = plugin("quiet", "print(\"here\")\n");
    let runner = std::thread::spawn(move || {
        let mut r = Runner::attach(&file);
        let mut case = |name: &str, package: &std::path::Path, plugin: &str| {
            r.begin(name);
            r.load(package);
            r.live(30.0);
            r.advance(0.3);
            let outcome = r.collect(plugin);
            r.end();
            outcome
        };
        let left = case("nav/charger", &charger, "test.charger");
        let next = case("nav/quiet", &quiet, "test.quiet");
        (left, next)
    });
    frames_until(&hooks, &mut client, || runner.is_finished());
    let (left, next) = runner.join().expect("the runner");
    assert_eq!(left["moves"], json!(["hold jump"]));
    assert_eq!(next["moves"], json!([]));
    assert_eq!(client.jumps, ["charge", "put down"]);
    assert!(client.leap.is_none() && client.flight.is_none());
    let spot = dereth_plugin_host_retail::conformance::SPOTS[0];
    let body = client.body.expect("the body");
    assert!(spot.distance(&body) < 1.0, "{body:?}");
    assert!((body.frame.origin.z - spot.z).abs() < 0.01, "{body:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The host's claims (`conformance-claims.toml`) name the profiles it describes itself as
/// claiming, and claim lacking nothing its fixture says it can do.
#[test]
fn the_hosts_claims_agree_with_what_its_fixture_describes() {
    use dereth_plugin_host_retail::conformance::{NEEDS, PROFILES};
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance-claims.toml"),
    )
    .expect("the claims");
    let claims: toml::Table = toml::from_str(&text).expect("the claims are TOML");
    let names = |k: &str| -> Vec<String> {
        claims[k]
            .as_array()
            .expect("a list")
            .iter()
            .map(|v| v.as_str().expect("a name").to_owned())
            .collect()
    };
    assert_eq!(claims["host"].as_str(), Some("dereth-retail"));
    assert_eq!(names("profiles"), PROFILES);
    for need in names("lacks") {
        assert!(!NEEDS.contains(&need.as_str()), "claimed lacking {need}");
    }
}
