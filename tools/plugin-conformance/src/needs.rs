//! What a case needs of a host's fixture, and the header that lists it.
//!
//! A need is named by where it comes from:
//! - `world.scripted`, `world.pregame`, `world.replay` or `world.any`: the scenario (none for the
//!   host's frames alone); `world.any` is met by a fixture that enters the scripted world or a live
//!   one;
//! - `world.scripted.<key>`: each key of a scripted world besides its character and its objects
//!   (which any scripted world has): a `[scenario]` flag (`motions`, `pk`, …) or a table
//!   (`portal`, `wall`, …);
//! - `input.<kind>` and `server.<kind>`: each kind of step the player and the server take;
//! - `host.<key>`: each key of `[host]`, and `host.net` and `host.bindings` for `[net]` and
//!   `[bindings]`;
//! - `outcome.moves` and `outcome.overlays`: what the case expects of the host's record of the
//!   client's movement and of what the plugins drew, which a host on a real client may not keep;
//! - `plugin.process`: the case's plugin is a package the host starts as a program of its own.
//!
//! A case's header lists them, sorted, so a host can see what a case asks of it without reading
//! the case; [`crate::Case::problems`] holds the list to what the case reads.

use std::collections::BTreeSet;
use std::path::Path;

use crate::case::{Budget, Case, Header, Scenario, Side};
use crate::version::Version;

/// What `case` needs, sorted.
#[must_use]
pub fn of(case: &Case) -> Vec<String> {
    let mut out = BTreeSet::new();
    let world = match &case.scenario {
        Scenario::Frames => None,
        Scenario::Replay { .. } => {
            out.insert("world.replay".to_owned());
            None
        }
        Scenario::Scripted { world, .. } => {
            out.insert("world.scripted".to_owned());
            Some(world)
        }
        Scenario::Pregame { world, .. } => {
            out.insert("world.pregame".to_owned());
            Some(world)
        }
        Scenario::Any { .. } => {
            out.insert("world.any".to_owned());
            None
        }
    };
    // Any scripted world has a character, named as the case likes, and objects.
    for key in world.into_iter().flat_map(|w| w.keys()) {
        if key != "character" && key != "object" {
            out.insert(format!("world.scripted.{key}"));
        }
    }
    for s in &case.steps {
        let side = match s.side {
            Side::Player => "input",
            Side::Server => "server",
        };
        out.insert(format!("{side}.{}", s.kind));
    }
    for key in case.host.keys() {
        out.insert(format!("host.{key}"));
    }
    if !case.net.is_empty() {
        out.insert("host.net".to_owned());
    }
    if case.bindings.is_some() {
        out.insert("host.bindings".to_owned());
    }
    for kind in ["moves", "overlays"] {
        if case.expect.contains_key(kind) {
            out.insert(format!("outcome.{kind}"));
        }
    }
    if starts_a_program(&case.dir) {
        out.insert("plugin.process".to_owned());
    }
    out.into_iter().collect()
}

/// Whether the case's own package is started as a program of its own: its manifest has a
/// `[process]` table (`docs/plugins/remote.md`).
fn starts_a_program(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("plugin.toml"))
        .ok()
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
        .is_some_and(|t| t.contains_key("process"))
}

/// The header `case` should have: its own, with its profile and needs as the case reads them,
/// or a new one, since the version its plugin's manifest declares (`since` where it declares
/// none), for the game `game`.
///
/// # Errors
/// The case has no header, and neither its manifest nor `since` gives a version.
pub fn header_for(case: &Case, since: Option<Version>, game: &str) -> Result<Header, String> {
    let needs = of(case);
    if let Some(h) = &case.header {
        return Ok(Header {
            profile: case.profile.clone(),
            needs,
            ..h.clone()
        });
    }
    let since = manifest_api(&case.dir).or(since).ok_or_else(|| {
        format!(
            "{}: no header, and no manifest saying the version since",
            case.id()
        )
    })?;
    Ok(Header {
        profile: case.profile.clone(),
        since,
        until: None,
        game: game.to_owned(),
        needs,
        budget: Budget::Unhurried,
    })
}

/// The API version a case's plugin declares (`api` in its `plugin.toml`), if it has one.
#[must_use]
pub fn manifest_api(dir: &Path) -> Option<Version> {
    let text = std::fs::read_to_string(dir.join("plugin.toml")).ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    Version::parse(table.get("api")?.as_str()?)
}

/// A header as `expect.toml` writes it.
#[must_use]
pub fn header_text(h: &Header) -> String {
    use std::fmt::Write as _;
    let mut s = format!(
        "[case]\nprofile = {:?}\nsince = \"{}\"\n",
        h.profile, h.since
    );
    if let Some(u) = h.until {
        let _ = writeln!(s, "until = \"{u}\"");
    }
    let _ = writeln!(s, "game = {:?}", h.game);
    if h.budget != Budget::Unhurried {
        let _ = writeln!(s, "budget = {:?}", h.budget.name());
    }
    let needs: Vec<String> = h.needs.iter().map(|n| format!("{n:?}")).collect();
    let _ = writeln!(s, "needs = [{}]", needs.join(", "));
    s
}

/// `expect.toml`'s text with `h` as its header: in place of the header it has, or after its
/// first line (`says`) where it has none.
#[must_use]
pub fn with_header(text: &str, h: &Header) -> String {
    let header = header_text(h);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::new();
    if let Some(start) = lines.iter().position(|l| l.trim_end() == "[case]") {
        let mut end = lines[start + 1..]
            .iter()
            .position(|l| l.starts_with('['))
            .map_or(lines.len(), |i| start + 1 + i);
        // The blank lines before the next table are the file's, not the header's.
        while end > start + 1 && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        out.extend(lines[..start].iter().copied());
        out.push_str(&header);
        out.extend(lines[end..].iter().copied());
    } else {
        let first = lines.first().copied().unwrap_or_default();
        out.push_str(first);
        if !first.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&header);
        out.extend(lines.iter().skip(1).copied());
    }
    out
}
