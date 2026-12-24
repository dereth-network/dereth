//! The engine against a recording host: the bindings reach the host with the right operations, and
//! the sandbox, the budget and the memory cap hold. Every VM here reads a test clock, never the
//! machine's: an outcome does not depend on how fast or loaded the machine is.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use dereth_plugin_api::{
    CallError, Event, HostCalls, Limits, ScriptErrorKind, ScriptInstance, Value, VmClock,
};

use super::{Bindings, LuauEngine, LuauInstance, BASE, DERETH};

/// A ticking clock's step: each interrupt of a VM is ten microseconds of its work.
const TICK: Duration = Duration::from_micros(10);

/// How long the recorder takes answering for object 0xDEAD.
const STALLED: Duration = Duration::from_millis(10);

/// How long the recorder takes answering for object 0xBEEF.
const A_MILLISECOND: Duration = Duration::from_millis(1);

/// A clock that moves on only by `tick` at each reading (a VM reads it once an interrupt, so that
/// is its work) and as far as the host says it took ([`TestClock::advance`]). The default stands
/// still.
#[derive(Debug, Default)]
struct TestClock {
    now: Cell<Duration>,
    tick: Duration,
}

impl TestClock {
    fn ticking() -> Rc<Self> {
        Rc::new(Self {
            now: Cell::default(),
            tick: TICK,
        })
    }

    fn advance(&self, by: Duration) {
        self.now.set(self.now.get() + by);
    }
}

impl VmClock for TestClock {
    fn now(&self) -> Duration {
        let t = self.now.get() + self.tick;
        self.now.set(t);
        t
    }
}

/// A host that answers the few operations the tests need and records every call.
#[derive(Default)]
struct Recorder {
    calls: Vec<(String, Vec<Value>)>,
    console: Vec<String>,
    modules: BTreeMap<String, String>,
    store: BTreeMap<String, Value>,
    next_timer: i64,
    /// The clock of the VMs it answers.
    clock: Rc<TestClock>,
    /// The player's items, by id: each one's name and stack size.
    items: BTreeMap<i64, (&'static str, Option<i64>)>,
    /// The capabilities it says it offers.
    offers: Vec<&'static str>,
}

impl HostCalls for Recorder {
    fn call(&mut self, op: &str, args: &[Value]) -> Result<Value, CallError> {
        self.calls.push((op.to_owned(), args.to_vec()));
        match op {
            "task.timer" | "task.soon" => {
                self.next_timer += 1;
                Ok(Value::Int(self.next_timer))
            }
            "store.set" => {
                let key = args
                    .get(1)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                self.store
                    .insert(key, args.get(2).cloned().unwrap_or_default());
                Ok(Value::Nil)
            }
            "store.get" => Ok(self
                .store
                .get(args.get(1).and_then(Value::as_str).unwrap_or_default())
                .cloned()
                .unwrap_or_default()),
            "time.clock" => Ok(Value::Num(12.5)),
            // A landblock still being read.
            "data.landblock" => Err(CallError::Pending),
            "host.has" => Ok(Value::Bool(
                args.first()
                    .and_then(Value::as_str)
                    .is_some_and(|c| self.offers.contains(&c)),
            )),
            "act.request" if !self.offers.is_empty() => {
                self.next_timer += 1;
                Ok(Value::Int(self.next_timer))
            }
            // Object 0xDEAD: the thread set aside for a while, as the system may do in the middle
            // of an entry.
            "object.exists" if args.first().and_then(Value::as_i64) == Some(0xDEAD) => {
                self.clock.advance(STALLED);
                Ok(Value::Bool(false))
            }
            "object.exists" if args.first().and_then(Value::as_i64) == Some(0xBEEF) => {
                self.clock.advance(A_MILLISECOND);
                Ok(Value::Bool(false))
            }
            "player.get" if args.first().and_then(Value::as_str) == Some("name") => {
                Ok(Value::from("Tester"))
            }
            "inventory.items" => Ok(Value::List(
                self.items.keys().map(|&id| Value::Int(id)).collect(),
            )),
            "object.get" => {
                let item = args.first().and_then(Value::as_i64);
                let item = item.and_then(|id| self.items.get(&id));
                Ok(match (item, args.get(1).and_then(Value::as_str)) {
                    (Some((name, _)), Some("name")) => Value::from(*name),
                    (Some((_, Some(stack))), Some("stack")) => Value::Int(*stack),
                    (Some(_), Some("spells")) => Value::List(vec![Value::Int(2)]),
                    _ => Value::Nil,
                })
            }
            "commands.add" => Err(CallError::Failed(
                "commands.add is not available here".into(),
            )),
            _ => Ok(Value::Nil),
        }
    }

    fn console(&mut self, line: &str) {
        self.console.push(line.to_owned());
    }

    fn module_source(&mut self, name: &str) -> Option<String> {
        self.modules.get(name).cloned()
    }
}

impl Recorder {
    /// A host whose VMs' clock ticks: an endless loop runs out of its budget.
    fn ticking() -> Self {
        Self {
            clock: TestClock::ticking(),
            ..Self::default()
        }
    }

    fn ops(&self) -> Vec<&str> {
        self.calls.iter().map(|(op, _)| op.as_str()).collect()
    }
}

/// A VM with a budget of `call_budget_ms` an entry, reading `host`'s clock.
fn vm_of(host: &Recorder, call_budget_ms: f64) -> Box<dyn ScriptInstance> {
    let limits = Limits {
        memory_bytes: 8 << 20,
        call_budget_ms,
        // Stopped at the budget itself, so the cases about the stop run in a budget's time.
        stop_ms: 0.0,
        profile: false,
    };
    Box::new(LuauInstance::with_clock(DERETH, limits, host.clock.clone()).expect("vm"))
}

/// A VM on a clock of its own that stands still: no entry runs out of its budget.
fn vm() -> Box<dyn ScriptInstance> {
    vm_of(&Recorder::default(), 50.0)
}

#[test]
fn a_handler_registered_with_on_hears_its_event_with_the_argument_table() {
    let mut host = Recorder::default();
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        r#"on("chat.line", function(e) print("heard", e.text, e.window) end)"#,
    )
    .expect("load");
    assert_eq!(host.ops(), ["events.subscribe"]);
    vm.deliver(
        &mut host,
        &Event::new(
            "chat.line",
            Value::map().with("text", "hello").with("window", 1_i64),
        ),
    )
    .expect("deliver");
    assert_eq!(host.console, ["heard\thello\t1"]);
}

#[test]
fn a_failing_handler_is_reported_with_its_place_and_the_others_still_run() {
    let mut host = Recorder::default();
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        "on('x', function() error('first') end)\non('x', function() print('second ran') end)",
    )
    .expect("load");
    let err = vm
        .deliver(&mut host, &Event::new("x", Value::map()))
        .expect_err("fails");
    assert_eq!(err.kind, ScriptErrorKind::Runtime);
    assert!(
        err.message.contains("main.lua:1") && err.message.contains("first"),
        "{}",
        err.message
    );
    assert_eq!(host.console, ["second ran"]);
}

#[test]
fn an_endless_loop_is_stopped_by_the_budget_and_the_vm_keeps_working() {
    let mut host = Recorder::ticking();
    let mut vm = vm_of(&host, 50.0);
    let err = vm
        .load(
            &mut host,
            "main.lua",
            "local n = 0\nwhile true do n = n + 1 end",
        )
        .expect_err("stopped");
    assert_eq!(err.kind, ScriptErrorKind::Budget);
    // Stopped at the load's deadline (its budgets, 1.25 s), not a stall's allowance past it.
    let deadline = Duration::from_secs_f64(50.0 * super::LOAD_BUDGETS / 1000.0);
    let stopped = host.clock.now.get();
    assert!(
        (deadline..deadline + super::STALL).contains(&stopped),
        "stopped at {stopped:?}"
    );
    // The overrun names where the script was, so its author can find the long work.
    assert!(err.message.contains("main.lua:2"), "{}", err.message);
    // A handler that swallows the error inside its own pcall is still stopped.
    vm.load(
        &mut host,
        "again.lua",
        "on('spin', function() while true do pcall(function() while true do end end) end end)",
    )
    .expect("load");
    let err = vm
        .deliver(&mut host, &Event::new("spin", Value::map()))
        .expect_err("stopped");
    assert_eq!(err.kind, ScriptErrorKind::Budget);
    vm.load(&mut host, "after.lua", "print('still here')")
        .expect("usable");
    assert_eq!(host.console, ["still here"]);
}

/// Behaviour: none (a unit check of the budget's message; lua.md's budgets say what an overrun
/// names).
#[test]
fn an_overrun_names_only_the_plugins_own_lines_and_none_of_the_hosts() {
    let mut host = Recorder::ticking();
    let mut vm = vm_of(&host, 50.0);
    // The handler is called by the host's own bindings: their frames stand under the plugin's two.
    vm.load(
        &mut host,
        "main.lua",
        "local function spin()\n\twhile true do end\nend\non('spin', function() spin() end)",
    )
    .expect("load");
    let err = vm
        .deliver(&mut host, &Event::new("spin", Value::map()))
        .expect_err("stopped");
    assert_eq!(err.kind, ScriptErrorKind::Budget);
    let at = err
        .message
        .split_once(" (at ")
        .map(|(_, at)| at.trim_end_matches(')'))
        .unwrap_or_else(|| panic!("no place: {}", err.message));
    let frames: Vec<&str> = at.split(" < ").collect();
    assert_eq!(frames.len(), 2, "{at}");
    assert!(frames[0].starts_with("main.lua:2"), "{at}");
    assert!(frames[1].starts_with("main.lua:4"), "{at}");
}

/// Behaviour: none (a unit check of the budget's measure; `core/budget` pins the budget's
/// behaviour).
#[test]
fn time_the_host_spends_answering_is_the_plugins() {
    let mut host = Recorder::default();
    let mut vm = vm_of(&host, 2.0);
    // The recorder takes 10 ms to answer for object 0xDEAD, and the plugin's own work takes no
    // time. A few such calls are past the load's deadline (its budgets, 50 ms) by more than any
    // stall (20 ms): the entry is stopped after the sixth, seventh or eighth, not run on for fifty.
    let err = vm
        .load(
            &mut host,
            "slow.lua",
            "local n = 0 for i = 1, 50 do n = n + 1 local _ = game.world:get(0xDEAD) end print('done', n)",
        )
        .expect_err("over its budget");
    assert_eq!(err.kind, ScriptErrorKind::Budget);
    assert!(host.console.is_empty());
    let slow = host
        .calls
        .iter()
        .filter(|(op, _)| op == "object.exists")
        .count();
    assert!((6..=8).contains(&slow), "{slow} slow calls answered");
}

/// Behaviour: none (a unit check of the budget's grace; `core/budget` pins the budget's
/// behaviour).
#[test]
fn an_overrun_a_task_catches_is_noted_by_it_and_still_counted() {
    let mut host = Recorder::ticking();
    let mut vm = vm_of(&host, 50.0);
    let err = vm
        .load(
            &mut host,
            "main.lua",
            "task.spawn(function()\n\
             local ok, why = pcall(function() while true do end end)\n\
             print('caught', ok, string.find(tostring(why), 'time budget') ~= nil)\n\
             end)",
        )
        .expect_err("still an overrun");
    assert_eq!(err.kind, ScriptErrorKind::Budget);
    assert_eq!(host.console, ["caught\tfalse\ttrue"]);
}

/// Behaviour: none (a unit check of the budget's measure; `core/budget` pins the budget's
/// behaviour).
#[test]
fn a_short_entry_the_system_stalls_is_not_over_its_budget() {
    let mut host = Recorder::default();
    let mut vm = vm_of(&host, 2.0);
    vm.load(
        &mut host,
        "stalled.lua",
        "on('stall', function() local n = 0 for i = 1, 100 do n = n + i end local _ = game.world:get(0xDEAD) print('done', n) end)",
    )
    .expect("load");
    // Ten milliseconds pass inside a short entry: well past its 2 ms budget, and still not an
    // overrun, because the entry did almost no work.
    vm.deliver(&mut host, &Event::new("stall", Value::map()))
        .expect("a stalled short entry completes");
    assert_eq!(host.console, ["done\t5050"]);
}

/// Behaviour: none (a long scheduling pause in the dispatcher must preserve the action's waiter).
#[test]
fn a_stall_before_dispatch_preserves_the_completion_and_still_spends_the_budget() {
    #[derive(Debug, Default)]
    struct Paused {
        reads_left: Cell<usize>,
        now: Cell<Duration>,
    }
    impl VmClock for Paused {
        fn now(&self) -> Duration {
            let left = self.reads_left.get();
            if left == 1 {
                self.now.set(self.now.get() + Duration::from_millis(149));
            }
            self.reads_left.set(left.saturating_sub(1));
            self.now.get()
        }
    }

    // Pause at the first few interrupts of a timer or action dispatch, before
    // the handler itself has done any work. Even the next entry can be paused.
    let clock = Rc::new(Paused::default());
    let mut host = Recorder {
        offers: vec!["session.logout"],
        ..Recorder::default()
    };
    let mut vm = LuauInstance::built(
        BASE,
        DERETH,
        Limits::default(),
        clock.clone(),
        Some(|| Some(Duration::ZERO)),
    )
    .expect("vm");
    vm.load(
        &mut host,
        "wait.lua",
        "task.spawn(function() print(await(session.logout()), task.budget_left()) end)
         on('tick', function() print('tick', task.budget_left()) end)",
    )
    .expect("load");
    clock.reads_left.set(5);
    vm.deliver(
        &mut host,
        &Event::new(
            "action.completed",
            Value::map().with("id", 1_i64).with("value", "resumed"),
        ),
    )
    .expect("deliver");
    clock.reads_left.set(5);
    vm.deliver(&mut host, &Event::new("tick", Value::map()))
        .expect("tick");
    vm.deliver(&mut host, &Event::new("tick", Value::map()))
        .expect("next tick");
    assert_eq!(
        host.console,
        [
            "resumed\t0",
            "action.completed: the game thread was off the CPU for 149.0 ms",
            "tick\t0",
            "tick: the game thread was off the CPU for 149.0 ms",
            "tick\t4",
        ]
    );
}

/// Behaviour: none (the hard stop still bounds elapsed work with a stalled or missing CPU clock).
#[test]
fn a_pause_only_moves_the_stop_once_and_never_discounts_a_blocking_host_call() {
    let hundred = Duration::from_millis(100);
    let later = Duration::from_millis(149);
    let budget = super::Budget {
        thread_clock: Some(|| Some(Duration::ZERO)),
        ..Default::default()
    };
    budget.sample(Duration::ZERO);
    assert!(!budget.exhausted(later, hundred, 5));
    let stop = budget.stop.get().unwrap();
    assert_eq!(stop, later + hundred);
    assert!(budget.exhausted(stop + TICK, stop, super::MIN_WORK));

    budget.sample(Duration::ZERO);
    budget.in_host.set(later);
    assert!(budget.exhausted(later, hundred, 5));
    let no_clock = super::Budget::default();
    no_clock.sample(Duration::ZERO);
    assert!(no_clock.exhausted(later, hundred, 5));
}

/// Behaviour: none (CPU work on both sides of a pause still counts toward the same stop).
#[test]
fn a_pause_never_grants_another_full_run_or_excuses_an_actual_overrun() {
    let budget = super::Budget {
        thread_clock: Some(|| Some(Duration::from_millis(200))),
        ..Default::default()
    };
    let stop = Duration::from_millis(100);
    let later = Duration::from_millis(155);
    // 80 ms of work and 75 ms of waiting. Only 20 ms of work remain.
    budget
        .sampled
        .set(Some((Duration::ZERO, Duration::from_millis(120))));
    assert!(!budget.exhausted(later, stop, super::MIN_WORK));
    let adjusted = budget.stop.get().unwrap();
    assert_eq!(adjusted, Duration::from_millis(175));
    assert!(budget.exhausted(adjusted + TICK, adjusted, super::MIN_WORK));
    // 105 ms of CPU time despite a 50 ms scheduling pause.
    budget
        .sampled
        .set(Some((Duration::ZERO, Duration::from_millis(95))));
    assert!(budget.exhausted(later, stop, super::MIN_WORK));
}

/// Behaviour: none (a unit check of the budget's measure: past the budget is not past the stop).
#[test]
fn an_entry_past_its_budget_runs_on_to_the_stop_and_a_runaway_one_is_stopped_there() {
    let mut host = Recorder::default();
    let limits = Limits {
        memory_bytes: 8 << 20,
        call_budget_ms: 4.0,
        ..Limits::default()
    };
    let mut vm = LuauInstance::with_clock(DERETH, limits, host.clock.clone()).expect("vm");
    // Each read of 0xDEAD costs ten milliseconds of the host's time, and each loop is work enough
    // to be past the least an overrun needs.
    vm.load(
        &mut host,
        "main.lua",
        "local function heavy(reads)\n\
           local n = 0\n\
           for r = 1, reads do\n\
             for i = 1, 400 do n = n + i end\n\
             local _ = game.world:get(0xDEAD)\n\
           end\n\
           print('done', reads, task.budget_left())\n\
         end\n\
         on('slow', function() heavy(5) end)\n\
         on('runaway', function() heavy(15) end)",
    )
    .expect("load");
    vm.deliver(&mut host, &Event::new("slow", Value::map()))
        .expect("fifty milliseconds is past the budget, short of the stop");
    assert_eq!(host.console, ["done\t5\t0"]);
    let err = vm
        .deliver(&mut host, &Event::new("runaway", Value::map()))
        .expect_err("a hundred and fifty milliseconds is past the stop");
    assert_eq!(err.kind, ScriptErrorKind::Budget);
    assert_eq!(host.console.len(), 1, "{:?}", host.console);
}

/// Behaviour: none (a unit check of the budget's measure; `core/budget-left` pins the call).
#[test]
fn a_plugin_reads_how_much_of_its_entrys_budget_is_left() {
    let mut host = Recorder::default();
    let mut vm = vm_of(&host, 4.0);
    // The clock moves only as the host answers: a millisecond for object 0xBEEF, ten for 0xDEAD.
    vm.load(
        &mut host,
        "main.lua",
        "local function left(what) print(string.format('%s %.3f', what, task.budget_left())) end\n\
         left('load')\n\
         on('look', function()\n\
           left('begins')\n\
           local _ = game.world:get(0xBEEF)\n\
           left('a millisecond on')\n\
           _ = game.world:get(0xDEAD)\n\
           left('past its deadline')\n\
         end)",
    )
    .expect("load");
    for _ in 0..2 {
        vm.deliver(&mut host, &Event::new("look", Value::map()))
            .expect("a short entry, though the host's answers took it past its deadline");
    }
    assert_eq!(
        host.console,
        [
            "load 100.000",
            "begins 4.000",
            "a millisecond on 3.000",
            "past its deadline 0.000",
            "begins 4.000",
            "a millisecond on 3.000",
            "past its deadline 0.000",
        ]
    );
}

#[test]
fn allocating_past_the_memory_cap_fails_as_out_of_memory() {
    let mut host = Recorder::default();
    let mut vm = vm();
    let err = vm
        .load(
            &mut host,
            "main.lua",
            "local t = {} for i = 1, 1e8 do t[i] = string.rep('x', 64) .. i end",
        )
        .expect_err("capped");
    assert_eq!(err.kind, ScriptErrorKind::Memory);
    vm.load(&mut host, "after.lua", "print(1 + 1)")
        .expect("usable");
}

#[test]
fn the_sandbox_keeps_libraries_read_only_and_plugins_apart() {
    let mut host = Recorder::default();
    let mut a = vm();
    let mut b = vm();
    assert!(a.load(&mut host, "a.lua", "string.upper = nil").is_err());
    assert!(a.load(&mut host, "a.lua", "game.player = 1").is_err());
    a.load(&mut host, "a.lua", "shared = 'from a'")
        .expect("own global");
    b.load(
        &mut host,
        "b.lua",
        "print(shared, loadstring, io, os.execute)",
    )
    .expect("load");
    assert_eq!(host.console, ["nil\tnil\tnil\tnil"]);
}

#[test]
fn require_loads_only_modules_from_the_plugins_own_package_once() {
    let mut host = Recorder::default();
    host.modules.insert(
        "lib.util".into(),
        "print('loading') return { twice = function(x) return x * 2 end }".into(),
    );
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        "local u = require('lib.util') local v = require('lib.util') print(u.twice(21), u == v)",
    )
    .expect("load");
    assert_eq!(host.console, ["loading", "42\ttrue"]);
    let err = vm
        .load(&mut host, "main.lua", "require('socket')")
        .expect_err("missing");
    assert!(
        err.message.contains("not in this plugin's package"),
        "{}",
        err.message
    );
}

#[test]
fn timers_run_their_function_and_wake_a_sleeping_task() {
    let mut host = Recorder::default();
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        "task.after(100, function() print('after') end)\n\
         task.spawn(function() print('before sleep') task.sleep(50) print('woke') end)",
    )
    .expect("load");
    assert_eq!(host.console, ["before sleep"]);
    // Timer 2 is the sleep; timer 1 the `after`.
    vm.deliver(
        &mut host,
        &Event::new("task.timer", Value::map().with("id", 2_i64)),
    )
    .expect("wake");
    vm.deliver(
        &mut host,
        &Event::new("task.timer", Value::map().with("id", 1_i64)),
    )
    .expect("after");
    vm.deliver(
        &mut host,
        &Event::new("task.timer", Value::map().with("id", 1_i64)),
    )
    .expect("once only");
    assert_eq!(host.console, ["before sleep", "woke", "after"]);
}

#[test]
fn values_cross_to_the_host_as_lists_and_maps_and_come_back() {
    let mut host = Recorder::default();
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        "store.character.log = { 'a', 'b', { n = 3, ok = true } }\n\
         local back = store.character.log\n\
         print(#back, back[3].n, back[3].ok, math.type == nil)",
    )
    .expect("load");
    assert_eq!(
        host.store.get("log"),
        Some(&Value::List(vec![
            Value::from("a"),
            Value::from("b"),
            Value::map().with("n", 3_i64).with("ok", true)
        ]))
    );
    assert_eq!(host.console, ["3\t3\ttrue\ttrue"]);
    assert!(vm
        .load(&mut host, "bad.lua", "store.character.f = print")
        .is_err());
}

/// The tables a value holds, itself included: each one a table of the plugin's copied into the
/// host, the copy's work that grows with a table a point.
fn tables_in(v: &Value) -> usize {
    match v {
        Value::List(l) => 1 + l.iter().map(tables_in).sum::<usize>(),
        Value::Map(m) => 1 + m.values().map(tables_in).sum::<usize>(),
        _ => 0,
    }
}

/// The tables and the numbers the arguments of each `overlay.add` the plugin made held.
fn overlay_adds(host: &Recorder) -> Vec<(usize, usize)> {
    fn numbers_in(v: &Value) -> usize {
        match v {
            Value::List(l) => l.iter().map(numbers_in).sum(),
            Value::Map(m) => m.values().map(numbers_in).sum(),
            Value::Int(_) | Value::Num(_) => 1,
            _ => 0,
        }
    }
    host.calls
        .iter()
        .filter(|(op, _)| op == "overlay.add")
        .map(|(_, args)| {
            (
                args.iter().map(tables_in).sum(),
                args.iter().map(numbers_in).sum(),
            )
        })
        .collect()
}

/// Behaviour: plugins.overlay.a-packed-point-list-reaches-the-host-as-its-lists-not-a-table-a-point
#[test]
fn a_packed_path_of_4096_points_reaches_the_host_as_a_few_lists_not_a_table_a_point() {
    let mut host = Recorder::default();
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        r#"
        local ns, ew, plain = {}, {}, {}
        for i = 1, 4096 do
            ns[i], ew[i] = 42 + i * 1e-5, 33.8
            plain[i] = { ns = ns[i], ew = ew[i] }
        end
        draw.path({ points = { ns = ns, ew = ew }, look = "ribbon" })
        markers.map:add({ points = { ns = ns, ew = ew }, line = true })
        draw.path({ points = plain, look = "ribbon" })
        "#,
    )
    .expect("load");
    let adds = overlay_adds(&host);
    assert_eq!(adds.len(), 3, "{:?}", host.ops());
    // The marker, its points and their two lists: four tables whatever the points, and the 8,192
    // numbers as they are.
    for (tables, numbers) in &adds[..2] {
        assert!(*tables <= 4, "{tables} tables for a packed path");
        assert!(*numbers >= 2 * 4096, "{numbers} numbers");
    }
    // The same path point by point is a table a point.
    assert!(adds[2].0 > 4096, "{} tables for a plain path", adds[2].0);
}

#[test]
fn game_reads_and_the_clock_come_from_the_host() {
    let mut host = Recorder::default();
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        "print(game.player.name) print(os.clock())",
    )
    .expect("load");
    assert_eq!(host.console, ["Tester", "12.5"]);
}

#[test]
fn a_host_call_that_fails_is_a_lua_error_with_its_reason() {
    let mut host = Recorder::default();
    let mut vm = vm();
    let err = vm
        .load(
            &mut host,
            "main.lua",
            "commands.add('x', 'help', function() end)",
        )
        .expect_err("refused");
    assert_eq!(err.kind, ScriptErrorKind::Runtime);
    assert!(
        err.message.contains("commands.add is not available here"),
        "{}",
        err.message
    );
}

#[test]
fn unload_hands_the_plugins_state_to_the_next_loads_reload_hook() {
    let mut host = Recorder::default();
    let mut old = vm();
    old.load(
        &mut host,
        "main.lua",
        "count = 41 function on_unload() return { count = count + 1 } end",
    )
    .expect("load");
    let state = old
        .deliver(&mut host, &Event::new("plugin.unload", Value::Nil))
        .expect("unload");
    assert_eq!(state, Value::map().with("count", 42_i64));
    let mut new = vm();
    new.load(
        &mut host,
        "main.lua",
        "function on_reload(s) print('resumed at', s.count) end",
    )
    .expect("load");
    new.deliver(&mut host, &Event::new("plugin.reload", state))
        .expect("reload");
    assert_eq!(host.console, ["resumed at\t42"]);
}

/// Behaviour: none (a tool for plugin authors: the profile's own bookkeeping).
#[test]
fn a_profile_counts_entries_host_calls_and_the_lines_that_ran() {
    let mut host = Recorder::ticking();
    let mut vm = LuauInstance::with_clock(
        DERETH,
        Limits {
            profile: true,
            call_budget_ms: 1000.0,
            ..Limits::default()
        },
        host.clock.clone(),
    )
    .expect("vm");
    vm.load(
        &mut host,
        "busy.lua",
        "local n = 0\nfor i = 1, 200000 do n = n + i % 7 end\nlocal _ = game.world:get(0xDEAD)\nprint(n)",
    )
    .expect("runs");
    let profile = vm.profile.as_ref().expect("profiling");
    let table = profile.table(web_time::Duration::from_secs(1), 0);
    assert!(table.contains("load"), "{table}");
    assert!(table.contains("object.exists"), "{table}");
    assert!(table.contains("busy.lua:2"), "{table}");
}

/// Behaviour: none (the profile summary includes spikes even outside the busiest rows).
#[test]
fn the_profile_reports_the_longest_entry_and_host_call_even_if_rare() {
    use web_time::Duration;
    let p = crate::profile::Profile::default();
    p.begin(Duration::ZERO);
    let d = Duration::from_millis(1);
    for i in 0..13 {
        for _ in 0..5 {
            p.host_call(&format!("common{i}"), d, d);
            p.end(&format!("frequent{i}"), d, 0, d);
        }
    }
    p.host_call("nav.walkable", d * 2, d * 2);
    p.end("task.timer", d * 3, 0, d * 3);
    let table = p.table(Duration::from_secs(1), 0);
    let summary = table.lines().next().unwrap();
    assert!(
        summary.contains("longest entry task.timer 3.00 ms"),
        "{table}"
    );
    assert!(
        summary.contains("longest host call nav.walkable 2.00 ms"),
        "{table}"
    );
    assert!(!table
        .lines()
        .skip(1)
        .any(|l| l.contains("task.timer") || l.contains("nav.walkable")));
}

/// Behaviour: none (a unit check of the bindings' cost: the game is the frame's for an entry).
#[test]
fn a_player_field_read_twice_in_an_entry_is_asked_of_the_host_once() {
    let mut host = Recorder::default();
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        "on('look', function() print(game.player.name, game.player.name, game.player.level, game.player.level) end)",
    )
    .expect("load");
    // Nothing of the game is read when the code is loaded: a path such as `game.player.name` is
    // read where it runs, each time (a compiler may otherwise read it once, at load, and keep it).
    assert!(
        host.calls.iter().all(|(op, _)| op != "player.get"),
        "{:?}",
        host.calls
    );
    vm.deliver(&mut host, &Event::new("look", Value::map()))
        .expect("delivered");
    vm.deliver(&mut host, &Event::new("look", Value::map()))
        .expect("delivered");
    let asked = |key: &str| {
        host.calls
            .iter()
            .filter(|(op, args)| {
                op == "player.get" && args.first().and_then(Value::as_str) == Some(key)
            })
            .count()
    };
    // Once an entry each: a field the host answers nil for is not asked again either.
    assert_eq!((asked("name"), asked("level")), (2, 2), "{:?}", host.calls);
    assert_eq!(
        host.console,
        ["Tester\tTester\tnil\tnil", "Tester\tTester\tnil\tnil"]
    );
}

/// Behaviour: none (a unit check of the bindings' cost: the game is the frame's for an entry).
#[test]
fn a_metas_item_counts_ask_the_host_for_the_inventory_and_each_items_name_once_an_entry() {
    let mut host = Recorder {
        items: BTreeMap::from([
            (0x101, ("Mana Stone", Some(2))),
            (0x102, ("Healing Kit", None)),
            (0x103, ("Mana Stone", Some(3))),
        ]),
        ..Recorder::default()
    };
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        r#"
        local meta = require("dereth.meta")
        local function say(what) return meta.lua(function() print(what) end) end
        local m = meta.new{ states = { Default = {
            { meta.item_count_ge("Mana Stone", 5), say("stones") },
            { meta.item_count_le("Healing Kit", 1), say("few kits") },
            { meta.expr("getinventorycountbyname[Mana Stone] >= 5"), say("stones by expression") },
        } } }
        on('look', function() m:check() print("checked") end)
        "#,
    )
    .expect("load");
    let asked = |host: &Recorder, op: &str, item: i64, field: Option<&str>| {
        host.calls
            .iter()
            .filter(|(o, args)| {
                o == op
                    && (op == "inventory.items"
                        || (args.first().and_then(Value::as_i64) == Some(item)
                            && args.get(1).and_then(Value::as_str) == field))
            })
            .count()
    };
    vm.deliver(&mut host, &Event::new("look", Value::map()))
        .expect("delivered");
    assert_eq!(
        host.console,
        ["stones", "few kits", "stones by expression", "checked"]
    );
    // A stone is spent and two kits arrive between the checks: the next entry reads them anew.
    host.items.insert(0x103, ("Mana Stone", Some(2)));
    host.items.insert(0x104, ("Healing Kit", Some(2)));
    vm.deliver(&mut host, &Event::new("look", Value::map()))
        .expect("delivered");
    assert_eq!(host.console[4..], ["checked"]);
    // Three conditions an entry, each counting the whole inventory: one list and one read of each
    // item's name an entry.
    assert_eq!(
        asked(&host, "inventory.items", 0, None),
        2,
        "{:?}",
        host.calls
    );
    for (item, entries) in [(0x101, 2), (0x102, 2), (0x103, 2), (0x104, 1)] {
        assert_eq!(
            asked(&host, "object.get", item, Some("name")),
            entries,
            "{item:#x}: {:?}",
            host.calls
        );
    }
}

/// Behaviour: none (a unit check of the bindings' cost: the game is the frame's for an entry).
#[test]
fn an_objects_field_read_twice_in_an_entry_is_asked_once_unless_it_is_a_table() {
    let mut host = Recorder {
        items: BTreeMap::from([(0x101, ("Mana Stone", Some(2)))]),
        ..Recorder::default()
    };
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        r#"
        on('look', function()
            local it = game.inventory.items()[1]
            local a, b = it.spells, it.spells
            table.insert(a, 99)
            print(it.name, it.name, rawequal(a, b), #b)
        end)
        "#,
    )
    .expect("load");
    vm.deliver(&mut host, &Event::new("look", Value::map()))
        .expect("delivered");
    // A table read again is a new one, untouched by what the plugin did to the first.
    assert_eq!(host.console, ["Mana Stone\tMana Stone\tfalse\t1"]);
    let asked = |field: &str| {
        host.calls
            .iter()
            .filter(|(op, args)| {
                op == "object.get" && args.get(1).and_then(Value::as_str) == Some(field)
            })
            .count()
    };
    assert_eq!((asked("name"), asked("spells")), (1, 2), "{:?}", host.calls);
}

/// Behaviour: none (a unit check of the copy into the host: a value's size is counted as it is
/// copied, not after).
#[test]
fn a_value_that_shares_its_parts_is_counted_for_each_and_one_too_large_is_refused() {
    let mut host = Recorder::default();
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        r#"
        local t = "x"
        for i = 1, 19 do t = { t, t } end
        local ok, err = pcall(function() store.global.k = t end)
        print("shared parts", ok, string.find(tostring(err), "too large", 1, true) ~= nil)
        local c = {}
        c.me = c
        ok, err = pcall(function() store.global.k = c end)
        print("itself", ok, string.find(tostring(err), "holds itself", 1, true) ~= nil)
        local s = { 1, 2, 3 }
        print("twice", (pcall(function() store.global.k = { a = s, b = s } end)))
        print(string.rep("y", 1048576))
        "#,
    )
    .expect("load");
    assert_eq!(
        host.console[..3],
        [
            "shared parts\tfalse\ttrue",
            "itself\tfalse\ttrue",
            "twice\ttrue"
        ]
    );
    assert_eq!(
        host.store.get("k"),
        Some(
            &Value::map()
                .with(
                    "a",
                    Value::List(vec![Value::Int(1), Value::Int(2), Value::Int(3)])
                )
                .with(
                    "b",
                    Value::List(vec![Value::Int(1), Value::Int(2), Value::Int(3)])
                )
        )
    );
    assert!(
        host.console[3].len() <= dereth_plugin_api::engine::CONSOLE_LINE_BYTES,
        "a console line is cut: {} bytes",
        host.console[3].len()
    );
}

#[test]
fn a_script_is_compiled_without_running_and_a_syntax_error_names_its_line() {
    assert_eq!(
        super::compile_check("main", b"error('runs only when loaded')"),
        Ok(())
    );
    let e = super::compile_check("lib/util", b"local x = 1\nif x then\n").unwrap_err();
    assert!(e.contains("lib/util:3"), "{e}");
}

/// A game's bindings of its own: one namespace and one library over the shared bindings, and a
/// count of the entries it was told of.
const OTHER_GAME: Bindings = Bindings {
    name: "other",
    layer: "local api, kit = ...\n\
            local entries = 0\n\
            kit.on_entry(function() entries = entries + 1 end)\n\
            api.other = { entries = function() return entries end }\n\
            kit.builtin['other.lib'] = function() return { answer = 42 } end\n",
    libraries: &[("other.lua", "return { word = 'lua' }")],
};

/// A VM running `bindings` as `engine` makes one, reading `host`'s clock.
fn vm_with(engine: LuauEngine, host: &Recorder) -> Box<dyn ScriptInstance> {
    Box::new(
        LuauInstance::with_clock(engine.bindings(), Limits::default(), host.clock.clone())
            .expect("vm"),
    )
}

/// Behaviour: none (the engine's structure: which bindings a VM runs is its engine's to say;
/// Dereth's own are pinned by the conformance suite).
#[test]
fn a_vm_runs_its_games_layer_over_the_shared_bindings_and_not_another_games() {
    let mut host = Recorder::default();
    let mut vm = vm_with(LuauEngine::new(OTHER_GAME), &host);
    vm.load(
        &mut host,
        "main.lua",
        "print(type(task.after), type(store.global), type(ui.window), type(services.offer))\n\
         print(type(game), type(nav), type(act), type(retail_ui))\n\
         print(other.entries(), require('other.lib').answer, require('other.lua').word)\n\
         print(pcall(require, 'dereth.ubscript'))",
    )
    .expect("load");
    assert_eq!(host.console[0], "function\ttable\tfunction\tfunction");
    assert_eq!(
        host.console[1], "nil\tnil\tnil\tnil",
        "none of Dereth's namespaces"
    );
    assert_eq!(
        host.console[2], "1\t42\tlua",
        "its hook ran as the entry began"
    );
    assert!(host.console[3].starts_with("false"), "{}", host.console[3]);
    let mut dereth = vm_with(LuauEngine::dereth(), &host);
    dereth
        .load(
            &mut host,
            "main.lua",
            "print(type(game), type(nav), type(other))",
        )
        .expect("load");
    assert_eq!(host.console[4], "table\ttable\tnil");
    // The engine makes its VMs with its own bindings. A budget of a minute an entry only guards
    // against a hang: the machine's clock decides nothing here.
    use dereth_plugin_api::ScriptEngine;
    let limits = Limits {
        call_budget_ms: 60_000.0,
        ..Limits::default()
    };
    let mut made = LuauEngine::new(OTHER_GAME).instantiate(limits).expect("vm");
    made.load(&mut host, "main.lua", "print(type(other), type(game))")
        .expect("load");
    assert_eq!(host.console[5], "table\tnil");
}

/// Behaviour: none (the engine's structure: an engine given its layers runs those, not the ones
/// built in, which the default engine runs).
#[test]
fn an_engine_given_its_layers_runs_them_in_place_of_the_built_in_ones() {
    use dereth_plugin_api::ScriptEngine;
    let marked: &'static str = Box::leak(
        BASE.replacen("local api = {}", "local api = { given_base = true }", 1)
            .into_boxed_str(),
    );
    let other_layer = Bindings {
        layer: "local api, kit = ...\napi.given_layer = true\n",
        ..OTHER_GAME
    };
    // A budget of a minute an entry only guards against a hang: the clock decides nothing here.
    let limits = Limits {
        call_budget_ms: 60_000.0,
        ..Limits::default()
    };
    let mut host = Recorder::default();
    let line = "print(given_base, given_layer, type(task.after), require('other.lua').word)";
    for engine in [
        LuauEngine::from_layers(marked, other_layer),
        LuauEngine::new(other_layer),
    ] {
        let mut vm = engine.instantiate(limits).expect("vm");
        vm.load(&mut host, "main.lua", line).expect("load");
    }
    assert_eq!(
        host.console,
        ["true\ttrue\tfunction\tlua", "nil\ttrue\tfunction\tlua"]
    );
}

/// Behaviour: none (the shared bindings against the interface's shared part: each operation every
/// game offers that is a Lua function one to one is one, with no game's layer over them).
#[test]
fn the_shared_bindings_alone_have_every_shared_operations_lua_function() {
    use dereth_plugin_api::Game;
    const NOTHING: Bindings = Bindings {
        name: "none",
        layer: "",
        libraries: &[],
    };
    let mut main: String = Game::Auberean
        .ops()
        .filter_map(|o| o.lua)
        .map(|l| format!("assert(type({l}) == \"function\", \"{l}\")\n"))
        .collect();
    main.push_str("print(\"all there\")\n");
    let mut host = Recorder::default();
    let mut vm = vm_with(LuauEngine::new(NOTHING), &host);
    vm.load(&mut host, "main.lua", &main).expect("all there");
    assert_eq!(host.console, ["all there"]);
}

/// A plugin's `buffer` crosses to the host as bytes, and bytes back as a buffer; a buffer inside a
/// table is refused (bytes are only ever an argument of their own), and so is one past the bytes'
/// bound.
#[test]
fn a_buffer_crosses_as_bytes_only_as_an_argument_of_its_own() {
    let lua = mlua::Lua::new();
    let b = lua.create_buffer([1u8, 2, 250]).unwrap();
    assert_eq!(
        super::to_value(&mlua::Value::Buffer(b.clone()), 0).unwrap(),
        Value::Bytes(vec![1, 2, 250])
    );
    let t = lua.create_table().unwrap();
    t.raw_set(1, b).unwrap();
    let err = super::to_value(&mlua::Value::Table(t), 0).unwrap_err();
    assert!(err.to_string().contains("argument of its own"), "{err}");
    let big = lua
        .create_buffer_with_capacity(dereth_plugin_api::engine::BYTES_MAX + 1)
        .unwrap();
    let err = super::to_value(&mlua::Value::Buffer(big), 0).unwrap_err();
    assert!(err.to_string().contains("too large"), "{err}");

    let back = super::from_value(&lua, &Value::Bytes(vec![7, 0, 9]), 0).unwrap();
    let mlua::Value::Buffer(back) = back else {
        panic!("not a buffer: {back:?}");
    };
    assert_eq!(back.to_vec(), [7, 0, 9]);
}

/// Behaviour: none (the generated Luau definitions are Luau a language server reads: each
/// declaration's type and each type alias parses as Luau, so a typed handler is offered as
/// written).
#[test]
fn the_luau_definitions_parse_as_luau_types() {
    use dereth_plugin_api::{schema, Game};
    for game in Game::ALL {
        let defs = schema::luau_definitions(game);
        // A definitions file's `declare name: T` is `type T` in plain Luau.
        let chunk: String = defs
            .lines()
            .map(|l| match l.strip_prefix("declare ") {
                Some(rest) => {
                    let (name, ty) = rest.split_once(':').expect("declare name: type");
                    format!("type Declared_{name} ={ty}\n")
                }
                None => format!("{l}\n"),
            })
            .collect();
        let lua = mlua::Lua::new();
        if let Err(e) = lua.load(&chunk).set_name(game.name()).into_function() {
            panic!("{}'s Luau definitions do not parse: {e}", game.title());
        }
    }
    let dereth = schema::luau_definitions(Game::Dereth);
    assert!(dereth.contains("type ChatLineEvent = { line: number,"));
    assert!(dereth.contains("((name: \"chat.line\", fn: (event: ChatLineEvent) -> ...any)"));
    // Auberean's events are its own: its `chat.line` is the text, its kind and the object it is
    // about, by its id as text.
    let auberean = schema::luau_definitions(Game::Auberean);
    assert!(
        auberean.contains("type ChatLineEvent = { text: string, kind: number, about: string? }")
    );
    assert!(auberean.contains("((name: \"notice.store\", fn: (event: NoticeStoreEvent) -> ...any)"));
    assert!(!auberean.contains("declare messages:"));
    // What a function answers, where the schema declares it.
    assert!(
        dereth.contains("type VendorInfoResult = { id: number, name: string?, buy_rate: number,")
    );
    assert!(dereth.contains("\tinfo: () -> VendorInfoResult,"));
    assert!(dereth.contains("\tfind: (name: string) -> { Spell },"));
    assert!(!schema::luau_definitions(Game::Auberean).contains("VendorRow"));
}

/// What copying `v` comes to, an error by its words, for comparing two copies.
fn copied(out: mlua::Result<Value>) -> Result<Value, String> {
    out.map_err(|e| e.to_string())
}

/// Behaviour: none (a unit check of the copy into the host: one pass over each table gives the
/// value, the bounds and the errors the copy in two passes gives).
#[test]
fn a_table_copied_in_one_pass_is_what_two_passes_make_of_it() {
    let lua = mlua::Lua::new();
    let cases: mlua::Table = lua
        .load(
            r#"
            local cases = {}
            local function case(name, v) cases[#cases + 1] = { name = name, v = v } end
            case("empty", {})
            case("a list", { 1, 2.5, "three", true })
            case("a map", { a = 1, b = "x", c = false })
            case("a list and a key", { 1, 2, x = 3 })
            case("nested", { a = { 1, { b = { 2, 3 } } }, { c = 4 }, { {}, { {} } } })
            local back = {}
            for i = 64, 1, -1 do back[i] = i * 2 end
            case("a list set from its end", back)
            local removed = { 1, 2, 3, 4, 5, 6, 7, 8 }
            table.remove(removed, 1)
            table.remove(removed, 3)
            case("a list after table.remove", removed)
            local holed = { 1, 2, 3 }
            holed[2] = nil
            holed.x = 5
            case("a list with a hole and a key", holed)
            -- As many entries as its length, not all at 1..n: two passes copy t[1..n] alone.
            case("a hole and a key, as long as its entries", { 1, nil, 3, x = 5 })
            case("two holes and two keys", { 1, nil, nil, 4, x = 1, y = 2 })
            local gap = { 1, 2, 3, 4 }
            gap[4] = nil
            gap[6] = 6
            case("a list and a key past its end", gap)
            case("sparse", { [1] = "a", [3] = "c" })
            case("from two", { [2] = "b", [3] = "c" })
            case("zero and below", { [0] = "z", [-1] = "m", [1] = "a" })
            case("fractional keys", { [1.5] = "x", [2] = "y" })
            case("large number keys", { [2 ^ 53] = 1, [2 ^ 60] = 2, [1e300] = 3 })
            case("a number key and its text", { [1] = "n", ["1"] = "s", [2] = "m" })
            case("a boolean key", { [true] = 1 })
            case("a table key", { [{}] = 1 })
            case("a boolean key in a list", { 1, 2, [false] = 3 })
            local cycle = { 1 }
            cycle[2] = { cycle }
            case("a table that holds itself", cycle)
            local shared = { 1, 2 }
            case("shared parts", { a = shared, b = shared, shared })
            local deep, d = {}, nil
            d = deep
            for _ = 1, 70 do d.next = {} d = d.next end
            case("too deep", deep)
            local fits = {}
            d = fits
            for _ = 1, 60 do d.next = { 1 } d = d.next end
            case("deep", fits)
            case("a function", { f = print })
            case("a function past a list's end", { 1, 2, [4] = print })
            -- The table is one value, and each entry one more.
            local over, under = {}, {}
            for i = 1, 262144 do over[i] = true end
            for i = 1, 262143 do under[i] = true end
            case("one value too many", over)
            case("as many values as fit", under)
            -- A keyed entry is one value too: its key counts its bytes alone.
            local keyed, fits_keyed = {}, {}
            for i = 1, 262144 do keyed["k" .. i] = i end
            for i = 1, 262143 do fits_keyed["k" .. i] = i end
            case("too many keyed values", keyed)
            case("as many keyed values as fit", fits_keyed)
            -- The table's 16 bytes, the text and "y".
            case("one byte too many", { string.rep("x", 16 * 1024 * 1024 - 16), "y" })
            case("as many bytes as fit", { string.rep("x", 16 * 1024 * 1024 - 17), "y" })
            return { cases = cases, from_its_end = #back }
            "#,
        )
        .eval()
        .expect("the cases");
    assert_eq!(cases.get::<usize>("from_its_end").unwrap(), 64);
    let (mut one_pass, mut outcomes) = (Vec::new(), Vec::new());
    for case in cases
        .get::<mlua::Table>("cases")
        .unwrap()
        .sequence_values::<mlua::Table>()
    {
        let case = case.unwrap();
        let name: String = case.get("name").unwrap();
        let v: mlua::Value = case.get("v").unwrap();
        let two = copied(
            super::Copy {
                in_two: true,
                ..super::Copy::default()
            }
            .value(&v, 0),
        );
        assert_eq!(copied(super::to_value(&v, 0)), two, "{name}");
        outcomes.push((name.clone(), two.clone()));
        // What one pass alone makes of it, where it makes anything.
        if let Ok(one) = super::Copy::default().value(&v, 0) {
            assert_eq!(Ok(one), two, "{name} in one pass");
            one_pass.push(name);
        }
    }
    assert_eq!(
        one_pass,
        [
            "empty",
            "a list",
            "a map",
            "a list and a key",
            "nested",
            "a list set from its end",
            "a list after table.remove",
            "a list with a hole and a key",
            "a list and a key past its end",
            "sparse",
            "from two",
            "zero and below",
            "fractional keys",
            "large number keys",
            "a number key and its text",
            "shared parts",
            "deep",
            "as many values as fit",
            "as many keyed values as fit",
            "as many bytes as fit",
        ],
        "the cases one pass copies alone"
    );
    // What two passes make of the tables one pass hands back, and the errors.
    let outcome = |name: &str| {
        outcomes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, o)| o.clone())
            .expect(name)
    };
    assert_eq!(
        outcome("a hole and a key, as long as its entries"),
        Ok(Value::List(vec![Value::Int(1), Value::Nil, Value::Int(3)]))
    );
    assert_eq!(
        outcome("a list set from its end"),
        Ok(Value::List((1..=64).map(|i| Value::Int(i * 2)).collect()))
    );
    let error = |name: &str| outcome(name).expect_err(name);
    for (name, words) in [
        ("a boolean key", "only string and number keys"),
        ("a table that holds itself", "holds itself"),
        ("too deep", "nested too deeply"),
        ("a function", "cannot be passed to the host"),
        ("one value too many", "too large"),
        ("too many keyed values", "too large"),
        ("one byte too many", "too large"),
    ] {
        assert!(error(name).contains(words), "{name}: {}", error(name));
    }
}

/// Behaviour: none (a unit check of the copy's bound: a table is one value and each of its entries
/// one more, a key none).
#[test]
fn a_map_of_as_many_entries_as_fit_is_handed_over_and_one_more_is_refused() {
    use dereth_plugin_api::engine::COPY_NODES;
    let lua = mlua::Lua::new();
    let map = |n: usize| -> mlua::Value {
        lua.load(format!(
            "local t = {{}} for i = 1, {n} do t['k' .. i] = true end return t"
        ))
        .eval()
        .expect("a map")
    };
    let most = COPY_NODES - 1;
    let fits = super::to_value(&map(most), 0).expect("as many entries as fit");
    assert_eq!(
        fits.as_map().map(std::collections::BTreeMap::len),
        Some(most)
    );
    let refused = super::to_value(&map(most + 1), 0)
        .expect_err("one entry more")
        .to_string();
    assert!(
        refused
            .contains("a value too large to hand to the host (more than 262144 values or 16 MiB)"),
        "{refused}"
    );
    // The same holds in two passes.
    let mut two = super::Copy {
        in_two: true,
        ..super::Copy::default()
    };
    assert!(two.value(&map(most + 1), 0).is_err());
}

/// Behaviour: none (a unit check of the copy into the host: a number key that is not a whole number
/// is written as the shortest decimal that reads back the same, in exponent form outside 1e-4 to
/// 1e16, with `.0` past 2^53).
#[test]
fn a_number_key_is_written_as_the_shortest_decimal_that_reads_back_the_same() {
    let lua = mlua::Lua::new();
    let v: mlua::Value = lua
        .load("return { [1.5] = 1, [1e-5] = 2, [1e300] = 3, [2^53 + 2] = 4, [math.huge] = 5, [-math.huge] = 6, [0.1] = 7 }")
        .eval()
        .expect("a table");
    for copy in [
        super::Copy::default(),
        super::Copy {
            in_two: true,
            ..super::Copy::default()
        },
    ] {
        let mut copy = copy;
        let out = copy.value(&v, 0).expect("copied");
        let keys: Vec<&str> = out
            .as_map()
            .expect("a map")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "-inf",
                "0.1",
                "1.5",
                "1e-5",
                "1e300",
                "9007199254740994.0",
                "inf"
            ]
        );
    }
}

/// Behaviour: none (a unit check of the host call: an operation whose answer is still being read
/// answers nil and `pending`, and the plugin meets no error).
#[test]
fn an_answer_still_being_read_is_nil_and_pending_and_no_error() {
    let mut host = Recorder::default();
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        "print(select('#', game.data.landblock(0xA9B4)), game.data.landblock(0xA9B4))",
    )
    .expect("loads, the pending answer no error");
    assert_eq!(host.console, ["2\tnil\tpending"]);
}

/// Behaviour: none (a unit check of the copy into the host: a list's entries read in any order are
/// each put at their own place).
#[test]
fn a_lists_entries_read_out_of_order_are_each_put_at_their_own_place() {
    use super::{assembled, Key};
    let at = |i: usize| (Key::At(i), Value::Int(i64::try_from(i).unwrap() * 10));
    // Luau reads a list's places in order however it was built; a table read otherwise is still
    // the same list.
    assert_eq!(
        assembled(4, vec![at(3), at(1), at(4), at(2)]),
        Value::List(vec![
            Value::Int(10),
            Value::Int(20),
            Value::Int(30),
            Value::Int(40)
        ])
    );
    assert_eq!(
        assembled(2, vec![at(2), (Key::Text("x".into()), Value::Bool(true))]),
        Value::map().with("2", 20_i64).with("x", true)
    );
    assert_eq!(
        assembled(1, vec![at(1), (Key::Text("1".into()), Value::Bool(true))]),
        Value::map().with("1", true),
        "a later entry of the same text replaces an earlier one"
    );
    assert_eq!(assembled(0, Vec::new()), Value::List(Vec::new()));
}

/// Behaviour: plugins.nav.a-routes-stretch-reaches-the-host-packed-not-a-table-a-place
#[test]
fn a_routes_stretch_of_places_reaches_the_host_as_a_few_lists_not_a_table_a_place() {
    let mut host = Recorder {
        offers: vec!["nav.journey", "nav.moveto"],
        ..Recorder::default()
    };
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        r#"
        local nav = require("dereth.nav")
        local places = {}
        for i = 1, 600 do
            places[i] = { ns = 42 + i * 1e-4, ew = 33.8, z = i % 3 }
        end
        task.spawn(function()
            nav.route(places, "once"):walk({ straight = true })
        end)
        "#,
    )
    .expect("load");
    let moves: Vec<&Value> = host
        .calls
        .iter()
        .filter(|(op, args)| {
            op == "act.request" && args.first().and_then(Value::as_str) == Some("nav.move_along")
        })
        .map(|(_, args)| &args[1])
        .collect();
    assert_eq!(moves.len(), 1, "{:?}", host.ops());
    // The request, its places and their three lists, whatever the stretch's length.
    assert!(tables_in(moves[0]) <= 5, "{} tables", tables_in(moves[0]));
    let points = moves[0].get("points");
    let list = |f: &str| points.get(f).as_list().map(<[Value]>::to_vec).expect(f);
    let (ns, ew, z) = (list("ns"), list("ew"), list("z"));
    assert_eq!((ns.len(), ew.len(), z.len()), (256, 256, 256));
    for i in 0..256 {
        let n = f64::from(u32::try_from(i + 1).unwrap());
        assert!((ns[i].as_f64().unwrap() - (42.0 + n * 1e-4)).abs() < 1e-12);
        assert_eq!(ew[i].as_f64(), Some(33.8));
        assert_eq!(
            z[i].as_f64(),
            Some(f64::from(u32::try_from((i + 1) % 3).unwrap()))
        );
    }
}

/// Behaviour: none (a unit check of the routes' cost: places of two forms go to the host as they
/// are, as one form would read some of them otherwise).
#[test]
fn a_routes_stretch_of_places_of_two_forms_reaches_the_host_as_a_list() {
    let mut host = Recorder {
        offers: vec!["nav.journey", "nav.moveto"],
        ..Recorder::default()
    };
    let mut vm = vm();
    vm.load(
        &mut host,
        "main.lua",
        r#"
        local nav = require("dereth.nav")
        local places = { { ns = 42.1, ew = 33.8 }, { cell = 0xA9B40021, x = 10, y = 20, z = 0 } }
        task.spawn(function()
            nav.route(places, "once"):walk({ straight = true })
        end)
        "#,
    )
    .expect("load");
    let points = host
        .calls
        .iter()
        .find(|(op, _)| op == "act.request")
        .map(|(_, args)| args[1].get("points").clone())
        .expect("a move along");
    assert_eq!(
        points,
        Value::List(vec![
            Value::map().with("ns", 42.1).with("ew", 33.8),
            Value::map()
                .with("cell", 0xA9B4_0021_i64)
                .with("x", 10_i64)
                .with("y", 20_i64)
                .with("z", 0_i64),
        ])
    );
}

/// Behaviour: none (tooling: the schema's list of actions against the Lua layer that asks for them)
/// The Lua layer asks for every action the schema lists, and for nothing else by an action's name:
/// a name the list lacks is no action to the host, so an action added without its listing fails
/// here and in every test that uses it.
#[test]
fn the_lua_layer_asks_for_every_listed_action_and_only_those() {
    let mut asked = std::collections::BTreeSet::new();
    for text in [super::BASE, include_str!("dereth.lua")] {
        for prefix in ["request(\"", "hostcall(\"act.request\", \""] {
            for part in text.split(prefix).skip(1) {
                if let Some(name) = part.split('"').next() {
                    asked.insert(name.to_owned());
                }
            }
        }
    }
    let listed: std::collections::BTreeSet<String> = dereth_plugin_api::schema::ACTIONS
        .iter()
        .map(|(a, _)| (*a).to_owned())
        .collect();
    assert_eq!(
        asked.difference(&listed).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "asked for, and listed as no action"
    );
    assert_eq!(
        listed.difference(&asked).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "listed, and asked for by no Lua function"
    );
}

/// Behaviour: none (unit check of cooperative scheduling on the VM clock).
#[test]
fn a_checkpoint_defers_only_a_spawned_task_that_spent_its_slice() {
    let mut host = Recorder::default();
    let mut vm = vm_of(&host, 4.0);
    vm.load(
        &mut host,
        "main.lua",
        "on('look', function()
            task.spawn(function()
                task.checkpoint()
                print('fresh')
                local _ = game.world:get(0xBEEF)
                task.checkpoint()
                print('continued')
            end)
            task.checkpoint()
            print('handler')
        end)",
    )
    .expect("load");
    vm.deliver(&mut host, &Event::new("look", Value::map()))
        .expect("handler");
    assert_eq!(host.console, ["fresh", "handler"]);
    assert_eq!(host.next_timer, 1);
    assert!(host.calls.iter().any(|(op, _)| op == "task.soon"));
    vm.deliver(
        &mut host,
        &Event::new("task.timer", Value::map().with("id", 1_i64)),
    )
    .expect("continuation");
    assert_eq!(host.console, ["fresh", "handler", "continued"]);
}

/// Behaviour: none (a unit check of the budget's reach; `core/budget` pins the budget's
/// behaviour).
#[test]
fn a_built_in_that_works_on_for_long_in_one_call_is_stopped_by_the_budget() {
    for (name, long) in [
        (
            "a search",
            "string.find(string.rep('a', 2^18), string.rep('a', 2^14) .. 'b', 1, true)",
        ),
        (
            "a search for a text with nothing special in it",
            "local text = string.rep('a', 2^18) text:find(string.rep('a', 2^14) .. 'b')",
        ),
        (
            "a split",
            "string.split(string.rep('a', 2^18), string.rep('a', 2^14) .. 'b')",
        ),
        (
            "a sort of long texts",
            "local text, list = string.rep('a', 2^12), {} \
             for i = 1, 500 do list[i] = text .. i % 7 end table.sort(list)",
        ),
        ("a move", "table.move({ 1, 2, 3 }, 1, 2^27, 5)"),
        (
            "a move elsewhere",
            "table.move({ 1, 2, 3 }, 1, 2^27, 5, {})",
        ),
        ("a move up", "table.move({ 1, 2, 3 }, -2^27, 3, 5)"),
    ] {
        // Each look at the budget is a tenth of a millisecond of it: an entry has room for two
        // hundred or so.
        let mut host = Recorder {
            clock: Rc::new(TestClock {
                now: Cell::default(),
                tick: TICK * 10,
            }),
            ..Recorder::default()
        };
        let mut vm = vm_of(&host, 2.0);
        vm.load(
            &mut host,
            "main.lua",
            &format!("on('x', function()\n{long}\nend)"),
        )
        .expect("load");
        let err = vm
            .deliver(&mut host, &Event::new("x", Value::map()))
            .expect_err(name);
        assert_eq!(err.kind, ScriptErrorKind::Budget, "{name}: {}", err.message);
        assert!(
            err.message.contains("main.lua:2"),
            "{name}: {}",
            err.message
        );
    }
}

/// Behaviour: none (a unit check of the budget's reach: what is done in pieces answers as in one).
#[test]
fn a_built_in_on_long_texts_and_tables_answers_as_on_short_ones() {
    let limits = Limits {
        memory_bytes: 256 << 20,
        ..Limits::default()
    };
    let mut host = Recorder::default();
    let mut vm = LuauInstance::with_clock(DERETH, limits, host.clock.clone()).expect("vm");
    vm.load(
        &mut host,
        "main.lua",
        r"
local n = 300000
local text = string.rep('a', n) .. 'bc' .. string.rep('a', n) .. 'bc'
local function same(what, ...)
	local got, want = table.pack(...), what
	assert(got.n == #want, 'answered ' .. got.n)
	for i = 1, got.n do assert(got[i] == want[i], i .. ': ' .. tostring(got[i])) end
end
same({ n + 1, n + 2 }, string.find(text, 'bc', 1, true))
same({ n + 1, n + 2 }, text:find('bc'))
same({ n + 1, n + 2 }, string.find(text, 'bc', n + 1, true))
same({ 2 * n + 3, 2 * n + 4 }, string.find(text, 'bc', n + 2, true))
same({ 2 * n + 3, 2 * n + 4 }, string.find(text, 'bc', -2, true))
same({ n + 1, n + 2 }, string.find(text, 'bc', -10 * n, true))
same({ 5, 4 }, string.find(text, '', 5, true))
assert(string.find(text, 'bc', -1, true) == nil)
assert(string.find(text, 'a', #text + 2, true) == nil)
assert(string.find(text, 'bd', 1, true) == nil)
same({ n + 1, n + 2, 'c' }, string.find(text, 'b(.)'))

local parts = string.split(text, 'bc')
same({ n, n, 0 }, #parts[1], #parts[2], #parts[3])
assert(#parts == 3)
parts = string.split(string.rep('x,yz,', 60000))
assert(#parts == 120001 and parts[1] == 'x' and parts[120000] == 'yz' and parts[120001] == '')

local list = {}
for i = 1, 2 * n do list[i] = i end
local function holds(t, first, last, from)
	for i = first, last do assert(t[i] == from + i - first, i .. ': ' .. tostring(t[i])) end
end
local other = {}
assert(table.move(list, 1, 2 * n, 3, other) == other)
holds(other, 3, 2 * n + 2, 1)
assert(other[1] == nil and other[2] == nil)
assert(table.move(list, 1, 2 * n, 11) == list)
holds(list, 1, 10, 1)
holds(list, 11, 2 * n + 10, 1)
table.move(list, 11, 2 * n + 10, 1)
holds(list, 1, 2 * n, 1)

local long = string.rep('a', 100)
local words = { long .. 'c', 'b', long .. 'a', long, long .. 'b' }
table.sort(words)
same({ long, long .. 'a', long .. 'b', long .. 'c', 'b' }, table.unpack(words))
print('done')
",
    )
    .expect("load");
    assert_eq!(host.console, ["done"]);
}

/// Behaviour: none (a unit check of the budget's reach: a call that is refused, and where).
#[test]
fn a_built_in_that_cannot_be_done_in_pieces_is_refused_at_the_plugins_own_line() {
    for (call, said) in [
        (
            "string.match(string.rep('a', 2^20), '[%]' .. string.rep('b', 2^14) .. 'a]*c')",
            "main.lua:2: string.match: a set of 16388 characters is too long",
        ),
        (
            "string.gsub(string.rep('a', 2^20), '%[x[^]' .. string.rep('b', 2^14) .. ']*c', '')",
            "main.lua:2: string.gsub: a set of 16387 characters is too long",
        ),
        (
            "table.move({}, 0, 2^31 - 1, 1)",
            "main.lua:2: table.move: too many items to move",
        ),
        (
            "table.move({}, 0/0, -5, 1)",
            "main.lua:2: table.move: an index is out of range",
        ),
        (
            "string.find(nil, 'a')",
            "main.lua:2: invalid argument #1 to 'find' (string expected, got nil)",
        ),
        (
            "table.sort(3)",
            "main.lua:2: invalid argument #1 to 'sort' (table expected, got number)",
        ),
    ] {
        let mut host = Recorder::default();
        let err = vm()
            .load(&mut host, "main.lua", &format!("local _\n_ = {call}"))
            .expect_err(call);
        assert_eq!(err.kind, ScriptErrorKind::Runtime, "{call}");
        assert!(err.message.contains(said), "{call}: {}", err.message);
    }
    // The same patterns run on a text they are not too long for, and a long pattern without such a
    // set on any.
    let mut host = Recorder::default();
    vm().load(
        &mut host,
        "main.lua",
        "local set = '[%]' .. string.rep('b', 2^14) .. 'a]*c'
         print(#string.match('aabbc', set), #string.match(string.rep('a', 2^20) .. 'c', '[%]ab]*c'))
         print(string.find(string.rep('a', 2^18), '%[' .. string.rep('a', 2^12)))",
    )
    .expect("load");
    assert_eq!(host.console, ["5\t1048577", "nil"]);
}
