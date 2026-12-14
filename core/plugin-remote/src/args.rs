//! An operation's arguments: by name in a frame, in order at the host's call.

use dereth_plugin_api::schema::{Op, Ty};
use dereth_plugin_api::Value;

/// A value as the parameter's type takes it: a number with no fraction where a whole number is
/// asked for, any number where a number is.
fn as_ty(v: Value, ty: Ty) -> Value {
    match (ty, &v) {
        (Ty::Int, Value::Num(_)) => v.as_i64().map_or(v, Value::Int),
        (Ty::Opt(inner), _) if !v.is_nil() => as_ty(v, *inner),
        _ => v,
    }
}

/// A frame's `args` (an object keyed by parameter name) as the host's call takes them, in the
/// schema's order; a parameter left out or `null` is absent.
///
/// # Errors
/// `args` is not an object, or names a parameter the operation does not have; the text says
/// which.
pub fn positional(op: &Op, args: &Value) -> Result<Vec<Value>, String> {
    let empty = std::collections::BTreeMap::new();
    let map = match args {
        Value::Nil => &empty,
        a => a
            .as_map()
            .ok_or_else(|| format!("{}: the arguments are not an object", op.name))?,
    };
    if let Some(k) = map.keys().find(|k| !op.params.iter().any(|p| p.name == *k)) {
        return Err(format!("{} has no parameter {k:?}", op.name));
    }
    let mut out: Vec<Value> = op
        .params
        .iter()
        .map(|p| as_ty(map.get(p.name).cloned().unwrap_or_default(), p.ty))
        .collect();
    while out.last().is_some_and(Value::is_nil) {
        out.pop();
    }
    Ok(out)
}

/// The host's call's arguments (in the schema's order) as a frame's `args`.
#[must_use]
pub fn named(op: &Op, args: &[Value]) -> Value {
    Value::Map(
        op.params
            .iter()
            .zip(args)
            .filter(|(_, v)| !v.is_nil())
            .map(|(p, v)| (p.name.to_owned(), v.clone()))
            .collect(),
    )
}
