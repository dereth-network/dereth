//! A month opened: its rows written, made ready of them by the import tool, and served.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::console::{free_port, PATIENCE};
use crate::play::{Rows, Stage};
use crate::programs::{Programs, Serves};
use crate::ready::{settle, Hosting, Joining, Unready};
use crate::tidy::{tidy, ARTWORK, ROWS};

/// Why something isn't done: something else is asked for by now, or what is said of it.
pub(crate) enum Not {
    Wanted,
    Ready(Stage),
}

impl From<String> for Not {
    fn from(why: String) -> Self {
        Self::Ready(Stage::Failed(why))
    }
}

/// A month to make ready.
pub(crate) struct Month {
    /// The world's file, and the month's id.
    pub world: PathBuf,
    pub id: String,
    pub rows: Rows,
    /// What writes the world's own artwork that isn't saved, if there is any.
    pub artwork: Option<Rows>,
    /// Whether data files that aren't on this computer may be downloaded.
    pub fetch: bool,
}

/// Makes `month` ready in its folder in `folder`, where `kept` months stay ready, as long as it is
/// `wanted`; `at` is told of each step, and `got` how many bytes are downloaded. How it is served, and the folder of its own data files,
/// when it has some.
pub(crate) fn make(
    programs: &dyn Programs,
    (folder, kept): (&Path, usize),
    month: Month,
    wanted: &dyn Fn() -> Result<(), Not>,
    at: &dyn Fn(Stage),
    got: &dyn Fn(u64),
) -> Result<(Joining, Option<PathBuf>), Not> {
    let said = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    std::fs::create_dir_all(folder).map_err(|e| said(folder, e))?;
    // Beside the month's folder, so that a disk has room for both or for neither.
    let rows = folder.join(format!("{ROWS}{}", std::process::id()));
    let artwork = folder.join(format!("{ROWS}{}{ARTWORK}", std::process::id()));
    for old in [&rows, &artwork].into_iter().filter(|f| f.exists()) {
        std::fs::remove_dir_all(old).map_err(|e| said(old, e))?;
    }
    let within = format!("{}{}", artwork.display(), std::path::MAIN_SEPARATOR);
    let unsaved = month.artwork.is_some().then(|| artwork.clone());
    let written = (month.rows)(&rows).map_err(Not::from);
    let written = written.and_then(|()| match month.artwork {
        Some(write) => {
            std::fs::create_dir_all(&artwork).map_err(|e| said(&artwork, e))?;
            write(&artwork).map_err(Not::from)
        }
        None => Ok(()),
    });
    let ready = written.and_then(|()| {
        wanted()?;
        at(Stage::Making);
        let asked = Hosting {
            world: month.world,
            month: month.id.clone(),
            rows: rows.clone(),
            artwork: unsaved,
            out: folder.join(&month.id),
            port: free_port()?,
            fetch: month.fetch,
        };
        let ready = programs.host(&asked, &|| wanted().is_err(), got);
        wanted()?;
        ready.map_err(|why| {
            Not::Ready(match why {
                Unready::Missing(what) => Stage::Missing(what),
                // Where a fault is in the artwork is told by its update and pack: the folder it was
                // written in is gone by then.
                Unready::Why(why) => Stage::Failed(why.replace(&within, "")),
            })
        })
    });
    let _ = std::fs::remove_dir_all(&rows);
    let _ = std::fs::remove_dir_all(&artwork);
    let ready = ready?;
    let own = settle(&ready.config)?;
    tidy((folder, kept), &month.id, &ready.config, SystemTime::now());
    Ok((ready, own))
}

/// The first line `server` says from line `from` on that holds any of `needles`, waited for as long
/// as it is `wanted`.
pub(crate) fn hear(
    server: &mut dyn Serves,
    from: usize,
    needles: &[&str],
    wanted: &dyn Fn() -> Result<(), Not>,
) -> Result<String, Not> {
    let start = Instant::now();
    loop {
        wanted()?;
        // Asked first: what it said last is read once it has ended.
        let running = server.running();
        let mut said = server.from(from);
        let found = |l: &String| needles.iter().any(|n| l.contains(n));
        if let Some(n) = said.iter().position(found) {
            return Ok(said.swap_remove(n));
        }
        if !running || start.elapsed() > PATIENCE {
            let last = last_words(&server.from(0));
            let why = if running { "didn't respond" } else { "stopped" };
            return Err(format!("the server {why}{last}").into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What the log `lines` of a server that failed have to add to that, as a sentence after it: its last
/// error, or else its last line; nothing when it said nothing.
pub(crate) fn last_words(lines: &[String]) -> String {
    let mut said = lines.iter().rev().map(|l| l.trim());
    if let Some(error) = said.clone().find(|l| l.contains("ERROR")) {
        return format!(". Its last error: {error}");
    }
    said.find(|l| !l.is_empty())
        .map_or_else(String::new, |l| format!(". Its last log line: {l}"))
}

/// What a server says once it takes what is said at its console.
pub(crate) const READY: &str = "command prompt ready";
