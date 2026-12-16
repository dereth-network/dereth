//! The JSON forms of what the fixture's frames carry: a step, what a case produced, and a host's
//! description, as `docs/plugins/conformance.md` gives them; and the plugin interface's values
//! they cross the connection as.

use std::collections::BTreeMap;

use dereth_plugin_api::Value as Wire;
use serde_json::{json, Map, Value};

use crate::case::Step;
use crate::outcome::{Author, Event, EventKind, Outcome, Printed};
use crate::run::{Clock, Description};
use crate::version::Version;

fn bad(what: &str) -> String {
    format!("a malformed {what}")
}

/// A JSON value as the connection carries it.
#[must_use]
pub fn to_wire(v: &Value) -> Wire {
    match v {
        Value::Null => Wire::Nil,
        Value::Bool(b) => Wire::Bool(*b),
        Value::Number(n) => n
            .as_i64()
            .map_or_else(|| Wire::Num(n.as_f64().unwrap_or(0.0)), Wire::Int),
        Value::String(s) => Wire::Str(s.clone()),
        Value::Array(l) => Wire::List(l.iter().map(to_wire).collect()),
        Value::Object(m) => Wire::Map(m.iter().map(|(k, e)| (k.clone(), to_wire(e))).collect()),
    }
}

/// A value the connection carried, as JSON; bytes are `null`, as JSON has none.
#[must_use]
pub fn from_wire(v: &Wire) -> Value {
    match v {
        Wire::Nil | Wire::Bytes(_) => Value::Null,
        Wire::Bool(b) => Value::Bool(*b),
        Wire::Int(i) => Value::from(*i),
        Wire::Num(n) => Value::from(*n),
        Wire::Str(s) => Value::String(s.clone()),
        Wire::List(l) => Value::Array(l.iter().map(from_wire).collect()),
        Wire::Map(m) => Value::Object(m.iter().map(|(k, e)| (k.clone(), from_wire(e))).collect()),
    }
}

/// A JSON object as the connection carries it.
#[must_use]
pub fn map_to_wire(m: &Map<String, Value>) -> Wire {
    to_wire(&Value::Object(m.clone()))
}

/// A step as a frame carries it: `{ after, kind, args }`.
#[must_use]
pub fn step_json(step: &Step) -> Value {
    json!({ "after": step.after, "kind": step.kind, "args": step.args })
}

/// A step from its frame form, taken by `side`.
///
/// # Errors
/// It is not a step.
pub fn step_of(v: &Value, side: crate::case::Side) -> Result<Step, String> {
    Ok(Step {
        after: v.get("after").and_then(Value::as_f64).unwrap_or(0.0),
        side,
        kind: v
            .get("kind")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("step, naming no kind"))?
            .to_owned(),
        args: v
            .get("args")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default(),
    })
}

/// What a case produced, as a frame carries it.
#[must_use]
pub fn outcome_json(o: &Outcome) -> Value {
    let printed: Vec<Value> = o
        .printed
        .iter()
        .map(|p| {
            let by = match &p.by {
                Author::Plugin(id) => Value::from(id.as_str()),
                Author::Host => Value::from("host"),
            };
            json!({ "by": by, "text": p.text })
        })
        .collect();
    let events: Vec<Value> = o
        .events
        .iter()
        .map(|e| json!({ "kind": e.kind.name(), "plugin": e.plugin, "detail": e.detail }))
        .collect();
    json!({
        "status": o.status,
        "console": o.console,
        "printed": printed,
        "events": events,
        "hidden": o.hidden,
        "sent": o.sent,
        "moves": o.moves,
        "bar": o.bar,
        "copied": o.copied,
        "keys": o.keys,
        "played": o.played,
        "overlays": o.overlays,
        "ui": o.ui,
        "layout": o.layout,
        "immediate": o.immediate,
        "place": o.place.map(|(ns, ew)| json!([ns, ew])),
    })
}

/// What a case produced, from its frame form.
///
/// # Errors
/// A printed line names no author, or an event no kind the conformance page names.
pub fn outcome_of(v: &Value) -> Result<Outcome, String> {
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let lines = |k: &str| -> Vec<String> {
        v.get(k)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|l| l.as_str().unwrap_or_default().to_owned())
            .collect()
    };
    let mut printed = Vec::new();
    for p in v
        .get("printed")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let by = match p.get("by").and_then(Value::as_str) {
            Some("host") => Author::Host,
            Some(id) => Author::Plugin(id.to_owned()),
            None => return Err(bad("printed line, naming no one who printed it")),
        };
        printed.push(Printed {
            by,
            text: p
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        });
    }
    let mut events = Vec::new();
    for e in v
        .get("events")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let kind = e
            .get("kind")
            .and_then(Value::as_str)
            .and_then(EventKind::parse)
            .ok_or_else(|| bad("event, of no kind the conformance page names"))?;
        events.push(Event {
            kind,
            plugin: e
                .get("plugin")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            detail: e.get("detail").and_then(Value::as_str).map(str::to_owned),
        });
    }
    let place = v
        .get("place")
        .and_then(Value::as_array)
        .and_then(|p| Some((p.first()?.as_f64()?, p.get(1)?.as_f64()?)));
    Ok(Outcome {
        status: text("status"),
        console: lines("console"),
        printed,
        events,
        hidden: lines("hidden"),
        sent: lines("sent"),
        moves: lines("moves"),
        bar: lines("bar"),
        copied: lines("copied"),
        keys: lines("keys"),
        played: lines("played"),
        overlays: text("overlays"),
        ui: text("ui"),
        layout: text("layout"),
        immediate: text("immediate"),
        place,
    })
}

/// A host's description, as a frame carries it.
#[must_use]
pub fn description_json(d: &Description) -> Value {
    json!({
        "host": d.host,
        "version": d.version,
        "api": d.api.to_string(),
        "game": d.game,
        "profiles": d.profiles,
        "capabilities": d.capabilities,
        "extensions": d.extensions,
        "needs": d.needs,
        "clock": d.clock.name(),
    })
}

/// A host's description, from its frame form.
///
/// # Errors
/// It names no API version.
pub fn description_of(v: &Value) -> Result<Description, String> {
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let names = |k: &str| -> Vec<String> {
        v.get(k)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    let extensions: BTreeMap<String, u32> = v
        .get("extensions")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), u32::try_from(v.as_u64()?).ok()?)))
        .collect();
    Ok(Description {
        host: text("host"),
        version: text("version"),
        api: v
            .get("api")
            .and_then(Value::as_str)
            .and_then(Version::parse)
            .ok_or_else(|| bad("description, naming no API version"))?,
        game: text("game"),
        profiles: names("profiles"),
        capabilities: names("capabilities"),
        extensions,
        needs: names("needs"),
        clock: match v.get("clock").and_then(Value::as_str) {
            None => Clock::Virtual,
            Some(name) => {
                Clock::parse(name).ok_or_else(|| format!("no clock {name:?}: virtual or real"))?
            }
        },
    })
}
