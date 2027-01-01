//! What a loot table gives, drawn by a server that makes none of it: what is said at its console, and
//! what it answers.

/// What a server is told at its console to draw the table `id` so many times.
#[must_use]
pub fn roll(id: u32, times: u32) -> String {
    format!("roll-treasure {id} {times}")
}

/// What it says when it has drawn the table `id`, or can't: one of these is in the last line.
#[must_use]
pub fn ends(id: u32) -> [String; 3] {
    [
        format!("Rolled treasure {id}: "),
        "Unknown command: roll-treasure".to_owned(),
        "Draw a table 1 to ".to_owned(),
    ]
}

/// One draw of a loot table, as the server says it: each thing it made, its class, how many, and
/// its name.
pub type Draw = Vec<(u32, i32, String)>;

/// The server's answer to a roll of loot table `id` in `lines` (its log from where the roll was
/// asked): each draw, once it has said all of them; or why it drew none.
#[must_use]
pub fn rolled_from(lines: &[String], id: u32) -> Option<Result<Vec<Draw>, String>> {
    let end = format!("Rolled treasure {id}: ");
    let mut draws: Vec<Draw> = Vec::new();
    for line in lines {
        if line.contains("Unknown command: roll-treasure") {
            return Some(Err(
                "this server has no roll-treasure; it needs a newer Empyrean".into(),
            ));
        }
        if line.contains("Draw a table 1 to ") {
            return Some(Err(line
                .split_once("] ")
                .map_or(line.as_str(), |(_, s)| s)
                .trim()
                .to_owned()));
        }
        if let Some((_, rest)) = line.split_once(&end) {
            return Some(if rest.contains("there is no loot table") {
                Err(rest.trim().to_owned())
            } else {
                Ok(draws)
            });
        }
        let Some((_, rest)) = line.split_once("Treasure roll ") else {
            continue;
        };
        let Some((_, made)) = rest.split_once(": ") else {
            continue;
        };
        let made = made.trim();
        if made == "nothing" {
            draws.push(Vec::new());
            continue;
        }
        draws.push(
            made.split("; ")
                .filter_map(|thing| {
                    let (class, rest) = thing.split_once(' ')?;
                    let class: u32 = class.parse().ok()?;
                    match rest.strip_prefix('x').and_then(|r| r.split_once(' ')) {
                        Some((n, name)) if n.parse::<i32>().is_ok() => {
                            Some((class, n.parse().unwrap_or(1), name.to_owned()))
                        }
                        _ => Some((class, 1, rest.to_owned())),
                    }
                })
                .collect(),
        );
    }
    None
}
