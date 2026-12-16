//! What a host's conformance fixture does with its plugin host (`docs/plugins/conformance.md`):
//! a case's package made from the files the runner sends, a player's step on the plugins' windows
//! and keys, and what the case produced, written as the runner reads it. Every host that serves the
//! runner over the plugin connection with its plugin host does these the same way here; the
//! world, the clock and the chat are each host's own.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use dereth_plugin_api::Value;

use crate::notes::Note;
use crate::{Package, PluginHost, UiInput};

/// What became of a player's step: taken on the plugin host, or a line the player typed, which
/// the host's own chat bar takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    Done,
    Say(String),
}

/// Why a step was not taken: a kind this host does not take, as a case's needs name it
/// (`input.canvas`), or a step it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepError {
    Unsupported(String),
    Failed(String),
}

/// The package a `plugin.load` request carries: named by its folder's name (one name, which names
/// a script with no manifest), each file at its path inside it, its bytes.
///
/// # Errors
/// The name is no single folder's, or a file lies outside the package's folder or has no bytes.
pub fn package_of(fields: &Value) -> Result<Package, String> {
    let name = fields
        .get("name")
        .as_str()
        .filter(|n| !n.is_empty())
        .unwrap_or("package");
    let single = |p: &Path| {
        p.components().count() >= 1 && p.components().all(|c| matches!(c, Component::Normal(_)))
    };
    if Path::new(name).components().count() != 1 || !single(Path::new(name)) {
        return Err(format!("a package named {name:?}"));
    }
    let mut files = BTreeMap::new();
    for (rel, bytes) in fields.get("files").as_map().into_iter().flatten() {
        if rel.contains('\\') || !single(Path::new(rel)) {
            return Err(format!("a package's file outside its folder: {rel}"));
        }
        let Value::Bytes(bytes) = bytes else {
            return Err(format!("a package's file {rel} has no bytes"));
        };
        files.insert(rel.clone(), bytes.clone());
    }
    Ok(Package {
        origin: name.to_owned(),
        files,
    })
}

/// Take a player's step of kind `kind`, with its `args` (the step's table), on `host`, whose case's
/// own plugin is `own`: a click, a change or a choice on a node of a plugin's window (`window.node`,
/// or `plugin/window.node` for another's), a window's resize or minimize button, a hotkey, the
/// plugin bar, an unload, and the pointer, a press, a key, typing and a paste on the plugins'
/// windows of their own drawing. A line said is the host's to type ([`Taken::Say`]).
///
/// # Errors
/// [`StepError::Unsupported`] for a kind it does not take; [`StepError::Failed`] where the
/// window, node or plugin the step names is not there.
#[allow(clippy::too_many_lines)] // one arm a kind of step
pub fn take(
    host: &mut PluginHost,
    own: &str,
    kind: &str,
    args: &Value,
) -> Result<Taken, StepError> {
    let text = |k: &str| args.get(k).as_str().map(str::to_owned);
    let failed = StepError::Failed;
    let node_of = |path: &str| -> Result<(String, String, String), StepError> {
        let (plugin, rest) = path.split_once('/').unwrap_or((own, path));
        let (window, node) = rest
            .split_once('.')
            .ok_or_else(|| failed(format!("{path}: want window.node")))?;
        Ok((plugin.to_owned(), window.to_owned(), node.to_owned()))
    };
    let named = |k: &str| text(k).ok_or_else(|| failed(format!("a {k} step names nothing")));
    #[allow(clippy::cast_possible_truncation)] // a place on the screen
    let at = |k: &str| -> (f32, f32) {
        let l = args.get(k).as_list().unwrap_or_default();
        let n = |i: usize| l.get(i).and_then(Value::as_f64).unwrap_or_default() as f32;
        (n(0), n(1))
    };
    let held = |k: &str| args.get(k).as_bool() == Some(true);
    let ui = |host: &mut PluginHost, path: &str, input: &dyn Fn(String) -> UiInput| {
        let (p, w, n) = node_of(path)?;
        host.ui_input(&p, &w, input(n)).map_err(failed)
    };
    match kind {
        "say" => return Ok(Taken::Say(named("say")?)),
        "click" => ui(host, &named("click")?, &|node| UiInput::Click { node })?,
        "set" => {
            let value = args.get("value").clone();
            ui(host, &named("set")?, &move |node| UiInput::Change {
                node,
                value: value.clone(),
            })?;
        }
        "choose" => {
            let rows: Vec<i64> = args
                .get("rows")
                .as_list()
                .unwrap_or_default()
                .iter()
                .filter_map(Value::as_i64)
                .collect();
            ui(host, &named("choose")?, &move |node| UiInput::Select {
                node,
                rows: rows.clone(),
                column: None,
            })?;
        }
        "resize" => {
            let n = |k: &str| args.get(k).as_i64().unwrap_or_default();
            let input = UiInput::Resize {
                width: n("width"),
                height: n("height"),
            };
            host.ui_input(own, &named("resize")?, input)
                .map_err(failed)?;
        }
        "minimize" => {
            let window = named("minimize")?;
            let rolled_up = host.window(own, &window).is_some_and(|w| w.minimized);
            let input = if rolled_up {
                UiInput::Restore
            } else {
                UiInput::Minimize
            };
            host.ui_input(own, &window, input).map_err(failed)?;
        }
        "hotkey" => host.press_hotkey(own, &named("hotkey")?).map_err(failed)?,
        "bar" => host.toggle_window(&named("bar")?).map_err(failed)?,
        "unload" => host.request_unload(&named("unload")?),
        // As the player's own input reaches the plugins' windows of their own drawing.
        "pointer" => {
            let (x, y) = at("pointer");
            host.immediate_pointer_moved(x, y);
        }
        "press" => {
            use dereth_plugin_immediate::Button;
            let button = match args.get("button").as_str().unwrap_or("left") {
                "left" => Button::Left,
                "right" => Button::Right,
                "middle" => Button::Middle,
                other => return Err(failed(format!("no button {other:?}"))),
            };
            let (x, y) = at("press");
            host.immediate_pointer_moved(x, y);
            host.immediate_button(button, true);
            host.immediate_button(button, false);
        }
        "key" => {
            let mods = dereth_plugin_immediate::Mods {
                ctrl: held("ctrl"),
                shift: held("shift"),
                alt: held("alt"),
            };
            let key = named("key")?;
            host.immediate_key(&key, true, mods);
            host.immediate_key(&key, false, mods);
        }
        "type" => {
            host.immediate_text(&named("type")?);
        }
        "paste" => {
            if host.immediate_wants_paste() {
                host.immediate_paste(&named("paste")?);
            }
        }
        other => return Err(StepError::Unsupported(format!("input.{other}"))),
    }
    Ok(Taken::Done)
}

/// What a case whose own plugin is `plugin` produced, as the runner reads it: its status (`absent`
/// where it is not loaded) and console; each line printed to the chat with who printed it, and
/// what the host did with the plugins and the chat lines it hid, from `notes` (the host's own record
/// since the case began);
/// the windows, their layout and the plugin bar; the plugins' marks and drawing, and their windows
/// of their own drawing with what they copied (from `notes` too). What this record does not hold (the messages sent,
/// the sounds, the keys, the movements, where the character ended) is left empty.
pub fn outcome(host: &mut PluginHost, plugin: &str, notes: &[Note]) -> Value {
    let lines = |l: Vec<String>| Value::List(l.into_iter().map(Value::Str).collect());
    let status = host
        .plugins()
        .into_iter()
        .find(|p| p.id == plugin)
        .map_or_else(|| "absent".to_owned(), |p| p.status);
    let printed = notes
        .iter()
        .filter_map(Note::printed)
        .map(|(by, text)| {
            Value::map()
                .with("by", by.unwrap_or("host"))
                .with("text", text)
        })
        .collect();
    let events = notes
        .iter()
        .filter_map(Note::event)
        .map(|(kind, plugin, detail)| {
            let e = Value::map().with("kind", kind).with("plugin", plugin);
            match detail {
                Some(d) => e.with("detail", d.as_str()),
                None => e,
            }
        })
        .collect();
    // What the plugins copied, from the host's record: the client may have put it on the
    // clipboard already.
    let copied = notes
        .iter()
        .filter_map(Note::copied)
        .map(str::to_owned)
        .collect();
    let hidden = notes
        .iter()
        .filter_map(Note::hidden)
        .map(str::to_owned)
        .collect();
    Value::map()
        .with("status", status.as_str())
        .with("console", lines(host.console(plugin).unwrap_or_default()))
        .with("printed", Value::List(printed))
        .with("events", Value::List(events))
        .with("bar", lines(host.bar_lines()))
        .with("copied", lines(copied))
        .with("hidden", lines(hidden))
        .with("overlays", host.overlays_text().as_str())
        .with("ui", host.windows_text().as_str())
        .with("layout", host.layout_text().as_str())
        .with("immediate", host.immediate_dump().as_str())
}
