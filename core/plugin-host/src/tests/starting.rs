//! Plugins that run as programs of their own: one starts as it is enabled, with nothing asked, and
//! one whose program takes frames to start shows as starting.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use dereth_plugin_api::engine::{
    HostCalls, Limits, ScriptEngine, ScriptError, ScriptErrorKind, ScriptInstance, Start,
};
use dereth_plugin_api::{Event, Manifest, Value};
use dereth_plugin_lua::LuauEngine;

use super::{Harness, Shared};
use crate::{HostConfig, Package, PluginHost, StaticSource};

/// How each plugin's start goes, by id: each answer in turn, then ready.
type Plans = Rc<RefCell<BTreeMap<String, VecDeque<Result<Start, String>>>>>;

/// An engine for packages that run as programs of their own, which starts none: each instance's
/// start goes as its plan says.
#[derive(Debug, Clone, Default)]
struct Programs {
    plans: Plans,
}

impl ScriptEngine for Programs {
    fn name(&self) -> &'static str {
        "programs"
    }

    fn handles_package(&self, manifest: &Manifest) -> bool {
        manifest.process.is_some()
    }

    fn instantiate(&self, _limits: Limits) -> Result<Box<dyn ScriptInstance>, ScriptError> {
        Ok(Box::new(Program {
            plans: self.plans.clone(),
            id: String::new(),
        }))
    }
}

#[derive(Debug)]
struct Program {
    plans: Plans,
    id: String,
}

impl ScriptInstance for Program {
    fn package(&mut self, manifest: &Manifest, _origin: &str, _files: &BTreeMap<String, Vec<u8>>) {
        self.id = manifest.id.to_string();
    }

    fn start(&mut self) -> Result<Start, ScriptError> {
        let next = self
            .plans
            .borrow_mut()
            .get_mut(&self.id)
            .and_then(VecDeque::pop_front);
        match next {
            None | Some(Ok(Start::Ready)) => Ok(Start::Ready),
            Some(Ok(Start::Starting)) => Ok(Start::Starting),
            Some(Err(why)) => Err(ScriptError::new(ScriptErrorKind::Runtime, why)),
        }
    }

    fn load(
        &mut self,
        _host: &mut dyn HostCalls,
        _name: &str,
        _src: &str,
    ) -> Result<(), ScriptError> {
        Ok(())
    }

    fn deliver(&mut self, _host: &mut dyn HostCalls, _event: &Event) -> Result<Value, ScriptError> {
        Ok(Value::Nil)
    }

    fn memory_used(&self) -> usize {
        0
    }
}

/// A package that runs as a program, `version` its files.
fn program(id: &str, version: &str) -> Package {
    let mut p = super::package(id, version, "[process]\ncommand = [\"run\"]\n");
    p.origin = format!("/plugins/{id}");
    p
}

/// A harness whose host runs packages as programs with `engine`, finding `found`, over `storage`.
fn programs(found: Vec<Package>, storage: Shared, engine: &Programs) -> Harness {
    let config = HostConfig::new("dereth-test", vec![dereth_plugin_api::HostCapability::Core]);
    let mut host = PluginHost::new(
        config,
        Box::new(LuauEngine::dereth()),
        Box::new(StaticSource::default()),
        Box::new(storage.clone()),
    )
    .with_engine(Box::new(engine.clone()))
    .with_found(Box::new(StaticSource { packages: found }));
    host.load_all();
    Harness {
        host,
        view: super::View::default(),
        world: dereth_client_model::World::new(),
        table: dereth_client_model::cmd::CommandInterp::new(),
        time: 0.0,
        printed: Vec::new(),
        hidden: Vec::new(),
        verbs: Vec::new(),
        storage,
        places: None,
        map: None,
        camera: Vec::new(),
        light: None,
        light_floor: 0,
        requests: Vec::new(),
    }
}

/// Plugin `id`'s state, or `none` where it is not loaded.
fn status(h: &Harness, id: &str) -> String {
    h.host
        .plugins()
        .into_iter()
        .find(|p| p.id == id)
        .map_or_else(|| "none".to_owned(), |p| p.status)
}

/// The panel's row for plugin `id`, as its dump shows it.
fn panel_says(h: &mut Harness, word: &str) -> bool {
    h.host.show_panel();
    h.frame();
    super::panel_dump(h).contains(word)
}

/// A package that runs as a program starts as it is enabled, with nothing asked of the player; one
/// whose program takes frames to start shows as starting meanwhile, the frames going on, and runs
/// once it has; one that never starts is stopped with the reason, told plainly.
/// Behaviour: plugins.remote.a-plugin-whose-program-is-starting-shows-as-starting-and-a-failure-is-told
#[test]
fn a_plugin_whose_program_is_starting_shows_as_starting_and_a_failure_is_told() {
    let storage = Shared::default();
    let engine = Programs::default();
    engine.plans.borrow_mut().insert(
        "test.slow".into(),
        std::iter::repeat_n(Ok(Start::Starting), 6).collect(),
    );
    engine.plans.borrow_mut().insert(
        "test.never".into(),
        [
            Ok(Start::Starting),
            Err("its program did not connect within 10 seconds".into()),
        ]
        .into(),
    );
    let mut h = programs(
        vec![program("test.slow", "v1"), program("test.never", "v1")],
        storage,
        &engine,
    );
    h.frame();
    for id in ["test.slow", "test.never"] {
        h.host.set_ticked(id, true).expect("found");
        h.frame();
        assert!(h.host.question().is_none(), "nothing is asked");
    }
    assert_eq!(status(&h, "test.slow"), "none");
    assert!(panel_says(&mut h, "starting"), "{}", super::panel_dump(&h));
    for _ in 0..8 {
        h.frame();
    }
    assert_eq!(status(&h, "test.slow"), "running");
    assert!(h
        .printed_text()
        .iter()
        .any(|l| l.ends_with("Test test.slow started.")));
    assert_eq!(status(&h, "test.never"), "faulted");
    let never = h
        .host
        .plugins()
        .into_iter()
        .find(|p| p.id == "test.never")
        .expect("listed");
    assert_eq!(
        never.reason.as_deref(),
        Some("its program did not connect within 10 seconds")
    );
    assert!(h.printed_text().iter().any(|l| l.ends_with(
        "Test test.never failed to start: its program did not connect within 10 seconds"
    )));
}

/// An engine whose plugins may join part-way through a session, as a program's mirror plugin may.
#[derive(Debug, Clone, Default)]
struct JoinsLate(Programs);

impl ScriptEngine for JoinsLate {
    fn name(&self) -> &'static str {
        "joins-late"
    }

    fn handles_package(&self, manifest: &Manifest) -> bool {
        self.0.handles_package(manifest)
    }

    fn instantiate(&self, limits: Limits) -> Result<Box<dyn ScriptInstance>, ScriptError> {
        self.0.instantiate(limits)
    }

    fn joins_late(&self) -> bool {
        true
    }
}

/// Behaviour: plugins.remote.a-host-whose-plugins-may-join-late-reads-the-message-stream-with-none-listening
#[test]
fn a_host_whose_plugins_may_join_late_reads_the_message_stream_with_none_listening() {
    let host = |late: bool| {
        let config = HostConfig::new(
            "dereth-test",
            vec![
                dereth_plugin_api::HostCapability::Core,
                dereth_plugin_api::HostCapability::Messages,
            ],
        );
        let host = PluginHost::new(
            config,
            Box::new(LuauEngine::dereth()),
            Box::new(StaticSource::default()),
            Box::new(Shared::default()),
        );
        if late {
            host.with_engine(Box::new(JoinsLate::default()))
        } else {
            host
        }
    };
    assert!(
        !host(false).wants_messages(),
        "no plugin listens and none joins late: the client keeps no copy of the stream"
    );
    assert!(
        host(true).wants_messages(),
        "a plugin may join late: the stream is read from the start, for the state so far it is sent"
    );
}

/// The lines each plugin's program writes, by id, the test's to give.
type Writes = Rc<RefCell<BTreeMap<String, Vec<String>>>>;

/// An engine whose plugins' programs write what the test gives them, read every frame.
#[derive(Debug, Clone, Default)]
struct Writing {
    writes: Writes,
}

impl ScriptEngine for Writing {
    fn name(&self) -> &'static str {
        "writing"
    }

    fn handles_package(&self, manifest: &Manifest) -> bool {
        manifest.process.is_some()
    }

    fn instantiate(&self, _limits: Limits) -> Result<Box<dyn ScriptInstance>, ScriptError> {
        Ok(Box::new(Writer {
            writes: self.writes.clone(),
            id: String::new(),
        }))
    }
}

#[derive(Debug)]
struct Writer {
    writes: Writes,
    id: String,
}

impl ScriptInstance for Writer {
    fn package(&mut self, manifest: &Manifest, _origin: &str, _files: &BTreeMap<String, Vec<u8>>) {
        self.id = manifest.id.to_string();
    }

    fn load(
        &mut self,
        _host: &mut dyn HostCalls,
        _name: &str,
        _src: &str,
    ) -> Result<(), ScriptError> {
        Ok(())
    }

    fn deliver(&mut self, _host: &mut dyn HostCalls, _event: &Event) -> Result<Value, ScriptError> {
        Ok(Value::Nil)
    }

    fn memory_used(&self) -> usize {
        0
    }

    fn wants_service(&self) -> bool {
        true
    }

    fn service(&mut self, host: &mut dyn HostCalls) -> Result<(), ScriptError> {
        let lines = self
            .writes
            .borrow_mut()
            .get_mut(&self.id)
            .map(std::mem::take)
            .unwrap_or_default();
        for line in lines {
            host.output(&line);
        }
        Ok(())
    }
}

/// The plugins' data folders, shared with the test.
#[derive(Debug, Clone, Default)]
struct Folders(Rc<RefCell<crate::storage::MemoryFiles>>);

impl crate::storage::PluginFiles for Folders {
    fn list(&mut self, plugin: &str) -> Vec<String> {
        self.0.borrow_mut().list(plugin)
    }

    fn read(&mut self, plugin: &str, path: &str) -> Option<Vec<u8>> {
        self.0.borrow_mut().read(plugin, path)
    }

    fn write(&mut self, plugin: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.0.borrow_mut().write(plugin, path, bytes)
    }
}

/// What a program writes goes to the plugin's record and to `program.log` in its data folder,
/// begun afresh when it loads; never to the chat, unless the host prints it (a headless one).
/// Behaviour: plugins.remote.a-programs-output-reaches-its-console-each-frame-and-what-waits-is-capped
#[test]
fn a_programs_output_goes_to_its_log_and_not_the_chat() {
    for prints in [false, true] {
        let engine = Writing::default();
        let folders = Folders::default();
        let mut config =
            HostConfig::new("dereth-test", vec![dereth_plugin_api::HostCapability::Core]);
        config.print_program_output = prints;
        let mut host = PluginHost::new(
            config,
            Box::new(LuauEngine::dereth()),
            Box::new(StaticSource::default()),
            Box::new(Shared::default()),
        )
        .with_engine(Box::new(engine.clone()))
        .with_found(Box::new(StaticSource {
            packages: vec![program("test.sidecar", "v1")],
        }))
        .with_files(Box::new(folders.clone()));
        host.load_all();
        let mut h = programs(Vec::new(), Shared::default(), &Programs::default());
        h.host = host;
        h.frame();
        h.host.set_ticked("test.sidecar", true).expect("found");
        h.frame();
        assert_eq!(status(&h, "test.sidecar"), "running");
        assert!(
            h.host.needs_frames() && h.host.serves_a_program(),
            "what a program asks is found by serving it"
        );
        let said = |h: &Harness, line: &str| h.printed_text().iter().any(|l| l.ends_with(line));
        engine.writes.borrow_mut().insert(
            "test.sidecar".into(),
            vec!["sidecar: ready".into(), "sidecar: 3 plugins".into()],
        );
        h.frame();
        assert_eq!(said(&h, "sidecar: ready"), prints, "{:?}", h.printed_text());
        assert!(h
            .console("test.sidecar")
            .ends_with(&["sidecar: ready".to_owned(), "sidecar: 3 plugins".to_owned()]));
        let log = |f: &Folders| {
            f.0.borrow()
                .files
                .get(&(
                    "test.sidecar".to_owned(),
                    crate::slot::PROGRAM_LOG.to_owned(),
                ))
                .map(|b| String::from_utf8_lossy(b).into_owned())
        };
        assert_eq!(
            log(&folders).as_deref(),
            Some("sidecar: ready\nsidecar: 3 plugins\n")
        );
        // Loaded again, the program's log begins afresh.
        h.host.reload("test.sidecar", None, crate::Why::Reload);
        h.frame();
        engine
            .writes
            .borrow_mut()
            .insert("test.sidecar".into(), vec!["sidecar: again".into()]);
        h.frame();
        assert_eq!(log(&folders).as_deref(), Some("sidecar: again\n"));
    }
}
