//! The JSON Schema of every frame, generated from the API's schema as its WIT and Luau files are:
//! one shape for each message, and for `call` one shape for each host operation, its arguments
//! named and typed and its answer given as `x-result` (a `result.<op>` definition where the API's
//! schema declares what the operation answers). An SDK in another language is generated from it,
//! or checks its frames against it.

use dereth_plugin_api::schema::events::{self as ev, EventDef, Field, Need, Shape};
use dereth_plugin_api::schema::{results, Op, Ty};
use dereth_plugin_api::{Game, Value};

use crate::negotiate::{FEEDS, PROTOCOL};

fn obj() -> Value {
    Value::map()
}

fn ty(t: &str) -> Value {
    obj().with("type", t)
}

fn strs(items: &[&str]) -> Value {
    Value::List(items.iter().map(|s| Value::from(*s)).collect())
}

fn whole() -> Value {
    ty("integer").with("minimum", 0)
}

/// An object with these properties, `t` fixed to `t`, the `required` ones required.
fn message(t: &str, doc: &str, props: Vec<(&str, Value)>, required: &[&str]) -> Value {
    let mut p = obj().with("t", obj().with("const", t));
    for (k, v) in props {
        p = p.with(k, v);
    }
    let mut req = vec!["t"];
    req.extend_from_slice(required);
    ty("object")
        .with("description", doc)
        .with("properties", p)
        .with("required", strs(&req))
}

fn reference(name: &str) -> Value {
    obj().with("$ref", format!("#/$defs/{name}"))
}

/// The JSON Schema of an event's data shape. A map's schema is open: a later API version may add
/// fields.
fn shape_json(s: &Shape) -> Value {
    match s {
        Shape::Bool => ty("boolean"),
        Shape::Int => ty("integer"),
        Shape::Num => ty("number"),
        Shape::Str => ty("string"),
        Shape::Any => obj().with("description", "any JSON value"),
        Shape::Bytes => reference("blob"),
        Shape::Nil => ty("null"),
        Shape::Opt(inner) => obj().with("anyOf", Value::List(vec![shape_json(inner), ty("null")])),
        Shape::Words(words) => ty("string").with("enum", strs(words)),
        Shape::Either(shapes) => obj().with(
            "anyOf",
            Value::List(shapes.iter().map(shape_json).collect()),
        ),
        Shape::List(inner) => ty("array").with("items", shape_json(inner)),
        Shape::Dict(inner) => ty("object").with("additionalProperties", shape_json(inner)),
        Shape::Record(fields) | Shape::Open(fields) => fields_json(&[fields], None),
        Shape::Union(u) => {
            let variants = u
                .variants
                .iter()
                .map(|v| {
                    let mut t = fields_json(&[u.common, v.fields], Some((u.tag, v.word)));
                    if !v.doc.is_empty() {
                        t = t.with("description", ev::plain(v.doc));
                    }
                    t
                })
                .collect();
            ty("object")
                .with("properties", obj().with(u.tag, ty("string")))
                .with("required", strs(&[u.tag]))
                .with("oneOf", Value::List(variants))
        }
        Shape::Named(n) => reference(&format!("shape.{}", n.name)),
    }
}

/// An open object of these fields, its tag fixed to a word when given.
fn fields_json(parts: &[&[Field]], tag: Option<(&str, &str)>) -> Value {
    let mut props = obj();
    let mut required: Vec<&str> = Vec::new();
    if let Some((k, w)) = tag {
        props = props.with(k, obj().with("const", w));
        required.push(k);
    }
    for f in parts.iter().flat_map(|p| p.iter()) {
        let mut v = shape_json(&f.shape);
        if !f.doc.is_empty() {
            v = v.with("description", ev::plain(f.doc));
        }
        props = props.with(f.name, v);
        if f.need == Need::Always {
            required.push(f.name);
        }
    }
    ty("object")
        .with("properties", props)
        .with("required", strs(&required))
}

/// The definition name of an event's data.
fn event_def_name(e: &EventDef) -> String {
    format!("event.{}", e.name)
}

/// The events' definitions: one for each event's data and each shared shape, and `event`, the
/// name and data of any event, one entry for each.
fn event_defs(game: Game, mut defs: Value) -> Value {
    for n in game.event_shapes() {
        defs = defs.with(
            &format!("shape.{}", n.name),
            shape_json(&n.shape).with("description", ev::plain(n.doc)),
        );
    }
    let mut entries = Vec::new();
    let all = game.events().chain(ev::INTERNAL).chain(game.stream());
    for e in all {
        let mut data = shape_json(&e.data);
        if !e.doc.is_empty() {
            data = data.with("description", ev::plain(e.doc));
        }
        defs = defs.with(&event_def_name(e), data);
        let name = if e.name == "messages.<name>" {
            ty("string").with("pattern", "^messages\\.").with(
                "not",
                obj().with(
                    "enum",
                    strs(&["messages.raw.received", "messages.raw.sent"]),
                ),
            )
        } else {
            obj().with("const", e.name)
        };
        entries.push(
            obj()
                .with(
                    "properties",
                    obj()
                        .with("event", name)
                        .with("data", reference(&event_def_name(e))),
                )
                .with("x-heard", e.heard.word()),
        );
    }
    entries.push(
        obj()
            .with("description", "an extension namespace's event")
            .with(
                "properties",
                obj().with("event", ty("string").with("pattern", "^x-[a-z0-9-]+\\.")),
            ),
    );
    defs.with(
        "event",
        ty("object")
            .with(
                "description",
                "an event: its name, and its data as the table a Lua handler receives",
            )
            .with("properties", obj().with("event", ty("string")))
            .with("required", strs(&["event"]))
            .with("oneOf", Value::List(entries)),
    )
}

/// A parameter's or a result's type as JSON Schema.
fn json_ty(t: Ty) -> Value {
    match t {
        Ty::Bool => ty("boolean"),
        Ty::Int => ty("integer"),
        Ty::Num => ty("number"),
        Ty::Str => ty("string"),
        Ty::Value => obj().with("description", "any JSON value"),
        Ty::Bytes => reference("blob"),
        Ty::Opt(inner) => obj().with("anyOf", Value::List(vec![json_ty(*inner), ty("null")])),
    }
}

/// The definition name of what an operation answers.
fn result_def_name(op: &Op) -> String {
    format!("result.{}", op.name)
}

/// The definitions of what `game`'s operations answer, where the schema declares it, and of the
/// shapes they share.
fn result_defs(game: Game, mut defs: Value) -> Value {
    if !game.declares_results() {
        return defs;
    }
    for n in results::NAMED {
        defs = defs.with(
            &format!("shape.{}", n.name),
            shape_json(&n.shape).with("description", ev::plain(n.doc)),
        );
    }
    for op in game.ops() {
        if let Some(shape) = game.result_shape(op) {
            defs = defs.with(
                &result_def_name(op),
                shape_json(shape).with("description", op.doc),
            );
        }
    }
    defs
}

fn op_call(game: Game, op: &Op) -> Value {
    let mut props = obj();
    let mut required = Vec::new();
    for p in op.params {
        props = props.with(p.name, json_ty(p.ty));
        if !matches!(p.ty, Ty::Opt(_)) {
            required.push(p.name);
        }
    }
    let args = ty("object")
        .with("properties", props)
        .with("required", strs(&required))
        .with("additionalProperties", false);
    obj()
        .with("description", op.doc)
        .with(
            "properties",
            obj()
                .with("op", obj().with("const", op.name))
                .with("args", args),
        )
        .with(
            "x-result",
            match game.result_shape(op) {
                Some(_) => reference(&result_def_name(op)),
                None => op.result.map_or_else(|| ty("null"), json_ty),
            },
        )
}

/// The JSON Schema of `game`'s frames.
#[must_use]
pub fn frames(game: Game) -> String {
    let blob = ty("object")
        .with(
            "description",
            "a byte attachment of the same frame, by its index from 0",
        )
        .with("properties", obj().with("$blob", whole()))
        .with("required", strs(&["$blob"]))
        .with("additionalProperties", false);
    let failure = ty("object")
        .with(
            "properties",
            obj()
                .with(
                    "kind",
                    obj().with(
                        "enum",
                        strs(&["unknown", "bad_args", "failed", "unavailable", "late"]),
                    ),
                )
                .with("text", ty("string")),
        )
        .with("required", strs(&["kind", "text"]));
    let ops: Vec<Value> = game.ops().map(|op| op_call(game, op)).collect();
    let extension_op = obj()
        .with("description", "an extension namespace's operation")
        .with(
            "properties",
            obj().with("op", ty("string").with("pattern", "^x-[a-z0-9-]+\\.")),
        );
    let mut call_shapes = ops;
    call_shapes.push(extension_op);
    let call = message(
        "call",
        "plugin to host: a host operation; in-frame, inside entry `entry`",
        vec![
            ("id", whole()),
            ("entry", whole()),
            ("op", ty("string")),
            ("args", ty("object")),
        ],
        &["id", "op", "args"],
    )
    .with("oneOf", Value::List(call_shapes));
    let names = [
        "hello",
        "welcome",
        "refused",
        "init",
        "deliver",
        "call",
        "result",
        "done",
        "over",
        "frame",
        "frame-done",
        "bye",
        "extension",
    ];
    let defs = obj()
        .with("blob", blob)
        .with("failure", failure)
        .with(
            "hello",
            message(
                "hello",
                "plugin to host, first: the versions it speaks, its token, its mode and manifest",
                vec![
                    ("protocol", ty("array").with("items", whole())),
                    ("token", ty("string")),
                    ("mode", obj().with("enum", strs(&["in-frame", "mirror", "fixture"]))),
                    ("plugin", ty("object")),
                    (
                        "feeds",
                        ty("array").with(
                            "items",
                            obj().with(
                                "anyOf",
                                Value::List(vec![
                                    obj().with("enum", strs(FEEDS)),
                                    ty("string").with("pattern", "^x-"),
                                ]),
                            ),
                        ),
                    ),
                    ("pace", obj().with("enum", strs(&["free", "lockstep"]))),
                    ("sdk", ty("object")),
                ],
                &["protocol"],
            ),
        )
        .with(
            "welcome",
            message(
                "welcome",
                "host to plugin: the version chosen, and what the host backs",
                vec![
                    ("protocol", obj().with("const", PROTOCOL)),
                    ("api", ty("string")),
                    ("game", ty("string")),
                    ("host", ty("object")),
                    ("plugin", ty("object")),
                    (
                        "capabilities",
                        ty("object").with(
                            "additionalProperties",
                            obj().with(
                                "anyOf",
                                Value::List(vec![
                                    obj().with("enum", strs(&["full", "kept"])),
                                    ty("object").with(
                                        "properties",
                                        obj().with("kept", ty("array").with("items", ty("string"))),
                                    ),
                                ]),
                            ),
                        ),
                    ),
                    (
                        "ops",
                        obj().with(
                            "anyOf",
                            Value::List(vec![
                                obj().with("const", "all"),
                                ty("array").with("items", ty("string")),
                            ]),
                        ),
                    ),
                    ("unavailable", ty("array").with("items", ty("string"))),
                    (
                        "extensions",
                        ty("object")
                            .with(
                                "propertyNames",
                                obj().with("pattern", "^x-[a-z][a-z0-9]*\\.[a-z][a-z0-9_]*$"),
                            )
                            .with("additionalProperties", ty("integer").with("minimum", 1)),
                    ),
                    ("feeds", ty("array").with("items", ty("string"))),
                    ("facts", ty("array").with("items", ty("string"))),
                    ("limits", ty("object")),
                    ("mode", ty("string")),
                    ("pace", ty("string")),
                    (
                        "session",
                        obj().with("enum", strs(&["none", "pregame", "world"])),
                    ),
                ],
                &["protocol", "api", "game", "host", "capabilities", "ops"],
            ),
        )
        .with(
            "refused",
            message(
                "refused",
                "host to plugin: the hello is refused",
                vec![("reason", ty("string"))],
                &["reason"],
            ),
        )
        .with(
            "init",
            message(
                "init",
                "host to plugin: the load's entry",
                vec![("entry", whole())],
                &["entry"],
            ),
        )
        .with(
            "deliver",
            message(
                "deliver",
                "host to plugin: an event's entry, with the data a Lua handler receives",
                vec![("entry", whole()), ("event", ty("string")), ("data", obj())],
                &["entry", "event"],
            )
            .with("allOf", Value::List(vec![reference("event")])),
        )
        .with("call", call)
        .with(
            "result",
            message(
                "result",
                "host to plugin: a call's answer (`ok`, as its operation's `x-result` gives it), or why it failed",
                vec![
                    ("id", whole()),
                    ("ok", obj()),
                    ("err", reference("failure")),
                ],
                &["id"],
            ),
        )
        .with(
            "done",
            message(
                "done",
                "plugin to host: the entry finished, with what it answers or its error",
                vec![
                    ("entry", whole()),
                    ("value", obj()),
                    ("error", ty("string")),
                ],
                &["entry"],
            ),
        )
        .with(
            "over",
            message(
                "over",
                "host to plugin: the entry ran past its budget",
                vec![("entry", whole())],
                &["entry"],
            ),
        )
        .with(
            "frame",
            message(
                "frame",
                "host to plugin, mirror mode: one host frame's messages, events and facts",
                vec![
                    ("n", whole()),
                    (
                        "messages",
                        ty("array").with(
                            "items",
                            ty("object")
                                .with(
                                    "properties",
                                    obj()
                                        .with(
                                            "dir",
                                            obj().with("enum", strs(&["received", "sent"])),
                                        )
                                        .with("data", reference("blob")),
                                )
                                .with("required", strs(&["dir", "data"])),
                        ),
                    ),
                    ("events", ty("array").with("items", reference("event"))),
                    ("facts", ty("object")),
                    ("more", ty("boolean")),
                    ("snapshot", ty("boolean")),
                ],
                &["n", "messages", "events", "facts"],
            ),
        )
        .with(
            "frame-done",
            message(
                "frame-done",
                "plugin to host, lockstep: the frame is handled",
                vec![("n", whole())],
                &["n"],
            ),
        )
        .with(
            "bye",
            message(
                "bye",
                "host to plugin: the plugin is unloaded",
                vec![("reason", ty("string"))],
                &[],
            ),
        )
        .with(
            "extension",
            ty("object")
                .with("description", "an extension namespace's message")
                .with(
                    "properties",
                    obj().with("t", ty("string").with("pattern", "^x-")),
                )
                .with("required", strs(&["t"])),
        );
    let defs = result_defs(game, event_defs(game, defs));
    let doc = obj()
        .with("$schema", "https://json-schema.org/draft/2020-12/schema")
        .with(
            "title",
            format!(
                "The frames of the plugin contract's socket binding, protocol {PROTOCOL}, for {}",
                game.name()
            ),
        )
        .with(
            "oneOf",
            Value::List(names.iter().map(|n| reference(n)).collect()),
        )
        .with("$defs", defs);
    let mut out = String::new();
    pretty(&doc, 0, &mut out);
    out.push('\n');
    out
}

/// `v` as JSON, two spaces an indent, an object's keys in order.
fn pretty(v: &Value, depth: usize, out: &mut String) {
    let pad = |d: usize| "  ".repeat(d);
    match v {
        Value::List(l) if !l.is_empty() => {
            out.push_str("[\n");
            for (i, e) in l.iter().enumerate() {
                out.push_str(&pad(depth + 1));
                pretty(e, depth + 1, out);
                out.push_str(if i + 1 < l.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(depth));
            out.push(']');
        }
        Value::Map(m) if !m.is_empty() => {
            out.push_str("{\n");
            for (i, (k, e)) in m.iter().enumerate() {
                out.push_str(&pad(depth + 1));
                out.push_str(&Value::from(k.as_str()).to_json());
                out.push_str(": ");
                pretty(e, depth + 1, out);
                out.push_str(if i + 1 < m.len() { ",\n" } else { "\n" });
            }
            out.push_str(&pad(depth));
            out.push('}');
        }
        other => out.push_str(&other.to_json()),
    }
}
