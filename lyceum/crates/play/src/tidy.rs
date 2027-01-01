//! What months that were played leave on the disk, kept small: a month's world takes some ninety
//! megabytes, and each change that is played makes the month anew.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use toml_edit::{DocumentMut, Item};

use crate::cast::CHARACTERS;

/// What the folder the rows of a month are written into is called, before the number of the
/// program that writes them.
pub(crate) const ROWS: &str = "rows-";

/// What follows that number for the folder of the artwork beside them.
pub(crate) const ARTWORK: &str = "-artwork";

/// After how long such a folder is one whose program was ended before it could take it away.
const FORGOTTEN: Duration = Duration::from_secs(24 * 60 * 60);

/// What follows that number for the file which a program holds while it writes there. One that was
/// ended holds nothing any more.
const HELD: &str = ".lock";

/// The folders this program writes the rows of a month and its artwork into, which go with this.
pub(crate) struct Written {
    pub rows: PathBuf,
    pub artwork: PathBuf,
    lock: PathBuf,
    held: Option<File>,
}

impl Written {
    /// Those of the program `of` in `folder`, where neither is now. What programs that were ended
    /// left there is taken away first: it may be what fills the disk.
    ///
    /// # Errors
    /// What was there before can't be taken away.
    pub(crate) fn begin(folder: &Path, of: u32) -> Result<Self, String> {
        let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
        for lock in all.map(|e| e.path()) {
            let name = lock.file_name().unwrap_or_default().to_string_lossy();
            let Some(rows) = name.strip_suffix(HELD).filter(|n| is_rows(n)) else {
                continue;
            };
            let free = File::open(&lock).is_ok_and(|f| f.try_lock().is_ok());
            if free {
                let _ = std::fs::remove_dir_all(folder.join(rows));
                let _ = std::fs::remove_dir_all(folder.join(format!("{rows}{ARTWORK}")));
                let _ = std::fs::remove_file(&lock);
            }
        }
        let mut out = Self {
            rows: folder.join(format!("{ROWS}{of}")),
            artwork: folder.join(format!("{ROWS}{of}{ARTWORK}")),
            lock: folder.join(format!("{ROWS}{of}{HELD}")),
            held: None,
        };
        for old in [&out.rows, &out.artwork].into_iter().filter(|f| f.exists()) {
            std::fs::remove_dir_all(old).map_err(|e| format!("{}: {e}", old.display()))?;
        }
        // Without it they are taken away once they are forgotten.
        let held = File::create(&out.lock).ok();
        out.held = held.filter(|f| f.try_lock().is_ok());
        Ok(out)
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.rows);
        let _ = std::fs::remove_dir_all(&self.artwork);
        // Let go of first: a file that is open can't be taken away everywhere.
        drop(self.held.take());
        let _ = std::fs::remove_file(&self.lock);
    }
}

/// Takes away from `folder` what nobody plays any more, once the month `month` was made ready
/// there and is served from `config`: what that month was before, the months that were played
/// longest ago but for `kept` with it, and rows that were left half written. What can't be taken away
/// stays, and so do the characters a person made themselves.
pub(crate) fn tidy((folder, kept): (&Path, usize), month: &str, config: &Path, now: SystemTime) {
    let own = folder.join(month);
    if let Some(served) = served(config) {
        for old in folders(&own.join("months")) {
            if old != served {
                let _ = std::fs::remove_dir_all(old);
            }
        }
        // Copies of the character as it was, which is made again whenever it is wanted.
        let _ = std::fs::remove_dir_all(own.join("backups"));
    }
    let mut played = Vec::new();
    for other in folders(folder) {
        let name = other.file_name().unwrap_or_default().to_string_lossy();
        let changed = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
        if is_rows(&name) {
            let since = changed(&other).and_then(|t| now.duration_since(t).ok());
            if since.is_some_and(|t| t > FORGOTTEN) {
                let _ = std::fs::remove_dir_all(&other);
            }
        } else if other != own && is_ours(&other) {
            played.push((changed(&other.join("empyrean.toml")), other.clone()));
        }
    }
    played.sort_by(|a, b| b.cmp(a));
    for (_, old) in played.into_iter().skip(kept - 1) {
        // A person's own characters go on when it is played again: all but them can be made again.
        if old.join(CHARACTERS).exists() {
            lighten(&old);
        } else {
            let _ = std::fs::remove_dir_all(old);
        }
    }
}

/// Whether `name` is that of a folder rows were written into, or the artwork beside them: a folder
/// of somebody's own may begin so too.
fn is_rows(name: &str) -> bool {
    let of = name.strip_prefix(ROWS);
    let of = of.map(|n| n.strip_suffix(ARTWORK).unwrap_or(n));
    of.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// What a month in a hosted folder is, by which the server's tool makes it again there.
const RECORD: &str = "month.json";

/// Takes the files of the month away that is in `folder`, but not its record, its server's settings
/// or its characters: it is made again when it is played.
fn lighten(folder: &Path) {
    let served = served(&folder.join("empyrean.toml"));
    let Some(record) = served.as_ref().and_then(|of| forgotten(&of.join(RECORD))) else {
        return;
    };
    for old in folders(&folder.join("months")) {
        let _ = std::fs::remove_dir_all(old);
    }
    if let Some(of) = served {
        let _ = std::fs::create_dir_all(&of);
        let _ = std::fs::write(of.join(RECORD), record);
    }
}

/// The record in the file `record` without the key of the files it had: those that are made next
/// follow on from none, so a game that has them must not take the next for the same.
fn forgotten(record: &Path) -> Option<String> {
    let mut all: serde_json::Value = serde_json::from_slice(&std::fs::read(record).ok()?).ok()?;
    *all.get_mut("world_key")? = "".into();
    serde_json::to_string_pretty(&all).ok()
}

/// Whether `folder` is that of a month that was played here, and whose server doesn't run.
fn is_ours(folder: &Path) -> bool {
    let has = |what: &str| folder.join(what).exists();
    let who = has("who") || has(CHARACTERS);
    has("empyrean.toml") && has("months") && who && !has(CHANNEL)
}

/// The file a server says in how it is talked with while it runs.
pub(crate) const CHANNEL: &str = "admin-channel.json";

/// The folder of the month that is served from `config`.
fn served(config: &Path) -> Option<PathBuf> {
    let all: DocumentMut = std::fs::read_to_string(config).ok()?.parse().ok()?;
    let pack = all.get("server")?.get("world_pack_path");
    let pack = pack.and_then(Item::as_str).filter(|p| !p.is_empty())?;
    let month = config.parent()?.join(pack).parent()?.to_path_buf();
    month.is_dir().then_some(month)
}

/// The folders in `of`.
fn folders(of: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(of).into_iter().flatten().flatten();
    all.map(|e| e.path()).filter(|p| p.is_dir()).collect()
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the months a person played while they changed them)
    use super::*;

    /// A folder of played months that goes with the test.
    struct Months(PathBuf);

    impl Months {
        fn new(name: &str) -> Self {
            let at = format!("lyceum-tidy-{name}-{}", std::process::id());
            let at = std::env::temp_dir().join(at);
            let _ = std::fs::remove_dir_all(&at);
            Self(at)
        }

        /// The month `id`, played on the day `day`, made as many times as `made` has names.
        fn played(&self, id: &str, day: u64, made: &[&str]) -> PathBuf {
            let own = self.0.join(id);
            for m in made {
                std::fs::create_dir_all(own.join("months").join(m)).unwrap();
            }
            for other in ["who", "backups"] {
                std::fs::create_dir_all(own.join(other)).unwrap();
            }
            let config = own.join("empyrean.toml");
            let last = made.last().unwrap();
            let text = format!("[server]\nworld_pack_path = \"months/{last}/world.pack\"\n");
            std::fs::write(&config, text).unwrap();
            let file = std::fs::File::options().write(true).open(&config).unwrap();
            file.set_modified(at(day)).unwrap();
            config
        }

        fn names(&self, of: &str) -> Vec<String> {
            let all = folders(&self.0.join(of)).into_iter();
            let name = |p: PathBuf| p.file_name().unwrap().to_str().unwrap().to_owned();
            let mut all: Vec<_> = all.map(name).collect();
            all.sort();
            all
        }
    }

    impl Drop for Months {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn at(day: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(day * 24 * 60 * 60)
    }

    #[test]
    fn what_an_ended_program_wrote_goes_when_the_next_begins() {
        let all = Months::new("ended");
        let folder = |name: &str| std::fs::create_dir_all(all.0.join(name)).unwrap();
        // One that still writes, one that was ended, and one that says nothing of itself.
        let writes = Written::begin(&all.0, 1);
        assert!(writes.is_ok(), "nothing is there yet");
        for name in [
            "rows-1",
            "rows-2",
            "rows-2-artwork",
            "rows-3",
            "rows-of-corn",
        ] {
            folder(name);
        }
        for lock in ["rows-2.lock", "rows-of-corn.lock"] {
            std::fs::write(all.0.join(lock), "").unwrap();
        }
        let next = Written::begin(&all.0, 4).unwrap();
        assert_eq!(all.names(""), ["rows-1", "rows-3", "rows-of-corn"]);
        assert!(!all.0.join("rows-2.lock").exists());
        folder("rows-4");
        drop(next);
        assert_eq!(all.names(""), ["rows-1", "rows-3", "rows-of-corn"]);
        drop(writes);
        assert_eq!(all.names(""), ["rows-3", "rows-of-corn"]);
        assert!(!all.0.join("rows-1.lock").exists() && !all.0.join("rows-4.lock").exists());
    }

    #[test]
    fn a_month_made_again_keeps_what_is_served_alone() {
        let all = Months::new("again");
        let config = all.played("may", 1, &["may", "may-3", "may-2"]);
        tidy((&all.0, 5), "may", &config, at(2));
        assert_eq!(all.names("may/months"), ["may-2"]);
        assert_eq!(all.names("may"), ["months", "who"]);
        // Settings that name no month take nothing away.
        std::fs::write(&config, "[server]\n").unwrap();
        tidy((&all.0, 5), "may", &config, at(2));
        assert_eq!(all.names("may/months"), ["may-2"]);
    }

    #[test]
    fn a_month_with_a_character_of_the_persons_own_keeps_it_when_its_turn_comes() {
        let all = Months::new("own");
        for (day, id) in (10..).zip(["a", "b", "c"]) {
            all.played(id, day, &["m"]);
        }
        let dara = all.0.join("a").join(CHARACTERS).join("Dara");
        std::fs::create_dir_all(&dara).unwrap();
        // Nobody else was played in it.
        std::fs::remove_dir(all.0.join("a/who")).unwrap();
        std::fs::write(all.0.join("a/shard.sqlite"), "it").unwrap();
        let of = all.0.join("a/months/m");
        let record = r#"{ "layer": "a", "world_key": "k", "portal": 3 }"#;
        std::fs::write(of.join(RECORD), record).unwrap();
        std::fs::write(of.join("world.pack"), "all").unwrap();
        std::fs::create_dir_all(of.join("overlay")).unwrap();
        let config = all.played("now", 20, &["m"]);
        tidy((&all.0, 2), "now", &config, at(21));
        assert_eq!(all.names(""), ["a", "c", "now"]);
        // The server's tool goes by the record, and takes the files it makes for new ones.
        assert!(!of.join("world.pack").exists() && !of.join("overlay").exists());
        let left = std::fs::read(of.join(RECORD)).unwrap();
        let left: serde_json::Value = serde_json::from_slice(&left).unwrap();
        assert_eq!(
            left,
            serde_json::json!({ "layer": "a", "world_key": "", "portal": 3 })
        );
        assert!(dara.is_dir() && all.0.join("a/shard.sqlite").is_file());
    }

    #[test]
    fn the_months_played_last_stay_and_what_isnt_ours_or_runs_does_too() {
        let all = Months::new("last");
        for (day, id) in (10..).zip(["a", "b", "c", "d", "e", "f"]) {
            all.played(id, day, &["m"]);
        }
        std::fs::write(all.0.join("a").join(CHANNEL), "{}").unwrap();
        std::fs::create_dir_all(all.0.join("game/navigation")).unwrap();
        for name in ["rows-1", "rows-2-artwork", "rows-of-corn", "rows-"] {
            std::fs::create_dir_all(all.0.join(name)).unwrap();
        }
        // The one that is played was played longest ago before.
        let config = all.played("now", 1, &["m"]);
        tidy((&all.0, 5), "now", &config, SystemTime::now());
        let mut stay = vec!["a", "c", "d", "e", "f", "game", "now"];
        stay.extend(["rows-", "rows-1", "rows-2-artwork", "rows-of-corn"]);
        assert_eq!(all.names(""), stay);
        // Rows of a program that ended long ago.
        tidy(
            (&all.0, 5),
            "now",
            &config,
            SystemTime::now() + 2 * FORGOTTEN,
        );
        stay.retain(|n| !["rows-1", "rows-2-artwork"].contains(n));
        assert_eq!(all.names(""), stay);
    }
}
