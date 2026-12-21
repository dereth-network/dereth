//! Save only the information shown in the Tank monitor. One snapshot
//! per line keeps an interrupted trial readable up to its last report.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde_json::{json, Value};

const FIELDS: &str = include_str!("fields.txt");

pub(super) fn create(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    println!("Recording Tank status to {}", path.display());
    Ok(file)
}

fn number(v: &Value) -> bool {
    v.as_f64().is_some_and(|n| n.abs() < 1e15)
}

pub(super) fn append(
    output: &mut impl Write,
    previous: &mut Option<(u64, bool)>,
    row: &Value,
) -> Result<(), String> {
    let Some(time) = row["time"].as_u64() else {
        return Ok(());
    };
    let key = (time, row["phase"] == "offline");
    if row["version"] != 1
        || !row["character"].is_string()
        || previous.is_some_and(|last| last >= key)
    {
        return Ok(());
    }
    let mut snapshot = json!({"version":1});
    for field in FIELDS.split_whitespace() {
        let v = &row[field];
        if let Some(text) = v.as_str() {
            snapshot[field] = Value::String(text.chars().take(160).collect());
        } else if v.is_boolean() || number(v) {
            snapshot[field] = v.clone();
        }
    }
    if row["buff_set"].as_array().is_some_and(|list| {
        list.len() <= 128
            && list.iter().all(|buff| {
                let Some([name, seconds, state]) = buff.as_array().map(Vec::as_slice) else {
                    return false;
                };
                name.as_str().is_some_and(|s| s.chars().count() <= 160)
                    && seconds
                        .as_i64()
                        .is_some_and(|t| (-1..=i64::from(i32::MAX)).contains(&t))
                    && matches!(
                        state.as_str(),
                        Some("ready" | "covered" | "renew" | "missing" | "weak")
                    )
            })
    }) {
        snapshot["buff_set"] = row["buff_set"].clone();
    }
    for (field, max, width) in [
        ("preview", 13, 3),
        ("monsters", 24, 3),
        ("passages", 24, 6),
        ("portals", 12, 3),
        ("traps", 12, 3),
    ] {
        if row[field].as_array().is_some_and(|points| {
            points.len() <= max
                && points.iter().all(|p| {
                    p.as_array()
                        .is_some_and(|xyz| xyz.len() == width && xyz.iter().all(number))
                })
        }) {
            snapshot[field] = row[field].clone();
        }
    }
    writeln!(output, "{snapshot}").map_err(|e| format!("could not save Tank status: {e}"))?;
    *previous = Some(key);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spell_details_exclude_unexpected_free_text_and_keep_the_rebuff_timer() {
        let row = json!({"version":1, "character":"Nia", "time":3, "buff_next":63,
            "buff_next_name":"Strength", "buff_set":[["Strength", 663, "ready"], ["Armor", 0, "missing"], ["Focus", 1800, "weak"]]});
        let record = |sample: &Value| {
            let mut bytes = Vec::new();
            append(&mut bytes, &mut None, sample).unwrap();
            serde_json::from_slice::<Value>(&bytes).unwrap()
        };
        assert_eq!(record(&row), row);
        for invalid in [
            json!([["Strength", 3, "private"]]),
            json!([["Strength", 3, "renew", "private"]]),
            json!([["Strength", -2, "renew"]]),
            json!([["x".repeat(161), 3, "ready"]]),
            json!(vec![json!(["Strength", 3, "renew"]); 129]),
        ] {
            let mut sample = row.clone();
            sample["buff_set"] = invalid;
            assert!(record(&sample).get("buff_set").is_none());
        }
    }

    #[test]
    fn a_trial_saves_public_status_once_and_keeps_a_logout_in_the_same_second() {
        let mut bytes = Vec::new();
        let mut last = None;
        let mut row = json!({
            "version":1, "character":"Nia", "time":3, "health":14, "phase":"world",
            "preview":[[1,2,3]], "monsters":[["bad",1,2]], "passages":[[1,2,3,4,5,6]], "portals":[[1,2]],
            "traps":[[4,5,6]], "trap_count":1, "chat":"private", "account":"secret",
            "pet":{"message":"private"}, "target":"x".repeat(170),
        });
        for _ in 0..2 {
            append(&mut bytes, &mut last, &row).unwrap();
        }
        row["phase"] = json!("offline");
        append(&mut bytes, &mut last, &row).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let samples: Vec<Value> = text
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[1]["phase"], "offline");
        assert_eq!(
            samples[0],
            json!({
                "version":1, "character":"Nia", "time":3, "health":14, "phase":"world",
                "preview":[[1,2,3]], "passages":[[1,2,3,4,5,6]],
                "traps":[[4,5,6]], "trap_count":1, "target":"x".repeat(160),
            })
        );
    }
}
