//! The plugin interface's reference pages, generated from the code that defines the interface:
//! the host operations and the actions (the API's schema), the permissions, the host
//! capabilities, the UI node kinds and the host's limits. The pages live in the spec (`docs/plugins/reference/`) and a test
//! holds them to what this module generates, so the reference cannot drift from the code.

use std::fmt::Write as _;

use dereth_plugin_api::permission::{AutoDomain, Permission};
use dereth_plugin_api::schema::{self, Op, Ty};
use dereth_plugin_api::ui::{self, NodeKind};
use dereth_plugin_api::{ApiVersion, DomainRule, Game, HostCapability, Limits, WorldPolicy};

/// Where the pages are, relative to the workspace root.
pub const REFERENCE_DIR: &str = "docs/plugins/reference";

/// Every page: its file name in [`REFERENCE_DIR`] and its text.
#[must_use]
pub fn pages() -> Vec<(&'static str, String)> {
    vec![
        ("operations.md", operations()),
        ("actions.md", actions()),
        ("permissions.md", permissions()),
        ("capabilities.md", capabilities()),
        ("ui-nodes.md", ui_nodes()),
        ("limits.md", limits()),
    ]
}

fn header(title: &str, intro: &str) -> String {
    format!(
        "# {title}\n\n\
         **Provenance: design.** Generated from the plugin interface's own code, so it cannot \
         drift from it. Do not edit it: `DERETH_TEST_GOLDEN=1 cargo test -p dereth-testkit --test \
         cpu plugins::the_plugin_reference` rewrites it.\n\n\
         {intro}\n"
    )
}

/// A table cell: no line breaks, and a `|` escaped.
fn cell(s: &str) -> String {
    s.replace('\n', " ").replace('|', "\\|")
}

// -------------------------------------------------------------------------------------------------
// Operations
// -------------------------------------------------------------------------------------------------

/// What a schema type holds, in words. Exhaustive, so a new type cannot go undescribed.
fn ty_meaning(t: Ty) -> &'static str {
    match t {
        Ty::Bool => "true or false",
        Ty::Int => "a 64-bit signed whole number",
        Ty::Num => "a 64-bit floating-point number",
        Ty::Str => "text",
        Ty::Value => {
            "any plain value: a table, a list, a string, a number, a boolean or nil; JSON text \
             across the WIT boundary"
        }
        Ty::Bytes => "bytes: a Luau `buffer`, a WIT `list<u8>`; at most 16 MiB",
        Ty::Opt(_) => "absent (Lua `nil`, WIT `none`), or a value of the inner type",
    }
}

fn wit_signature(op: &Op) -> String {
    let params: Vec<String> = op
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name, p.ty.wit()))
        .collect();
    let result = op.result.map_or_else(|| "_".to_owned(), Ty::wit);
    format!(
        "{}: func({}) -> result<{result}, string>",
        op.wit_name(),
        params.join(", ")
    )
}

fn lua_signature(op: &Op, lua: &str) -> String {
    let params: Vec<String> = op
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name.replace('-', "_"), p.ty.luau()))
        .collect();
    format!(
        "{lua}({}) -> {}",
        params.join(", "),
        schema::luau_answer(Game::Dereth, op)
    )
}

fn namespace(op: &Op) -> &'static str {
    op.name.split_once('.').map_or(op.name, |(ns, _)| ns)
}

fn operations() -> String {
    let mut s = header(
        "Host operations",
        &format!(
            "Every operation a plugin reaches in its host, from the API's schema (API {}). A compiled \
             plugin imports each as a function of the WIT interface `host` in \
             [`wit/dereth-plugin.wit`](../wit/dereth-plugin.wit) ([wasm.md](../wasm.md)). A Lua \
             plugin reaches each through the Lua API ([api.md](../api.md)); where one Lua function \
             is the operation one to one, it is named here, and [`dereth.d.luau`](../dereth.d.luau) \
             declares it. The rest of the Lua API (`on`, promises, window and object handles, the \
             libraries) is built on these operations in Lua and is described in [api.md](../api.md).\n\n\
             An operation that fails answers an error saying why (a wrong argument says which). A \
             Lua plugin sees it raised; a compiled one receives it as `err`.\n\n\
             Where the schema declares what an operation's `value` holds, it says so (*Answers*), \
             as the WIT interface `results` and the Luau types do; a table may carry fields a later \
             API version adds.",
            schema::WIT_VERSION
        ),
    );
    s.push_str("\n## Types\n\n| schema | WIT | Luau | holds |\n|---|---|---|---|\n");
    for t in [
        Ty::Bool,
        Ty::Int,
        Ty::Num,
        Ty::Str,
        Ty::Value,
        Ty::Opt(&Ty::Str),
    ] {
        let name = match t {
            Ty::Opt(_) => "optional".to_owned(),
            other => format!("{other:?}").to_lowercase(),
        };
        let (wit, luau) = match t {
            Ty::Opt(_) => ("option<T>".to_owned(), "T?".to_owned()),
            other => (other.wit(), other.luau()),
        };
        let _ = writeln!(
            s,
            "| {name} | `{wit}` | `{luau}` | {} |",
            cell(ty_meaning(t))
        );
    }
    s.push_str("\n## Shapes the answers share\n\n| shape | its fields |\n|---|---|\n");
    for n in schema::results::NAMED {
        let _ = writeln!(
            s,
            "| `{}` | {}: {} |",
            n.name,
            cell(&schema::events::fields_phrase(schema::results::fields(
                &n.shape
            ))),
            cell(n.doc)
        );
    }
    let mut namespaces: Vec<&str> = Vec::new();
    for op in schema::OPS {
        if !namespaces.contains(&namespace(op)) {
            namespaces.push(namespace(op));
        }
    }
    s.push_str("\n## By namespace\n\n| namespace | operations |\n|---|---|\n");
    for ns in &namespaces {
        let names: Vec<String> = schema::OPS
            .iter()
            .filter(|o| namespace(o) == *ns)
            .map(|o| format!("`{}`", o.name))
            .collect();
        let _ = writeln!(s, "| `{ns}` | {} |", names.join(", "));
    }
    let _ = writeln!(
        s,
        "\n{} operations in {} namespaces.",
        schema::OPS.len(),
        namespaces.len()
    );
    for ns in &namespaces {
        let _ = write!(s, "\n## `{ns}`\n");
        for op in schema::OPS.iter().filter(|o| namespace(o) == *ns) {
            let _ = write!(s, "\n### `{}`\n\n{}\n\n", op.name, op.doc);
            let _ = writeln!(s, "- WIT: `{}`", wit_signature(op));
            match op.lua {
                Some(lua) => {
                    let _ = writeln!(s, "- Lua: `{}`", lua_signature(op, lua));
                }
                None => s.push_str("- Lua: through the Lua API ([api.md](../api.md))\n"),
            }
            if let Some(shape) = Game::Dereth.result_shape(op) {
                let _ = writeln!(s, "- Answers: {}", schema::events::phrase(shape));
            }
            let _ = writeln!(s, "- Added in: {}", added_in(op.since));
        }
    }
    s
}

// -------------------------------------------------------------------------------------------------
// Permissions
// -------------------------------------------------------------------------------------------------

/// What a domain rule allows. Exhaustive, so a new rule cannot go undescribed.
fn rule_meaning(r: DomainRule) -> &'static str {
    match r {
        DomainRule::Allow => "actions with or without a gesture",
        DomainRule::InteractiveOnly => {
            "actions only with a live activation (a gesture on the plugin's own surface)"
        }
        DomainRule::Deny => "no actions in the domain",
    }
}

fn permissions() -> String {
    let mut s = header(
        "Permissions",
        "Every permission a manifest may name, what it covers and what a plugin needs to do it. A \
         manifest's permissions tell the player what the plugin uses; nothing is asked. \
         [permissions.md](../permissions.md) is the rule behind them: gestures and automation, \
         and the rate ceilings.",
    );
    s.push_str("\n| permission | covers | who may |\n|---|---|---|\n");
    for p in Permission::all() {
        let covers = match p {
            Permission::Auto(d) => format!("{} The `{}` domain.", p.description(), d.name()),
            other => other.description().to_owned(),
        };
        let _ = writeln!(
            s,
            "| `{}` | {} | {} |",
            p.name(),
            cell(&covers),
            p.availability().description()
        );
    }
    let open = WorldPolicy::unpublished();
    let closed = WorldPolicy::published(std::collections::BTreeMap::new());
    s.push_str(
        "\n## Automation domains and a world's rules\n\n\
         Whether an action may run is the world's rule for its domain ([policy.md](../policy.md)): \
         some rules ask for a gesture behind it. The rules:\n\n\
         | rule | allows |\n|---|---|\n",
    );
    for r in [
        DomainRule::Allow,
        DomainRule::InteractiveOnly,
        DomainRule::Deny,
    ] {
        let _ = writeln!(s, "| `{}` | {} |", r.name(), rule_meaning(r));
    }
    s.push_str(
        "\nEach domain's rule in a world that publishes no policy, and in a published policy that \
         does not name the domain. `session` is logging in, choosing a character and logging out \
         without the player (the `session.control` permission).\n\n\
         | domain | permission | no policy published | published, not named |\n|---|---|---|---|\n",
    );
    for d in AutoDomain::ALL {
        let _ = writeln!(
            s,
            "| `{}` | `{}` | `{}` | `{}` |",
            d.name(),
            Permission::Auto(d).name(),
            open.rule(d).name(),
            closed.rule(d).name()
        );
    }
    let _ = writeln!(
        s,
        "| `session` | `{}` | `{}` | `{}` |",
        Permission::SessionControl.name(),
        open.session.name(),
        closed.session.name()
    );
    s
}

// -------------------------------------------------------------------------------------------------
// Capabilities
// -------------------------------------------------------------------------------------------------

fn actions() -> String {
    let mut s = header(
        "Actions",
        "Every action a plugin asks for by name (`act.request`, which the Lua functions of the \
         same names call), with the API version that added it: a plugin that declares an older \
         version is told there is no such action, as an older host would tell it. A name not \
         here is no action. What each sends, what settles it and its domain are in \
         [actions.md](../actions.md); the movements (`nav.*`) in [nav.md](../nav.md); the \
         pre-game ones (`session.*`) in [pregame.md](../pregame.md); `net.fetch` in \
         [peers.md](../peers.md); `services.call` in [services.md](../services.md); `files.import` \
         in [api.md](../api.md).",
    );
    s.push_str("\n| action | added in |\n|---|---|\n");
    for (name, since) in schema::ACTIONS {
        let _ = writeln!(s, "| `{name}` | {} |", added_in(*since));
    }
    s
}

fn capabilities() -> String {
    let mut s = header(
        "Host capabilities",
        "Every capability a host may offer. A plugin lists the ones it cannot run without in \
         `capabilities.required` (a host without one refuses to load it) and the ones it uses when \
         they are there in `capabilities.optional`, checking them at run time with \
         `host.has(name)` (an optional one the host does not know is left out, and `host.has` \
         answers false for it). \
         Which host offers which is in the [README](../README.md#host-capabilities). A host that \
         draws nothing (a headless or a terminal client) offers none of those that need the game \
         drawn, and every other one may be offered without drawing. `core` needs nothing drawn: a \
         host that draws nothing may still offer the declared windows (`ui.window`, `ui.hud`) as \
         `kept`, holding what a plugin sets and answering its reads, and that counts. The events a \
         capability brings are those a host that offers it lets a plugin hear; a host withholds \
         no event from a plugin for not listing the capability, and `session.login` reaches every \
         plugin, whatever its host offers.",
    );
    s.push_str(
        "\n| capability | what it is | the events it brings | needs the game drawn | added in |\n|---|---|---|---|---|\n",
    );
    for c in HostCapability::ALL {
        let events: Vec<String> = c.events().iter().map(|e| format!("`{e}`")).collect();
        let _ = writeln!(
            s,
            "| `{}` | {} | {} | {} | {} |",
            c.name(),
            c.description(),
            events.join(", "),
            if c.needs_drawing() { "yes" } else { "" },
            added_in(c.since())
        );
    }
    s
}

/// The API version that added an item, as the reference says it ([`ApiVersion::added_in`]).
fn added_in(v: ApiVersion) -> String {
    v.added_in()
}

// -------------------------------------------------------------------------------------------------
// UI nodes
// -------------------------------------------------------------------------------------------------

fn ui_nodes() -> String {
    let mut s = header(
        "UI node kinds",
        &format!(
            "Every kind of node a declared window or HUD is built from, with the properties each \
             takes and the type of value each property holds. [ui.md](../ui.md) is how windows are \
             declared, changed and closed, and the events they raise.\n\n\
             Every node may also have an `id`, a string unique within its window; a node that holds \
             others lists them as its children. A declaration or a property change that breaks a \
             rule is refused with the rule. A window holds at most {} nodes, at most {} deep, and a \
             list at most {} rows; one text at most {} characters, a window's text at most {} KiB \
             all told, and a canvas at most {} draw commands. `width` and `height` are a node's \
             natural size, in character cells across and lines down (a list's height in rows, a \
             canvas's and a chart's size in its own pixels); `grow`, the least and most sizes \
             and a container's `gap`, `align` and `justify` share a window's room out as \
             [ui.md](../ui.md#layout) says. A HUD holds no {}: its only controls are buttons, \
             toggles and lists.",
            ui::MAX_NODES,
            ui::MAX_DEPTH,
            ui::MAX_LIST_ROWS,
            ui::MAX_TEXT,
            ui::MAX_TREE_TEXT / 1024,
            dereth_plugin_api::draw::MAX_COMMANDS,
            {
                let kinds: Vec<String> = NodeKind::ALL
                    .iter()
                    .filter(|k| !k.in_hud())
                    .map(|k| format!("`{}`", k.name()))
                    .collect();
                kinds.join(", ")
            }
        ),
    );
    s.push_str("\n| kind | holds nodes | properties |\n|---|---|---|\n");
    for k in NodeKind::ALL {
        let props: Vec<String> = k
            .properties()
            .iter()
            .map(|(n, _)| format!("`{n}`"))
            .collect();
        let _ = writeln!(
            s,
            "| [`{}`](#{}) | {} | {} |",
            k.name(),
            k.name(),
            if k.is_container() { "yes" } else { "no" },
            if props.is_empty() {
                "none".to_owned()
            } else {
                props.join(", ")
            }
        );
    }
    for k in NodeKind::ALL {
        let _ = write!(s, "\n## {}\n\n{}\n", k.name(), k.description());
        let props = k.properties();
        if props.is_empty() {
            s.push_str("\nNo properties.\n");
            continue;
        }
        s.push_str("\n| property | takes |\n|---|---|\n");
        for (name, ty) in props {
            let _ = writeln!(s, "| `{name}` | {} |", cell(&ty));
        }
    }
    s
}

// -------------------------------------------------------------------------------------------------
// Limits
// -------------------------------------------------------------------------------------------------

/// One row of the limits page: the limit's name, its value and what it bounds.
type Limit = (&'static str, String, &'static str);

fn bytes(n: usize) -> String {
    if n >= 1 << 20 && n.is_multiple_of(1 << 20) {
        format!("{} MiB", n >> 20)
    } else if n >= 1 << 10 && n.is_multiple_of(1 << 10) {
        format!("{} KiB", n >> 10)
    } else {
        format!("{n} bytes")
    }
}

/// One group of the limits page: its heading and its rows.
fn group(s: &mut String, heading: &str, rows: &[Limit]) {
    let _ = write!(
        s,
        "\n## {heading}\n\n| limit | value | what it bounds |\n|---|---|---|\n"
    );
    for (name, value, what) in rows {
        let _ = writeln!(s, "| {name} | {} | {} |", cell(value), cell(what));
    }
}

fn limits() -> String {
    use dereth_plugin_host::{actions, calls, nav, net, overlay, package, pattern, peers, session};
    let mut s = header(
        "Limits",
        "The numbers the host holds every plugin to, from the host's own constants. Each is \
         described where it applies: the sandbox in the [README](../README.md#how-a-plugin-runs), \
         actions in [actions.md](../actions.md), the rate ceilings in \
         [permissions.md](../permissions.md#rate-ceilings).",
    );
    let lim = Limits::default();
    let secs = |v: f64| format!("{v} s");
    let types: Vec<String> = package::ALLOWED_EXTENSIONS
        .iter()
        .map(|e| format!("`.{e}`"))
        .collect();
    group(
        &mut s,
        "The VM",
        &[
            (
                "memory",
                bytes(lim.memory_bytes),
                "the most memory one plugin's VM may hold (the host's default)",
            ),
            (
                "time budget",
                format!("{} ms", lim.call_budget_ms),
                "how long one entry (loading, or delivering one event) may run before it is \
                 stopped (the host's default)",
            ),
            (
                "compiled work",
                format!("{} units per ms", dereth_plugin_wasm::FUEL_PER_MS),
                "a compiled plugin's budget, counted in function entries and loop iterations, \
                 the same on every host",
            ),
        ],
    );
    group(
        &mut s,
        "Packages",
        &[
            (
                "files",
                package::MAX_FILES.to_string(),
                "the most files one package may hold",
            ),
            (
                "size",
                bytes(package::MAX_BYTES),
                "the most bytes one package may hold, unpacked",
            ),
            (
                "file types",
                types.join(", "),
                "the only file extensions a package may hold",
            ),
        ],
    );
    group(
        &mut s,
        "Output, tasks and stores",
        &[
            (
                "printed lines",
                format!("{} a frame", calls::PRINTS_PER_FRAME),
                "local chat lines one plugin may print in one frame (`chat.print` and `print`)",
            ),
            (
                "printed lines kept",
                format!("{} lines", dereth_plugin_host::slot::CONSOLE_LINES),
                "the lines of what a plugin printed (and its errors) the host keeps",
            ),
            (
                "timer period",
                format!("{} ms", calls::MIN_PERIOD_MS),
                "the shortest period of a repeating timer",
            ),
            (
                "store",
                bytes(calls::SCOPE_QUOTA),
                "the most one store scope may hold, as JSON",
            ),
            (
                "patterns",
                pattern::CACHE.to_string(),
                "regular expressions one plugin keeps compiled; the oldest is dropped past it",
            ),
        ],
    );
    group(
        &mut s,
        "Actions",
        &[
            (
                "activation",
                secs(actions::ACTIVATION_SECS),
                "how long a player's gesture makes the plugin's actions interactive",
            ),
            (
                "queue wait",
                secs(actions::QUEUE_WAIT_SECS),
                "the longest an action waits for its turn before it fails as `busy`",
            ),
            (
                "queued",
                actions::MAX_QUEUED.to_string(),
                "the most actions one plugin may have queued",
            ),
            (
                "appraisals",
                format!("{} a second", actions::APPRAISALS_PER_SECOND),
                "the most appraisals one plugin may ask for",
            ),
            (
                "file requests",
                "1".to_owned(),
                "the file requests one plugin may have waiting for the player",
            ),
            (
                "after a refusal",
                secs(dereth_plugin_host::import::REFUSED_WAIT),
                "how long a plugin's next file request waits after the player refuses one, doubling with each refusal",
            ),
            (
                "refusals",
                dereth_plugin_host::import::REFUSALS.to_string(),
                "the refusals in a session after which a plugin is asked for no more files until it is reloaded",
            ),
        ],
    );
    group(
        &mut s,
        "Sight and routes",
        &[
            (
                "lines of sight",
                format!("{} a frame", dereth_plugin_host::sights::SIGHTS_PER_FRAME),
                "the most lines of sight one plugin may test, `nav.sight` and `nav.sights` together; past them a target answers busy",
            ),
            (
                "targets",
                dereth_plugin_host::sights::TARGETS_PER_CALL.to_string(),
                "the most targets one `nav.sights` call may look at",
            ),
            (
                "near",
                format!("{} m", dereth_plugin_host::calls::MAX_NEAR),
                "the farthest from its target `nav.path`'s `near` may ask a route to end",
            ),
            (
                "straight walk",
                format!(
                    "{} m, {} lines of sight",
                    dereth_plugin_host::sights::MAX_WALK,
                    dereth_plugin_host::sights::WALK_COST
                ),
                "the longest straight walk `nav.walkable` looks along, and what one costs of the frame's lines of sight",
            ),
            (
                "place to stand",
                format!(
                    "{} m, at most {} m",
                    dereth_plugin_host::sights::DEFAULT_WITHIN,
                    dereth_plugin_host::sights::MAX_WITHIN
                ),
                "how far from a place `nav.stand` looks for one to stand, unless asked otherwise, and at most",
            ),
            (
                "ray",
                format!(
                    "{} m to {} m",
                    dereth_plugin_host::sights::MIN_RAY_RADIUS,
                    dereth_plugin_host::sights::MAX_RAY_RADIUS
                ),
                "the radius of the sphere `nav.ray` sweeps",
            ),
            (
                "shot",
                format!(
                    "{} m, {} m/s",
                    dereth_plugin_host::sights::MAX_SHOT,
                    dereth_plugin_host::sights::MAX_SHOT_SPEED
                ),
                "the farthest a shot `nav.shot` looks along the ground, and its fastest launch",
            ),
            (
                "shot's parts",
                format!(
                    "about {} m, {} to {}",
                    dereth_plugin_host::sights::SHOT_SEGMENT,
                    dereth_plugin_host::sights::MIN_SHOT_SEGMENTS,
                    dereth_plugin_host::sights::MAX_SHOT_SEGMENTS
                ),
                "the parts a shot's flight is swept in, each a line of sight of the frame's budget",
            ),
            (
                "rooms",
                "1".to_owned(),
                "the `nav.rooms` a plugin may wait on at once",
            ),
            (
                "known places",
                format!(
                    "{} a page, at most {}",
                    dereth_plugin_host::calls::LIST_PAGE,
                    dereth_plugin_host::calls::LIST_MOST
                ),
                "the entries `nav.known_places` and `nav.known_portals` answer an ask that narrows nothing, unless its `limit` says, and the most any ask of them answers",
            ),
        ],
    );
    group(
        &mut s,
        "UI and markers",
        &[
            (
                "nodes",
                ui::MAX_NODES.to_string(),
                "the most nodes one window may hold",
            ),
            (
                "depth",
                ui::MAX_DEPTH.to_string(),
                "the deepest a window's tree may be",
            ),
            (
                "list rows",
                ui::MAX_LIST_ROWS.to_string(),
                "the most rows one list may hold",
            ),
            (
                "text",
                format!("{} characters", ui::MAX_TEXT),
                "the most one text may hold: a property, an entry of a list, a cell, a drawing's words",
            ),
            (
                "window text",
                format!("{} KiB", ui::MAX_TREE_TEXT / 1024),
                "the most text one window may hold, all its nodes' together",
            ),
            (
                "canvas commands",
                dereth_plugin_api::draw::MAX_COMMANDS.to_string(),
                "the most draw commands one canvas may hold",
            ),
            (
                "picture",
                format!(
                    "{} by {} pixels",
                    dereth_plugin_host::pictures::MAX_SIDE,
                    dereth_plugin_host::pictures::MAX_SIDE
                ),
                "the largest picture kept, from the package or fetched",
            ),
            (
                "pictures",
                format!(
                    "{} MiB",
                    dereth_plugin_host::pictures::MAX_DECODED / (1024 * 1024)
                ),
                "the most one plugin's pictures may take, decoded",
            ),
            (
                "markers",
                overlay::MAX_MARKERS.to_string(),
                "the most markers one plugin may keep",
            ),
            (
                "map points",
                overlay::MAX_POINTS.to_string(),
                "the most points one map marker or path may hold, listed or packed",
            ),
        ],
    );
    group(
        &mut s,
        "Movement and the session",
        &[
            (
                "turn",
                format!("{}°", nav::TURN_TOLERANCE),
                "how far off the target's bearing a move to may be and still turn as it runs; beyond it, it stops and turns in place",
            ),
            (
                "turn again",
                secs(nav::TURN_RETRY_SECS),
                "how long a turn is given to finish before it is asked for again (at once, when it stands still short of its heading)",
            ),
            (
                "player first",
                secs(nav::PLAYER_YIELD_SECS),
                "after the player moves the character, how long a movement no gesture asked for is refused (`player_moving`)",
            ),
            (
                "stuck",
                secs(nav::STUCK_SECS),
                "without coming half a metre closer, a move fails as `stuck`",
            ),
            (
                "slowest pace",
                format!("{} m/s", nav::SLOWEST_PACE),
                "a move slower than this fails as `timeout`",
            ),
            (
                "lost",
                secs(nav::LOST_SECS),
                "a followed object out of sight this long fails the follow as `lost`",
            ),
            ("face", secs(nav::FACE_SECS), "how long a face may take"),
            (
                "entry",
                secs(session::ENTER_SECS),
                "how long entering the world may take",
            ),
            (
                "log-off",
                secs(session::LOGOFF_SECS),
                "how long a log-off may take",
            ),
        ],
    );
    group(
        &mut s,
        "Other clients and the network",
        &[
            (
                "peer message",
                bytes(peers::MAX_MESSAGE),
                "the most one message's data may take, as JSON",
            ),
            (
                "peer sends",
                format!("{} a second", peers::SENDS_PER_SECOND),
                "the most messages one plugin may send",
            ),
            (
                "requests",
                net::IN_FLIGHT.to_string(),
                "the most HTTPS requests one plugin may have outstanding",
            ),
            (
                "answer",
                bytes(net::MAX_BODY),
                "the most bytes an HTTPS answer's body may hold",
            ),
        ],
    );
    s
}
