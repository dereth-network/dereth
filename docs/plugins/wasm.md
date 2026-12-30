# Compiled plugins: WebAssembly components

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A plugin may be compiled instead of written in Lua: a **WebAssembly component** whose world is
`plugin` in [`wit/dereth-plugin.wit`](wit/dereth-plugin.wit). It reaches the same host
operations a Lua plugin reaches, under the same permissions, budget and memory limit, and hears
the same events. Rust is the language this document shows; any language that makes a component
from a WIT world can make one.

## The interface, and where it comes from

The plugin API's schema (the host operations, each with its typed parameters and answer) is the
one source of two files, generated from it and checked against it by the test suite, so neither
can drift:

- [`wit/dereth-plugin.wit`](wit/dereth-plugin.wit): package `dereth:plugin`, versioned as the API
  (`0.19.0`). The interface `host` has one function per operation, each answering
  `result<T, string>`: the error is the text a Lua plugin would see raised (a missing permission,
  a wrong argument), or `pending` from an operation whose answer is still being read (`data-landblock`,
  `data-cell`): no failure, but the answer to ask for again, from the next frame on
  ([api.md](api.md#the-stores)). The world `plugin` imports `host`, and exports two functions.
- [`dereth.d.luau`](dereth.d.luau): the Luau type definitions of the Lua functions that are these
  operations one to one (`chat.print`, `files.package`, `regex.match`, ...), for a Luau language
  server. The rest of the Lua API (events, promises, handles, the libraries) is Lua itself,
  described in [api.md](api.md).

Values that are tables in Lua cross as JSON text, the WIT type `value`: an object's fields, an
event's data, a UI tree, a stored value. A UI tree (`ui-window`, `ui-hud`) is a node as a JSON
object: `kind` (the node's kind, `"window"` or `"hud"` at the top), `id` where it has one (text),
each of its properties under its own name ([ui.md](ui.md#nodes), [the UI nodes' reference](reference/ui-nodes.md)),
and `children`, the nodes it holds as a list of such objects (empty, or left out, for none):
`{ "kind": "window", "id": "main", "title": "Hello", "children": [ { "kind": "label", "id":
"count", "text": "0" } ] }`. A key of neither kind is a property, held to the node's kind as a
Lua table's would be.

Bytes cross as the WIT type `list<u8>` (a `buffer` in Lua), at most 16 MiB each: an operation
whose parameter is bytes takes them so, and never inside a `value`. An event whose data is bytes is
delivered with `null` for its data, and `events.bytes` answers them while the plugin handles it.

Both are regenerated as [below](#the-files-generated-from-the-apis-schema).

## The plugin's side

| export | when | what it does |
|---|---|---|
| `init() -> result<_, string>` | once, when the plugin loads | what a Lua plugin's entry file does at its top level: subscribe to events (`events-subscribe`), claim commands (`commands-add`), declare windows (`ui-window`), start timers (`task-timer`). An `err` fails the load, and the chat says why |
| `deliver(event: string, data: string) -> result<string, string>` | for each event the plugin hears | the event's name and its data (JSON), as a Lua handler receives them; answers a value (JSON; `null` for none), which for `plugin.unload` is the state the next load receives |

What a Lua plugin receives through the Lua API's own dispatch arrives here as events too:

| event | data | Lua equivalent |
|---|---|---|
| `task.timer` | `{ "id": <timer id> }` | the function given to `task.every`/`task.after` |
| `command` | `{ "name", "args", "words" }` | the function given to `commands.add` |
| `action.completed`, `action.failed` | `{ "id", "action", "value" }` / `{ "id", "action", "reason" }`, and `door` for a journey a shut door stopped, or `creature` for one a creature did | a promise settling |
| `ui.clicked`, `ui.changed`, ... | as in [ui.md](ui.md) | `on("ui.clicked", ...)` |

The WIT file's interface `events` has a record for each event's data, named as the event is
(`chat.line` is `chat-line`), for reading the JSON; no world imports it.
[events.md](events.md) lists the same shapes. Its interface `results` does the same for what
an operation answers as a `value`, where the schema declares it (`vendor.info` is
`vendor-info`); [the operations' reference](reference/operations.md) lists them.

`task.timer`, `command` and `action.*` reach the plugin that owns the timer, the command or the
action without subscribing; every other event arrives once the plugin subscribes to it with
`events-subscribe`, as `on` does in Lua.
Actions are asked for with `act-request(action, args)`, which answers the action's id (or none,
when there is no game to act in); its end arrives as `action.completed` or `action.failed` with
that id.

## The package

A compiled plugin's package is a package as [packages.md](packages.md) describes, whose manifest's
`entry` is the component, a `.wasm` file:

```toml
id = "example.xpmeter-compiled"
name = "XP Meter (compiled)"
version = "0.1.0"
api = "0.4"
entry = "plugin.wasm"
```

Its sources are not part of the package (a package holds no source files but Lua's).

## What the host does with it

1. **Takes the core module out.** A component holds the plugin's core module (the first module in
   it that exports both a memory and the allocator, `cabi_realloc`); the host runs that module and
   carries values across by the component model's canonical ABI itself ([the core
   module](#the-core-module), below), and runs nothing else of the component. A core module made to
   the same ABI is accepted as it is.
2. **Checks it.** It must be a valid module; import only the interface's functions, from
   `dereth:plugin/host@0.N.x` with `N` no newer than the host's minor version, each with its
   signature; and export `memory`, `cabi_realloc`, `init` and `deliver`. Anything else is refused
   at load: an import the host does not have (`it imports <module>/<name>, which the host does not
   offer`, a memory, table or global import among them), an import with another signature (`it
   imports <name> with the wrong signature`), or a missing export (`it exports no <name>`).
3. **Caps its memory** at the host's memory limit (64 MiB by default): growing past it fails as it
   would at the top of memory, and a module that starts larger is refused.
4. **Counts its work.** Every function entry and every loop iteration costs one unit of fuel, and
   no other instruction costs anything; a call to an import is no function entry of the module's
   and costs no unit of its own. An instruction whose work grows with an operand costs by that
   operand, before it runs and one unit more: filling, copying or initializing memory a unit for
   every 64 bytes or part of 64, growing memory 1,024 units a page (whether or not the growing
   succeeds), and filling, copying, initializing or growing a table a unit an element. Each
   `deliver` is given 100,000 units per millisecond of the call budget (400,000 by default), and
   `init` (and the `deliver` of `context.begin`) twenty-five times that, fresh each entry; a module
   that runs out traps and the entry fails as over its budget. The count is the same on every
   host, so a plugin stopped for its own work stops at the same point everywhere. The host's time
   answering the module's calls is the entry's too, counted two ways: from the moment the host
   takes a call's arguments to the moment its answer is in the module's memory (the module's own
   allocator's work in between counted with it, as well as in units), it is taken from the fuel at
   100,000 units a millisecond, cut down to a whole unit, where the runtime lets the host reach the
   fuel from an import; and the host's time alone, added up over the entry, is held to the entry's
   budget, checked as each call returns, the entry stopped once it is past (`the plugin ran past
   its time budget in the host's answers`). So a plugin that calls the host stops where the host's
   speed says, which no two machines share. A 64-bit
   memory or table is refused. `task-budget-left` answers the milliseconds left: the fuel left
   at 100,000 units a millisecond, or what the host's time has left of the budget where that is
   less (where the runtime cannot read the fuel from an import, that alone).
5. **Runs it** in the host's WebAssembly runtime: an interpreter, say, or a browser's own
   WebAssembly.

### The core module

The ABI a compiled plugin's core module is made to is the component model's canonical ABI for
32-bit memory, with UTF-8 strings, under the names wit-component gives a core module's imports and
exports (its plain names: `init`, `deliver`, `cabi_realloc`, `cabi_post_<export>`, and an import
module named for its interface); the newer `cm32p2` names are not read. It is versioned with the
interface: the version an import module names (`@0.19.0`) is the ABI's too, read by its major and
minor numbers, and a change to it comes only with a new interface version.

- **Imports.** Each operation is a function of the module `dereth:plugin/host@<version>`, named as
  the operation with `.` and `_` written `-` (`chat.print` is `chat-print`, `task.budget_left`
  `task-budget-left`). A function's parameters are its arguments flattened (a `bool` an `i32`, an `s64`
  an `i64`, an `f64` an `f64`, a `string`, a `value` or a `list<u8>` an `i32` address and an `i32`
  length, an `option<T>` an `i32` and then `T`'s), and then one `i32`, the address of the area its
  answer is written to; it returns nothing. A module imports nothing else: no memory, table, global
  or other function.
- **Exports.** `memory`; `cabi_realloc(old: i32, old_size: i32, align: i32, size: i32) -> i32`,
  which the host calls to put a string or bytes in the module's memory (`(0, 0, 1, size)` for each
  it hands over; an empty one is handed over as address 1 and length 0, with nothing allocated);
  `init() -> i32`; `deliver(event: i32, event_len: i32, data: i32, data_len: i32) -> i32`; and, where
  the module has them, `cabi_post_init(i32)` and `cabi_post_deliver(i32)`, called with the address
  `init` or `deliver` answered once the host has read it.
- **Answers.** An import's `result<T, string>` is written at its area: a byte, 0 for `ok` and 1
  for `err`, then what it carries, at 4 bytes in (8 where `T` is an `s64`, an `f64` or an option of
  one); a string, a `value` (JSON text) or bytes is its address and its length, each a 4-byte
  little-endian number, in memory the host has had from `cabi_realloc`; an `option<T>` is a byte,
  0 for none and 1 for some, then `T` at its own alignment. `init` and `deliver` answer the address
  of such a byte and, 4 bytes on, the address and length of their string. `deliver`'s answer is
  JSON, and an empty one is read as nothing.

The host adds an export of its own to count the work (`dereth_fuel`, a 64-bit global) and drops the
module's custom sections; a module must not use that name.

A trap (a panic in the plugin, a runaway loop, memory exhausted) fails the entry as a Lua error
would: the chat says so, and repeated faults suspend the plugin. A runaway loop is stopped over its
budget, as a Lua entry is (`stopped_over_budget`). Any other trap, and an error the plugin's `init`
or `deliver` answers, is a fault whose line in a test case's record names no file and no line:
`fault <id> <message>`, the message's first line, for a trap in the engine's own words
(``wasm `unreachable` instruction executed``, `integer divide by zero`), which differ from one
engine to another, so no test case compares them.

## Writing one in Rust

A crate of type `cdylib`, with `wit-bindgen` generating the bindings from the WIT file:

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
wit-bindgen = { version = "0.57", default-features = false, features = ["macros", "realloc"] }
serde_json = "1"
```

```rust
wit_bindgen::generate!({ path: "<path to docs/plugins/wit>", world: "plugin" });
use dereth::plugin::host;

struct Plugin;

impl Guest for Plugin {
    fn init() -> Result<(), String> {
        host::events_subscribe("character.xp")?;
        host::commands_add("hello", "/hello says hello")?;
        Ok(())
    }

    fn deliver(event: String, data: String) -> Result<String, String> {
        if event == "command" {
            host::chat_print("Hello from a compiled plugin.", Some("system"))?;
        }
        Ok("null".to_owned())
    }
}

export!(Plugin);
```

Build it into a package folder with Dereth's author's tool, from the repository's root:

```text
dereth-plugin build <crate folder> <package folder>
```

(or `cargo run -p dereth-plugin -- build …`). It compiles the crate for `wasm32-unknown-unknown` in
release (into `target/plugin-builds` under the current folder, or under `CARGO_TARGET_DIR`), makes
the module a component (`wit-component`), writes the hash of the crate's sources into it (the
custom section `dereth-source-sha256`) and saves it as `<package folder>/plugin.wasm`. Then
`dereth-plugin check <package folder>` checks the component as the host does, and
`dereth-plugin pack` works as for any package ([packages.md](packages.md#the-authors-tool)). From
there the folder is a package like any other.

## In Dereth's clients

The desktop, headless and retail clients run the module in an interpreter (`wasmi`); the browser
client in the browser's own WebAssembly.

Dereth's test suite runs a compiled XP Meter, built from the Rust crate in
[`dereth/testkit/tests/fixtures/compiled-plugin`](../../dereth/testkit/tests/fixtures/compiled-plugin),
and the Lua XP Meter over the same recorded session, and requires the same answers.

## The files generated from the API's schema

The plugin API's schema is code in this repository (`core/plugin-api/src/schema.rs`, with
`schema/events.rs` and `schema/results.rs`). From it Dereth's tests generate, and hold these pages
to:

- the WIT interface ([`wit/dereth-plugin.wit`](wit/dereth-plugin.wit)) and the Luau definitions
  ([`dereth.d.luau`](dereth.d.luau));
- the tables of [events.md](events.md), and Auberean's in [auberean.md](auberean.md);
- the reference pages ([`reference/`](reference/README.md)).

After changing the schema, rewrite them:

```text
DERETH_TEST_GOLDEN=1 cargo test -p dereth-testkit --test cpu -- plugins::the_specs_event_tables plugins::the_wit_interface plugins::the_plugin_reference
DERETH_TEST_GOLDEN=1 cargo test -p auberean-plugin-host --test cpu -- api::
```

Without `DERETH_TEST_GOLDEN`, the same tests fail while a page is not what the code generates.
