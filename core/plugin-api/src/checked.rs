//! An engine for tests: the events a host delivers and the answers its operations give, held to
//! the shapes the plugin API's schema declares for the game, each fault kept for
//! [`assert_shapes`].

use std::collections::BTreeMap;

use crate::engine::{CallError, HostCalls, Limits, ScriptEngine, ScriptError, ScriptInstance};
use crate::{schema, Event, Game, Manifest, Start, Value};

thread_local! {
    /// What [`Checked`] found wrong with the events delivered and the results answered since the
    /// last [`assert_shapes`].
    static SHAPE_FAULTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Fail the test when an event a run delivered, or a result an operation answered, since the last
/// check is not the shape the schema declares: each fault names the event or the operation, and
/// the field.
///
/// # Panics
/// Panics with the faults.
pub fn assert_shapes() {
    let mut faults = SHAPE_FAULTS.with_borrow_mut(std::mem::take);
    faults.sort();
    faults.dedup();
    assert!(
        faults.is_empty(),
        "events the host delivered or results it answered are not the shapes the plugin API's schema declares:\n{}",
        faults.join("\n")
    );
}

/// An engine whose plugins' every event is held to the shape its game's schema declares for it
/// ([`schema::events::check`]) before it is delivered, and every answer of an operation whose
/// result the schema declares to that ([`schema::results::check`])
/// before the plugin has it; what is wrong waits for [`assert_shapes`].
#[derive(Debug)]
pub struct Checked {
    game: Game,
    engine: Box<dyn ScriptEngine>,
}

impl Checked {
    /// `engine`, its plugins held to `game`'s schema.
    #[must_use]
    pub fn new(game: Game, engine: Box<dyn ScriptEngine>) -> Self {
        Self { game, engine }
    }
}

impl ScriptEngine for Checked {
    fn name(&self) -> &'static str {
        self.engine.name()
    }

    fn handles(&self, entry: &str) -> bool {
        self.engine.handles(entry)
    }

    fn handles_package(&self, manifest: &Manifest) -> bool {
        self.engine.handles_package(manifest)
    }

    fn instantiate(&self, limits: Limits) -> Result<Box<dyn ScriptInstance>, ScriptError> {
        self.engine.instantiate(limits).map(|vm| {
            Box::new(CheckedVm {
                game: self.game,
                vm,
            }) as Box<dyn ScriptInstance>
        })
    }

    fn declined(&self, manifest: &Manifest, origin: &str, why: &str) {
        self.engine.declined(manifest, origin, why);
    }

    fn joins_late(&self) -> bool {
        self.engine.joins_late()
    }
}

/// A [`Checked`] engine's VM.
#[derive(Debug)]
struct CheckedVm {
    game: Game,
    vm: Box<dyn ScriptInstance>,
}

impl ScriptInstance for CheckedVm {
    fn package(&mut self, manifest: &Manifest, origin: &str, files: &BTreeMap<String, Vec<u8>>) {
        self.vm.package(manifest, origin, files);
    }

    fn start(&mut self) -> Result<Start, ScriptError> {
        self.vm.start()
    }

    fn load(
        &mut self,
        host: &mut dyn HostCalls,
        name: &str,
        source: &str,
    ) -> Result<(), ScriptError> {
        self.vm.load(
            &mut CheckedHost {
                game: self.game,
                host,
            },
            name,
            source,
        )
    }

    fn load_bytes(
        &mut self,
        host: &mut dyn HostCalls,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), ScriptError> {
        self.vm.load_bytes(
            &mut CheckedHost {
                game: self.game,
                host,
            },
            name,
            bytes,
        )
    }

    fn deliver(&mut self, host: &mut dyn HostCalls, event: &Event) -> Result<Value, ScriptError> {
        let faults = schema::events::check(self.game, event);
        if !faults.is_empty() {
            SHAPE_FAULTS.with_borrow_mut(|f| f.extend(faults));
        }
        self.vm.deliver(
            &mut CheckedHost {
                game: self.game,
                host,
            },
            event,
        )
    }

    fn memory_used(&self) -> usize {
        self.vm.memory_used()
    }

    fn holds_frames(&self) -> bool {
        self.vm.holds_frames()
    }

    fn queues_events(&self) -> bool {
        self.vm.queues_events()
    }

    fn wants_service(&self) -> bool {
        self.vm.wants_service()
    }

    fn service(&mut self, host: &mut dyn HostCalls) -> Result<(), ScriptError> {
        self.vm.service(&mut CheckedHost {
            game: self.game,
            host,
        })
    }

    fn suspended(&mut self, why: &str) {
        self.vm.suspended(why);
    }
}

/// The host as a [`Checked`] engine's VM reaches it: an answer whose shape the schema declares is
/// held to it on its way to the plugin.
struct CheckedHost<'a> {
    game: Game,
    host: &'a mut dyn HostCalls,
}

impl HostCalls for CheckedHost<'_> {
    fn call(&mut self, op: &str, args: &[Value]) -> Result<Value, CallError> {
        let answer = self.host.call(op, args);
        if let Ok(v) = &answer {
            let faults = schema::results::check(self.game, op, v);
            if !faults.is_empty() {
                SHAPE_FAULTS.with_borrow_mut(|f| f.extend(faults));
            }
        }
        answer
    }

    fn console(&mut self, line: &str) {
        self.host.console(line);
    }

    fn note(&mut self, line: &str) {
        self.host.note(line);
    }

    fn output(&mut self, line: &str) {
        self.host.output(line);
    }

    fn module_source(&mut self, name: &str) -> Option<String> {
        self.host.module_source(name)
    }

    fn snapshot(&mut self) -> Option<Vec<Vec<u8>>> {
        self.host.snapshot()
    }
}
