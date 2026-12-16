//! The runner over a fixture of its own: a case's operations reach the fixture in order, and each
//! expectation is compared as the conformance page says.

use std::path::{Path, PathBuf};

use dereth_plugin_conformance::{
    check, read_case, read_case_as_is, run_case, select, Author, Begin, Description, Event,
    EventKind, Fixture, FixtureError, Outcome, Printed, Step, Verdict, Version,
};
use serde_json::{Map, Value};

/// A case folder of its own, under the temporary folder: `profile/name`, its `expect.toml` and a
/// manifest.
fn case_dir(expect: &str) -> PathBuf {
    let dir = dereth_plugin_conformance::socket::fresh_dir("plugin-conformance-test-case")
        .expect("a folder of its own")
        .join("core")
        .join("probe");
    std::fs::create_dir_all(&dir).expect("the case's folder");
    std::fs::write(dir.join("expect.toml"), expect).expect("expect.toml");
    std::fs::write(
        dir.join("plugin.toml"),
        "id = \"test.probe\"\nname = \"Probe\"\nversion = \"0.1.0\"\napi = \"0.4\"\n",
    )
    .expect("plugin.toml");
    dir
}

fn remove(dir: &Path) {
    let top = dir.parent().and_then(Path::parent).expect("its own folder");
    let _ = std::fs::remove_dir_all(top);
}

const SCRIPTED: &str = r#"says = "A probe."
[case]
profile = "core"
since = "0.4"
game = "dereth"
needs = ["input.say", "server.teleport", "world.scripted", "world.scripted.motions"]
[scenario]
world = "scripted"
seconds = 3
motions = true
[[object]]
id = 0x80000010
name = "Thing"
[[step]]
after = 1
teleport = [42.0, 33.0]
[[step]]
after = 0.5
say = "/probe"
[expect]
status = "running"
console = ["probe\ttrue"]
"#;

/// A fixture that writes down what it was asked and answers `outcome`; it describes a host whose
/// fixture does everything, or only `needs` where given.
#[derive(Default)]
struct Recorder {
    calls: Vec<String>,
    outcome: Outcome,
    unsupported: Option<&'static str>,
    needs: Option<&'static [&'static str]>,
}

/// A host that claims Core at `api`, offers `capabilities` and whose fixture does `needs`.
fn host(api: &str, capabilities: &[&str], needs: &[&str]) -> Description {
    Description {
        host: "test-host".to_owned(),
        version: "1".to_owned(),
        api: Version::parse(api).expect("a version"),
        game: "dereth".to_owned(),
        profiles: vec!["core".to_owned()],
        capabilities: capabilities.iter().map(|c| (*c).to_owned()).collect(),
        extensions: [("x-test.probe".to_owned(), 2)].into_iter().collect(),
        needs: needs.iter().map(|n| (*n).to_owned()).collect(),
        clock: dereth_plugin_conformance::Clock::Virtual,
    }
}

impl Fixture for Recorder {
    fn describe(&mut self) -> Result<Description, FixtureError> {
        self.calls.push("describe".to_owned());
        Ok(host("0.13", &["core"], self.needs.unwrap_or(&["*"])))
    }

    fn begin(&mut self, b: &Begin<'_>) -> Result<(), FixtureError> {
        self.calls
            .push(format!("begin {} {}", b.case, b.budget.name()));
        Ok(())
    }
    fn load(&mut self, package: &Path) -> Result<String, FixtureError> {
        self.calls.push(format!(
            "load {}",
            package.file_name().unwrap_or_default().to_string_lossy()
        ));
        Ok("test.probe".to_owned())
    }
    fn scripted_world(&mut self, world: &Map<String, Value>) -> Result<(), FixtureError> {
        let mut keys: Vec<&String> = world.keys().collect();
        keys.sort();
        self.calls.push(format!(
            "world {} {keys:?}",
            world["character"].as_str().unwrap_or_default()
        ));
        Ok(())
    }
    fn live_world(&mut self, ground: f64) -> Result<(), FixtureError> {
        self.calls.push(format!("live {ground}"));
        Ok(())
    }
    fn pregame(
        &mut self,
        _: &Map<String, Value>,
        _: &Map<String, Value>,
    ) -> Result<(), FixtureError> {
        self.calls.push("pregame".to_owned());
        Ok(())
    }
    fn replay(&mut self, session: &str, _: Option<&str>) -> Result<(), FixtureError> {
        self.calls.push(format!("replay {session}"));
        Ok(())
    }
    fn advance(&mut self, to: f64) -> Result<(), FixtureError> {
        self.calls.push(format!("advance {to}"));
        Ok(())
    }
    fn input(&mut self, step: &Step) -> Result<(), FixtureError> {
        if self.unsupported == Some("input") {
            return Err(FixtureError::Unsupported(format!("input.{}", step.kind)));
        }
        self.calls.push(format!(
            "input {} {}",
            step.kind,
            Value::Object(step.args.clone())
        ));
        Ok(())
    }
    fn server(&mut self, step: &Step) -> Result<(), FixtureError> {
        if self.unsupported == Some("server") {
            return Err(FixtureError::Failed("the server fell over".to_owned()));
        }
        self.calls.push(format!(
            "server {} {}",
            step.kind,
            Value::Object(step.args.clone())
        ));
        Ok(())
    }
    fn collect(&mut self, plugin: &str) -> Result<Outcome, FixtureError> {
        self.calls.push(format!("collect {plugin}"));
        Ok(self.outcome.clone())
    }
    fn end(&mut self) {
        self.calls.push("end".to_owned());
    }
}

fn passing() -> Outcome {
    Outcome {
        status: "running".to_owned(),
        console: vec!["probe\ttrue".to_owned()],
        ..Outcome::default()
    }
}

#[test]
fn a_case_reaches_the_fixture_in_order_its_steps_in_time_order() {
    let dir = case_dir(SCRIPTED);
    let case = read_case(&dir).expect("a sound case");
    let mut f = Recorder {
        outcome: passing(),
        ..Recorder::default()
    };
    let run = run_case(&mut f, &case);
    remove(&dir);
    assert_eq!(run.verdict, Verdict::Pass);
    assert_eq!(
        f.calls,
        [
            "begin core/probe unhurried",
            "load probe",
            r#"world Tester ["character", "motions", "object"]"#,
            "advance 0.5",
            r#"input say {"say":"/probe"}"#,
            "advance 1",
            r#"server teleport {"teleport":[42.0,33.0]}"#,
            "advance 3",
            "collect test.probe",
            "end",
        ]
    );
}

const LOADED_LATE: &str = r#"says = "A probe loaded once in the world."
[case]
profile = "core"
since = "0.4"
game = "dereth"
needs = ["host.also", "input.load", "world.scripted"]
[scenario]
world = "scripted"
seconds = 3
[host]
also = ["helper"]
[[step]]
after = 2
load = "test.probe"
[expect]
status = "running"
"#;

/// A case's own plugin that a `load` step names, beside a host's other plugin.
fn loaded_late_dir(expect: &str) -> PathBuf {
    let dir = case_dir(expect);
    let helper = dir.join("helper");
    std::fs::create_dir_all(&helper).expect("the helper's folder");
    std::fs::write(
        helper.join("plugin.toml"),
        "id = \"test.helper\"\nname = \"Helper\"\nversion = \"0.1.0\"\napi = \"0.4\"\n",
    )
    .expect("plugin.toml");
    dir
}

#[test]
fn a_plugin_a_load_step_names_is_loaded_at_that_step_and_not_before_the_world() {
    let dir = loaded_late_dir(LOADED_LATE);
    let case = read_case(&dir).expect("a sound case");
    let mut f = Recorder {
        outcome: Outcome {
            status: "running".to_owned(),
            ..Outcome::default()
        },
        ..Recorder::default()
    };
    let run = run_case(&mut f, &case);
    remove(&dir);
    assert_eq!(run.verdict, Verdict::Pass);
    assert_eq!(
        f.calls,
        [
            "begin core/probe unhurried",
            "load helper",
            r#"world Tester ["character"]"#,
            "advance 2",
            "load probe",
            "advance 3",
            "collect test.probe",
            "end",
        ]
    );
}

#[test]
fn a_load_step_naming_no_plugin_of_the_case_or_one_already_loaded_is_unsound() {
    for (step, why) in [
        ("load = \"test.nobody\"", "\"test.nobody\""),
        (
            "load = \"test.probe\"\n[[step]]\nafter = 2.5\nload = \"test.probe\"",
            "a second time",
        ),
    ] {
        let dir = loaded_late_dir(&LOADED_LATE.replace("load = \"test.probe\"", step));
        let case = read_case_as_is(&dir).expect("readable");
        let problems = case.problems();
        remove(&dir);
        assert!(problems.iter().any(|p| p.contains(why)), "{problems:?}");
    }
}

#[test]
fn a_step_the_fixture_lacks_skips_the_case_and_a_failure_is_an_error() {
    let dir = case_dir(SCRIPTED);
    let case = read_case(&dir).expect("a sound case");
    let mut lacks = Recorder {
        unsupported: Some("input"),
        ..Recorder::default()
    };
    let skipped = run_case(&mut lacks, &case);
    let mut fails = Recorder {
        unsupported: Some("server"),
        ..Recorder::default()
    };
    let failed = run_case(&mut fails, &case);
    remove(&dir);
    assert_eq!(skipped.verdict, Verdict::Lacks("input.say".to_owned()));
    assert_eq!(lacks.calls.last().map(String::as_str), Some("end"));
    assert_eq!(
        failed.verdict,
        Verdict::Error("the server fell over".to_owned())
    );
}

#[test]
fn a_header_that_misses_a_need_and_an_expectation_nobody_reads_are_unsound() {
    let missing = SCRIPTED.replace("\"server.teleport\", ", "");
    let dir = case_dir(&missing);
    let case = read_case_as_is(&dir).expect("readable");
    let unsound = read_case(&dir).is_err();
    remove(&dir);
    assert!(unsound);
    assert!(
        case.problems()
            .iter()
            .any(|p| p.contains("needs") && p.contains("server.teleport")),
        "{:?}",
        case.problems()
    );
    let stray = case_dir(&SCRIPTED.replace("[expect]\n", "[expect]\nprintd = [\"x\"]\n"));
    let problems = read_case_as_is(&stray).expect("readable").problems();
    let headless = case_dir(&SCRIPTED.replace("[case]\n", "[nocase]\n"));
    let no_header = read_case_as_is(&headless).expect("readable").problems();
    remove(&stray);
    remove(&headless);
    assert!(
        problems.iter().any(|p| p.contains("printd")),
        "{problems:?}"
    );
    assert!(
        no_header.iter().any(|p| p == "it has no [case] header"),
        "{no_header:?}"
    );
}

const EXPECTS_ALL: &str = r#"says = "Every expectation."
[case]
profile = "core"
since = "0.4"
game = "dereth"
needs = ["outcome.moves", "outcome.overlays"]
[expect]
status = "running"
console = ["c"]
printed = ["by the plugin"]
printed_naming = [["host", "words"]]
events = ["loaded test.probe", "fault test.probe main.lua:2: always", "suspended test.probe faults"]
hidden = ["h"]
sent = ["appraise 0x80000011"]
moves = ["face 90"]
bar = ["test.probe\trunning\topen"]
copied = ["copy"]
keys = ["captured Ctrl+F5"]
played = ["game 0x0A000001 0.5"]
overlays = "world a\n"
ui = "window w\n"
layout = "window w 0 0\n"
immediate = "screen 800 600\n"
place = [42.3, 33.9]
"#;

fn everything() -> Outcome {
    let line = |s: &str| vec![s.to_owned()];
    Outcome {
        status: "running".to_owned(),
        console: line("c"),
        printed: vec![
            Printed {
                by: Author::Host,
                text: "the host's own words, in order".to_owned(),
            },
            Printed {
                by: Author::Plugin("test.probe".to_owned()),
                text: "by the plugin".to_owned(),
            },
        ],
        events: vec![
            Event::new(EventKind::Loaded, "test.probe"),
            Event::with(EventKind::Fault, "test.probe", "main.lua:2: always"),
            Event::with(EventKind::Suspended, "test.probe", "faults"),
        ],
        hidden: line("h"),
        sent: line("appraise 0x80000011"),
        moves: line("face 90"),
        bar: line("test.probe\trunning\topen"),
        copied: line("copy"),
        keys: line("captured Ctrl+F5"),
        played: line("game 0x0A000001 0.5"),
        overlays: "world a".to_owned(),
        ui: "window w".to_owned(),
        layout: "window w 0 0".to_owned(),
        immediate: "screen 800 600".to_owned(),
        place: Some((42.304, 33.896)),
    }
}

#[test]
fn every_expectation_holds_when_the_outcome_matches_and_each_change_fails_its_own_key() {
    type Change = fn(&mut Outcome);
    let dir = case_dir(EXPECTS_ALL);
    let case = read_case(&dir).expect("a sound case");
    remove(&dir);
    assert_eq!(check(&case, &everything()), Vec::<String>::new());
    let changes: &[(&str, Change)] = &[
        ("status", |o| o.status = "faulted".to_owned()),
        ("console", |o| o.console.push("more".to_owned())),
        ("printed", |o| {
            o.printed[1].by = Author::Host;
        }),
        ("printed_naming", |o| {
            o.printed[0].text = "words, then host".to_owned();
        }),
        ("events", |o| {
            o.events[1].detail = Some("main.lua:3: always".to_owned());
        }),
        ("events", |o| o.events[0].kind = EventKind::Reloaded),
        ("hidden", |o| o.hidden.clear()),
        ("sent", |o| o.sent[0].push('2')),
        ("moves", |o| o.moves[0] = "face 91".to_owned()),
        ("bar", |o| o.bar[0] = "test.probe\tpaused\topen".to_owned()),
        ("copied", |o| o.copied.push("again".to_owned())),
        ("keys", |o| o.keys.clear()),
        ("played", |o| o.played[0] = "game 0x0A000001 1".to_owned()),
        ("overlays", |o| o.overlays = "world b".to_owned()),
        ("ui", |o| o.ui = "window v".to_owned()),
        ("layout", |o| o.layout = "window w 1 0".to_owned()),
        ("immediate", |o| o.immediate = "screen 640 480".to_owned()),
        ("place", |o| o.place = Some((42.32, 33.9))),
        ("place", |o| o.place = None),
    ];
    for (key, change) in changes {
        let mut out = everything();
        change(&mut out);
        let diffs = check(&case, &out);
        assert!(
            diffs.len() == 1 && diffs[0].starts_with(&format!("{key}:")),
            "a change to {key}: {diffs:?}"
        );
    }
}

#[test]
fn an_event_reads_as_its_kind_its_plugin_and_its_detail() {
    assert_eq!(
        Event::with(EventKind::HotkeyUnclaimed, "test.x", "/nothere").to_string(),
        "hotkey_unclaimed test.x /nothere"
    );
    assert_eq!(
        Event::new(EventKind::StoppedOverBudget, "test.x").to_string(),
        "stopped_over_budget test.x"
    );
    for k in EventKind::ALL {
        assert_eq!(EventKind::parse(k.name()), Some(*k));
    }
}

#[test]
fn a_case_is_skipped_for_a_newer_api_a_need_the_fixture_lacks_or_a_capability_not_offered() {
    let dir = case_dir(SCRIPTED);
    std::fs::write(
        dir.join("plugin.toml"),
        "id = \"test.probe\"\nname = \"Probe\"\nversion = \"0.1.0\"\napi = \"0.4\"\n\
         [capabilities]\nrequired = [\"nav.path\", \"x-test.probe@2\"]\n",
    )
    .expect("plugin.toml");
    let case = read_case(&dir).expect("a sound case");
    let all = ["world.*", "input.*", "server.*"];
    let full = ["core", "nav.path"];
    let verdicts = [
        select(&case, &host("0.13", &full, &all)),
        select(&case, &host("0.3", &full, &all)),
        select(&case, &host("0.13", &full, &["world.*", "input.*"])),
        select(&case, &host("0.13", &["core"], &all)),
    ];
    std::fs::write(
        dir.join("expect.toml"),
        SCRIPTED.replace("status = \"running\"", "status = \"absent\""),
    )
    .expect("expect.toml");
    let refusal = select(
        &read_case(&dir).expect("a sound case"),
        &host("0.13", &["core"], &all),
    );
    remove(&dir);
    assert_eq!(
        verdicts,
        [
            None,
            Some(Verdict::Skip("newer than the host: since 0.4".to_owned())),
            Some(Verdict::Lacks("server.teleport".to_owned())),
            Some(Verdict::Skip("not offered: nav.path".to_owned())),
        ]
    );
    assert_eq!(refusal, None, "a case about the refusal itself runs");
}

#[test]
fn a_case_needing_a_capability_not_offered_is_not_offered_before_what_the_fixture_lacks() {
    let dir = case_dir(SCRIPTED);
    std::fs::write(
        dir.join("plugin.toml"),
        "id = \"test.probe\"\nname = \"Probe\"\nversion = \"0.1.0\"\napi = \"0.4\"\n\
         [capabilities]\nrequired = [\"nav.path\"]\n",
    )
    .expect("plugin.toml");
    // A host that neither offers the capability nor has a scripted server to take the teleport.
    let bare = host("0.13", &["core"], &["world.*", "input.*"]);
    let plain = select(&read_case(&dir).expect("a sound case"), &bare);
    // A case about the refusal itself, and one setting its host up itself, are let past the
    // capability, and only then held to what the fixture can do.
    std::fs::write(
        dir.join("expect.toml"),
        SCRIPTED.replace("status = \"running\"", "status = \"absent\""),
    )
    .expect("expect.toml");
    let refusal = read_case(&dir).expect("a sound case");
    std::fs::write(
        dir.join("expect.toml"),
        SCRIPTED
            .replace(
                "needs = [\"input.say\"",
                "needs = [\"host.audio\", \"input.say\"",
            )
            .replace("[scenario]", "[host]\naudio = false\n[scenario]"),
    )
    .expect("expect.toml");
    let hosted = read_case(&dir).expect("a sound case");
    remove(&dir);
    let all = ["world.*", "input.*", "server.*", "host.*"];
    assert_eq!(
        plain,
        Some(Verdict::Skip("not offered: nav.path".to_owned()))
    );
    assert_eq!(
        [&refusal, &hosted].map(|c| select(c, &bare)),
        [
            Some(Verdict::Lacks("server.teleport".to_owned())),
            Some(Verdict::Lacks("host.audio".to_owned())),
        ]
    );
    assert_eq!(
        [&refusal, &hosted].map(|c| select(c, &host("0.13", &["core"], &all))),
        [None, None],
        "the refusal and a case setting its host up run where the fixture can do what they need"
    );
}

#[test]
fn only_a_host_key_setting_up_what_the_host_offers_lets_a_case_past_a_capability_not_offered() {
    let dir = case_dir(SCRIPTED);
    std::fs::write(
        dir.join("plugin.toml"),
        "id = \"test.probe\"\nname = \"Probe\"\nversion = \"0.1.0\"\napi = \"0.4\"\n\
         [capabilities]\nrequired = [\"nav.path\"]\n",
    )
    .expect("plugin.toml");
    let with_host = |key: &str, line: &str| {
        std::fs::write(
            dir.join("expect.toml"),
            SCRIPTED
                .replace(
                    "needs = [\"input.say\"",
                    &format!("needs = [\"host.{key}\", \"input.say\""),
                )
                .replace("[scenario]", &format!("[host]\n{line}\n[scenario]")),
        )
        .expect("expect.toml");
        read_case(&dir).expect("a sound case")
    };
    // A store's quota sets up nothing the host offers; a host without sound does.
    let quota = with_host("store_quota", "store_quota = 64");
    let silent = with_host("audio", "audio = false");
    let all = ["world.*", "input.*", "server.*", "host.*"];
    // The plugin's manifest is read as the case is chosen, so its folder stays until then.
    let verdicts = [&quota, &silent].map(|c| select(c, &host("0.13", &["core"], &all)));
    remove(&dir);
    assert_eq!(
        verdicts,
        [
            Some(Verdict::Skip("not offered: nav.path".to_owned())),
            None
        ]
    );
}

#[test]
fn an_outcome_and_a_description_cross_the_socket_unchanged() {
    use dereth_plugin_conformance::json::{
        description_json, description_of, from_wire, outcome_json, outcome_of, to_wire,
    };
    // As the connection carries them: JSON, through the plugin interface's values.
    let crossed = |v: Value| from_wire(&to_wire(&v));
    assert_eq!(
        outcome_of(&crossed(outcome_json(&everything()))).ok(),
        Some(everything())
    );
    assert_eq!(
        outcome_of(&outcome_json(&Outcome::default())).ok(),
        Some(Outcome::default())
    );
    let d = host("0.13", &["core", "nav.path"], &["input.*"]);
    assert_eq!(description_of(&crossed(description_json(&d))).ok(), Some(d));
}

/// A file of its own, not there yet, in a folder of its own under the temporary folder.
fn scratch_file(tag: &str) -> PathBuf {
    dereth_plugin_conformance::socket::fresh_dir("plugin-conformance-test-scratch")
        .expect("a folder of its own")
        .join(tag)
}

/// Wait for `file` to be there: a guard against a hang, never what decides the test.
fn wait_for(file: &Path) {
    let started = std::time::Instant::now();
    while !file.exists() {
        assert!(
            started.elapsed().as_secs() < 30,
            "{} never came",
            file.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A host started for conformance, serving `fixture` on a thread of its own: it writes its
/// endpoint file at `file`, serves the first runner that connects, and answers what the fixture
/// was asked.
fn host_on_a_thread(
    file: &Path,
    mut fixture: Recorder,
) -> std::thread::JoinHandle<Result<Vec<String>, String>> {
    let file = file.to_path_buf();
    std::thread::spawn(move || {
        let point = dereth_plugin_process::AttachPoint::open_for_conformance("test-host", &file)?;
        let mut link = point.accept_fixture(std::time::Duration::from_secs(120))?;
        dereth_plugin_conformance::socket::serve(&mut fixture, &mut link)?;
        Ok(fixture.calls)
    })
}

#[test]
fn a_fixture_over_the_socket_is_asked_what_one_in_process_is_and_answers_the_same() {
    use dereth_plugin_conformance::socket::SocketFixture;
    let dir = case_dir(SCRIPTED);
    let case = read_case(&dir).expect("a sound case");
    let mut local = Recorder {
        outcome: everything(),
        ..Recorder::default()
    };
    let here = run_case(&mut local, &case);
    let file = scratch_file("endpoint");
    let server = host_on_a_thread(
        &file,
        Recorder {
            outcome: everything(),
            ..Recorder::default()
        },
    );
    wait_for(&file);
    let mut socket = SocketFixture::attach(&file).expect("attached");
    let described = socket.describe().expect("described");
    let there = run_case(&mut socket, &case);
    drop(socket);
    let calls = server.join().expect("the host").expect("served");
    remove(&dir);
    assert_eq!(described, host("0.13", &["core"], &["*"]));
    assert_eq!(there.verdict, here.verdict);
    assert_eq!(there.outcome, here.outcome);
    // The package is written to a folder of the host's own, named its way.
    let named = |calls: &[String]| -> Vec<String> {
        calls
            .iter()
            .filter(|c| *c != "describe")
            .map(|c| {
                if c.starts_with("load ") {
                    "load".to_owned()
                } else {
                    c.clone()
                }
            })
            .collect()
    };
    assert_eq!(named(&calls), named(&local.calls));
    let _ = std::fs::remove_dir_all(file.parent().expect("its folder"));
}

#[test]
fn a_runner_that_does_not_prove_the_token_is_never_welcomed() {
    use dereth_plugin_conformance::socket::SocketFixture;
    let file = scratch_file("endpoint");
    let server = host_on_a_thread(&file, Recorder::default());
    wait_for(&file);
    let text: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("the file")).expect("JSON");
    let endpoint = text["endpoint"].as_str().expect("an endpoint");
    let wrong = dereth_plugin_process::fixture::Runner::connect(endpoint, &"0".repeat(64));
    assert!(wrong.is_err(), "a wrong token is closed with nothing said");
    let right = SocketFixture::attach(&file);
    assert!(right.is_ok(), "{right:?}");
    drop(right);
    server.join().expect("the host").expect("served");
    let _ = std::fs::remove_dir_all(file.parent().expect("its folder"));
}

/// A one-case suite (`core/probe`) run on the recording fixture, and its report.
fn ran_suite(outcome: Outcome) -> (PathBuf, dereth_plugin_conformance::Report) {
    let dir = case_dir(SCRIPTED);
    let suite = dir
        .parent()
        .and_then(Path::parent)
        .expect("the suite")
        .to_path_buf();
    let mut f = Recorder {
        outcome,
        ..Recorder::default()
    };
    let report = dereth_plugin_conformance::run_suite(
        &mut f,
        &suite,
        &dereth_plugin_conformance::Options::default(),
    )
    .expect("run");
    (dir, report)
}

/// The report as it is published and read back.
fn published(report: &dereth_plugin_conformance::Report) -> dereth_plugin_conformance::Report {
    dereth_plugin_conformance::Report::from_json(&report.json()).expect("a report")
}

#[test]
fn a_report_checks_against_the_suite_it_ran_and_not_once_a_case_file_changes() {
    let (dir, report) = ran_suite(passing());
    let suite = dir
        .parent()
        .and_then(Path::parent)
        .expect("the suite")
        .to_path_buf();
    let back = published(&report);
    let clean = back.problems(&suite);
    let mut lied = report.json();
    lied["profiles"][0]["passed"] = serde_json::json!(0);
    let lied = dereth_plugin_conformance::Report::from_json(&lied)
        .expect("a report")
        .problems(&suite);
    let mut moved = report.json();
    moved["cases"][0]["world"] = serde_json::json!("live");
    let moved = dereth_plugin_conformance::Report::from_json(&moved)
        .expect("a report")
        .problems(&suite);
    std::fs::write(dir.join("main.lua"), "-- changed\n").expect("a changed file");
    let changed = back.problems(&suite);
    remove(&dir);
    assert_eq!(clean, Vec::<String>::new());
    assert!(
        changed
            .iter()
            .any(|p| p.starts_with("the suite's files are not the ones run")),
        "{changed:?}"
    );
    assert!(
        lied.iter().any(|p| p.contains("counts and verdict")),
        "{lied:?}"
    );
    assert!(
        moved.iter().any(|p| p.contains("run in Some(\"live\")")),
        "{moved:?}"
    );
}

#[test]
fn a_hosts_claims_are_backed_only_by_a_run_that_passes_each_profile_they_name() {
    let claims = |extra: &str| {
        dereth_plugin_conformance::Claims::parse(&format!(
            "host = \"test-host\"\napi = \"0.13\"\nprofiles = [\"core\"]\n{extra}"
        ))
        .expect("claims")
    };
    let (dir, passed) = ran_suite(passing());
    let (dir2, failed) = ran_suite(Outcome::default());
    remove(&dir);
    remove(&dir2);
    let passed = published(&passed);
    assert_eq!(claims("").problems(&passed), Vec::<String>::new());
    let failing = claims("").problems(&published(&failed));
    assert!(
        failing
            .iter()
            .any(|p| p == "core: claimed, but its verdict is fails"),
        "{failing:?}"
    );
    let stale =
        claims("[[skip]]\ncase = \"core/probe\"\nreason = \"not offered: x\"\n").problems(&passed);
    assert!(
        stale
            .iter()
            .any(|p| p.contains("claimed skipped, but the run did not skip it")),
        "{stale:?}"
    );
    let other = dereth_plugin_conformance::Claims::parse(
        "host = \"test-host\"\napi = \"0.13\"\nprofiles = [\"core\", \"ui\"]\n",
    )
    .expect("claims")
    .problems(&passed);
    assert!(
        other
            .iter()
            .any(|p| p == "ui: claimed, but no such profile was run"),
        "{other:?}"
    );
}

const ANY: &str = r#"says = "A probe in any world."
[case]
profile = "core"
since = "0.4"
game = "dereth"
needs = ["input.say", "outcome.moves", "world.any"]
[scenario]
world = "any"
seconds = 3
ground = 50
[[step]]
after = 0.5
say = "/probe"
[expect]
status = "running"
console = ["probe\ttrue"]
moves = []
"#;

#[test]
fn a_case_in_any_world_runs_in_the_scripted_world_where_the_host_has_one_and_a_live_one_where_not()
{
    use dereth_plugin_conformance::{run_case_in, world_of, AnyWorld};
    let dir = case_dir(ANY);
    let case = read_case(&dir).expect("a sound case");
    let calls = |any| {
        let mut f = Recorder {
            outcome: passing(),
            ..Recorder::default()
        };
        let verdict = run_case_in(&mut f, &case, any).verdict;
        (verdict, f.calls[2].clone())
    };
    let scripted = calls(AnyWorld::Scripted);
    let live = calls(AnyWorld::Live);
    let on = |world: &str| host("0.13", &["core"], &[world, "input.*", "outcome.*"]);
    let chosen = (
        world_of(&case, &on("world.scripted")),
        world_of(&case, &on("world.live")),
        world_of(&case, &on("world.*")),
    );
    let neither = select(&case, &on("world.pregame"));
    let unrecorded = select(&case, &host("0.13", &["core"], &["world.live", "input.*"]));
    remove(&dir);
    assert_eq!(
        scripted,
        (Verdict::Pass, r#"world Tester ["character"]"#.to_owned())
    );
    assert_eq!(live, (Verdict::Pass, "live 50".to_owned()));
    assert_eq!(chosen, (Some("scripted"), Some("live"), Some("scripted")));
    assert_eq!(neither, Some(Verdict::Lacks("world.any".to_owned())));
    assert_eq!(unrecorded, Some(Verdict::Lacks("outcome.moves".to_owned())));
}

#[test]
fn a_case_in_any_world_leaning_on_the_scripted_world_is_unsound_unless_a_number_is_said_no_place() {
    let problems = |expect: &str, lua: &str| -> Vec<String> {
        let dir = case_dir(expect);
        std::fs::write(dir.join("main.lua"), lua).expect("main.lua");
        let got = match read_case_as_is(&dir) {
            Ok(c) => c.problems(),
            Err(e) => vec![e.to_string()],
        };
        remove(&dir);
        got
    };
    let relative =
        "local me = game.player.position\nnav.move_to({ ns = me.ns, ew = me.ew + 0.02 })\n";
    assert_eq!(problems(ANY, relative), Vec::<String>::new());
    let placed = problems(ANY, "nav.move_to({ ns = 42.2, ew = me.ew })\n");
    assert_eq!(placed.len(), 1, "{placed:?}");
    assert!(placed[0].contains("main.lua:1 names 42.2"), "{placed:?}");
    assert_eq!(
        problems(ANY, "local within = { r = 20.5 } -- not a place\n"),
        Vec::<String>::new()
    );
    let server = ANY
        .replace(
            "[expect]",
            "[[step]]\nafter = 1\nteleport = [42.0, 33.0]\n[expect]",
        )
        .replace("\"input.say\", ", "\"input.say\", \"server.teleport\", ");
    let server = problems(&server, relative);
    assert!(
        server
            .iter()
            .any(|p| p.contains("no server takes a step (teleport)")),
        "{server:?}"
    );
    let place = problems(
        &ANY.replace("moves = []", "moves = []\nplace = [42.2, 33.8]"),
        relative,
    );
    assert!(
        place.iter().any(|p| p.contains("cannot expect a place")),
        "{place:?}"
    );
    let overlay = ANY
        .replace(
            "moves = []",
            "moves = []\noverlays = \"\"\"ring x #1 at=42.20N 33.80E\n\"\"\"",
        )
        .replace(
            "\"outcome.moves\"",
            "\"outcome.moves\", \"outcome.overlays\"",
        );
    let overlay = problems(&overlay, relative);
    assert!(
        overlay.iter().any(|p| p.contains("an overlay at a place")),
        "{overlay:?}"
    );
    let walled = problems(
        &ANY.replace("[[step]]", "[[wall]]\nfrom = [0, 0]\nto = [1, 1]\n[[step]]"),
        relative,
    );
    assert!(
        walled.iter().any(|p| p.contains("no \"wall\"")),
        "{walled:?}"
    );
}

#[test]
fn a_hosts_clock_crosses_the_socket_and_heads_its_report() {
    use dereth_plugin_conformance::json::{description_json, description_of};
    use dereth_plugin_conformance::Clock;
    let mut d = host("0.13", &["core"], &["*"]);
    d.clock = Clock::Real;
    let mut unsaid = description_json(&d);
    unsaid.as_object_mut().expect("an object").remove("clock");
    let mut sundial = description_json(&d);
    sundial["clock"] = Value::from("sundial");
    assert_eq!(description_of(&description_json(&d)).ok(), Some(d.clone()));
    assert_eq!(
        description_of(&unsaid).map(|d| d.clock).ok(),
        Some(Clock::Virtual)
    );
    assert!(description_of(&sundial).is_err());
    let (dir, mut report) = ran_suite(passing());
    remove(&dir);
    report.host = d;
    let summary = report.summary();
    assert!(
        summary
            .lines()
            .next()
            .is_some_and(|l| l.contains("real clock")),
        "{summary}"
    );
}

#[test]
fn a_counted_place_or_portal_reaches_the_fixture_as_that_many_named_and_spaced_by_its_step() {
    let expect = r#"says = "A probe."
[case]
profile = "core"
since = "0.4"
game = "dereth"
needs = ["world.scripted", "world.scripted.place", "world.scripted.portal"]
[scenario]
world = "scripted"
seconds = 1
[[place]]
kind = "npc"
name = "Person"
at = [42.2, 33.81]
step = [0, 0.02]
count = 3
[[place]]
kind = "vendor"
name = "Shop"
at = [42.0, 33.0]
[[portal]]
name = "Gate"
at = [42.21, 33.8]
step = [0.01, 0]
count = 2
to = [40.0, 30.0]
[expect]
status = "running"
"#;
    let dir = case_dir(expect);
    let case = read_case(&dir);
    let bad = |was: &str, e: &str| {
        let d = case_dir(&expect.replace(was, e));
        let c = read_case(&d).err().map(|e| e.to_string());
        remove(&d);
        c
    };
    let (no_count, no_step) = (bad("count = 3", "count = 0"), bad("step = [0, 0.02]\n", ""));
    remove(&dir);
    let case = case.expect("a sound case");
    let dereth_plugin_conformance::Scenario::Scripted { world, .. } = &case.scenario else {
        panic!("a scripted world");
    };
    let entries = |t: &str| -> Vec<(String, Value)> {
        world[t]
            .as_array()
            .expect("a table")
            .iter()
            .map(|e| {
                (
                    e["name"].as_str().expect("a name").to_owned(),
                    e["at"].clone(),
                )
            })
            .collect()
    };
    let at = |ns: f64, ew: f64| Value::from(vec![ns, ew]);
    assert_eq!(
        entries("place"),
        [
            ("Person 1".to_owned(), at(42.2, 33.81)),
            ("Person 2".to_owned(), at(42.2, 33.83)),
            ("Person 3".to_owned(), at(42.2, 33.85)),
            ("Shop".to_owned(), at(42.0, 33.0)),
        ]
    );
    assert_eq!(
        entries("portal"),
        [
            ("Gate 1".to_owned(), at(42.21, 33.8)),
            ("Gate 2".to_owned(), at(42.22, 33.8)),
        ]
    );
    let gate = &world["portal"][1];
    assert_eq!(gate["to"], at(40.0, 30.0), "the rest of it alike");
    assert!(gate.get("count").is_none() && gate.get("step").is_none());
    assert!(no_count.is_some_and(|m| m.contains("count")));
    assert!(no_step.is_some_and(|m| m.contains("has a step")));
}

#[test]
fn a_claimed_profile_whose_cases_the_run_leaves_out_is_not_run_rather_than_passing() {
    let dir = case_dir(SCRIPTED);
    let suite = dir
        .parent()
        .and_then(Path::parent)
        .expect("the suite")
        .to_path_buf();
    let options = dereth_plugin_conformance::Options {
        cases: vec!["ui/*".to_owned()],
        ..dereth_plugin_conformance::Options::default()
    };
    let report = dereth_plugin_conformance::run_suite(&mut Recorder::default(), &suite, &options)
        .expect("run");
    let problems = published(&report).problems(&suite);
    remove(&dir);
    let core = report
        .profiles
        .iter()
        .find(|p| p.profile == "core")
        .expect("core");
    assert_eq!(
        core.verdict,
        dereth_plugin_conformance::ProfileVerdict::NotRun
    );
    assert!(report.cases.is_empty());
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn claims_naming_what_the_fixture_lacks_back_a_profile_left_incomplete_for_it_alone() {
    let dir = case_dir(SCRIPTED);
    let suite = dir
        .parent()
        .and_then(Path::parent)
        .expect("the suite")
        .to_path_buf();
    // A fixture with no scripted world: the probe is left out for it, and Core is incomplete.
    let mut f = Recorder {
        needs: Some(&["input.*", "server.*"]),
        ..Recorder::default()
    };
    let report = dereth_plugin_conformance::run_suite(
        &mut f,
        &suite,
        &dereth_plugin_conformance::Options::default(),
    )
    .expect("run");
    remove(&dir);
    let claims = |lacks: &str| {
        dereth_plugin_conformance::Claims::parse(&format!(
            "host = \"test-host\"\napi = \"0.13\"\nprofiles = [\"core\"]\nlacks = [{lacks}]\n"
        ))
        .expect("claims")
    };
    let said = claims("\"world.scripted\"");
    let unsaid = claims("");
    let more = claims("\"world.scripted\", \"world.pregame\"");
    assert_eq!(
        report.profiles[0].verdict,
        dereth_plugin_conformance::ProfileVerdict::Incomplete
    );
    assert!(
        !report.passes(),
        "incomplete still fails a run with no claims"
    );
    assert_eq!(said.problems(&report), Vec::<String>::new());
    assert!(said.run_passes(&report));
    assert!(
        unsaid
            .problems(&report)
            .iter()
            .any(|p| p.contains("left out for world.scripted")),
        "{:?}",
        unsaid.problems(&report)
    );
    assert!(!unsaid.run_passes(&report));
    assert!(
        more.problems(&report)
            .iter()
            .any(|p| p.starts_with("world.pregame: claimed lacking")),
        "{:?}",
        more.problems(&report)
    );
}

#[test]
fn a_case_about_a_capabilitys_refusal_is_skipped_on_a_host_that_offers_it() {
    let refused = SCRIPTED.replace("status = \"running\"", "status = \"absent\"");
    let dir = case_dir(&refused);
    std::fs::write(
        dir.join("plugin.toml"),
        "id = \"test.probe\"\nname = \"Probe\"\nversion = \"0.1.0\"\napi = \"0.4\"\n\
         [capabilities]\nrequired = [\"retail_ui\"]\n",
    )
    .expect("plugin.toml");
    let case = read_case(&dir).expect("a sound case");
    // A host without it plays the case: its refusal is what the case checks.
    let lacking = select(&case, &host("0.13", &["core"], &["*"]));
    let offering = select(&case, &host("0.13", &["core", "retail_ui"], &["*"]));
    remove(&dir);
    assert_eq!(lacking, None);
    assert_eq!(
        offering,
        Some(Verdict::Skip(
            "offered: retail_ui, whose lack the case is about".to_owned()
        ))
    );
}
