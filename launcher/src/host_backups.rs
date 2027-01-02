//! The backups of a hosted Empyrean world's players and accounts, which its server makes once a day
//! and when asked: which there are, and restoring one while the world is stopped.
//!
//! They lie beside the world's databases, one file for each, named `shard.db.backup-daily-` and
//! `shard.db.backup-before-restore-` and the time they were made (`20270101T120000Z`). The launcher
//! reads those names; the server restores one (`empyrean-server backup --restore`), which keeps
//! what it replaces as a backup of the second kind.

use std::path::{Path, PathBuf};

use dereth_launch::components as metadata;
use dereth_launch::releases::Version;
use serde::Serialize;

use crate::{components, host_runtime};

/// The last Empyrean that makes no backups of its own.
const LAST_WITHOUT: Version = Version {
    major: 0,
    minor: 7,
    patch: 0,
    rc: None,
};

/// A backup of a world.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Backup {
    /// What the server calls it.
    pub id: String,
    /// When it was made, in seconds since 1970.
    pub at: i64,
    /// How many bytes it takes.
    pub bytes: u64,
    /// The world as it was before another was restored.
    pub before_restore: bool,
}

/// Whether Empyrean `version` makes backups: every one after [`LAST_WITHOUT`], and a checkout's own.
#[must_use]
pub fn made_by(version: &str, checkout: bool) -> bool {
    checkout || metadata::version(version).is_some_and(|v| v > LAST_WITHOUT)
}

/// Seconds since 1970 at `stamp`, `20270101T120000Z`, with `.2` after it or the like.
fn seconds_at(stamp: &str) -> Option<i64> {
    let (stamp, count) = stamp.split_once('.').unwrap_or((stamp, "1"));
    count.parse::<u32>().ok()?;
    let (day, time) = stamp.strip_suffix('Z')?.split_once('T')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if day.len() != 8 || time.len() != 6 || !digits(day) || !digits(time) {
        return None;
    }
    let part = |s: &str, from: usize, to: usize| s[from..to].parse::<i64>().ok();
    let (year, month, date) = (part(day, 0, 4)?, part(day, 4, 6)?, part(day, 6, 8)?);
    let (hour, minute, second) = (part(time, 0, 2)?, part(time, 2, 4)?, part(time, 4, 6)?);
    if !(1..=12).contains(&month) {
        return None;
    }
    // Days since 1970 of a date, counted in years that begin in March.
    let year = if month > 2 { year } else { year - 1 };
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + date - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// The databases of the world in `dir`, as its configuration names them; one that holds both is
/// there once.
fn databases(dir: &Path) -> Vec<PathBuf> {
    let (shard, accounts) = (
        crate::host_world::shard_path(dir),
        crate::host_world::accounts_path(dir),
    );
    if shard == accounts {
        vec![shard]
    } else {
        vec![shard, accounts]
    }
}

/// The backups of the world in `dir`, newest first. One that isn't there for both databases is left
/// out, as is one still being made.
#[must_use]
pub fn list(dir: &Path) -> Vec<Backup> {
    let databases = databases(dir);
    let Some((folder, name)) = databases[0].parent().zip(databases[0].file_name()) else {
        return Vec::new();
    };
    let start = format!("{}.backup-", name.to_string_lossy());
    let mut found: Vec<Backup> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let id = name.to_str()?.strip_prefix(&start)?;
            let before_restore = id.starts_with("before-restore-");
            let stamp = id
                .strip_prefix("before-restore-")
                .or_else(|| id.strip_prefix("daily-"))?;
            let bytes = databases
                .iter()
                .map(|database| {
                    let mut file = database.clone().into_os_string();
                    file.push(format!(".backup-{id}"));
                    std::fs::metadata(file).ok().map(|m| m.len())
                })
                .sum::<Option<u64>>()?;
            Some(Backup {
                at: seconds_at(stamp)?,
                bytes,
                before_restore,
                id: id.to_owned(),
            })
        })
        .collect();
    found.sort_by(|a, b| (b.at, &b.id).cmp(&(a.at, &a.id)));
    found
}

/// Restores the backup `id` of the stopped world in `dir`, with its own server.
///
/// # Errors
/// What the server says, when it does not restore it; the world is then as it was.
pub fn restore(dir: &Path, id: &str) -> Result<(), String> {
    let definition = host_runtime::read_definition(dir)?;
    let output = components::command(&definition.program)
        .args(["backup", "--restore", id, "--json", "--config"])
        .arg(dir.join("empyrean.toml"))
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&output.stdout)
        .lines()
        .rev()
        .find_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .ok_or("This world's Empyrean can't restore a backup.")?;
    if said["ok"] == true {
        Ok(())
    } else {
        Err(said["error"]
            .as_str()
            .unwrap_or("The backup was not restored.")
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the launcher's own list of a hosted world's backups)

    use super::*;

    #[test]
    fn a_worlds_backups_are_listed_newest_first_and_only_whole_ones() {
        let dir = std::env::temp_dir().join(format!("launcher-backups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("accounts")).unwrap();
        std::fs::write(
            dir.join("empyrean.toml"),
            "[database]\nauth_db_path = \"accounts/auth.db\"\n",
        )
        .unwrap();
        let write = |name: &str, bytes: usize| std::fs::write(dir.join(name), vec![0; bytes]);
        for (id, bytes) in [
            ("daily-20261231T120000Z", 10),
            ("before-restore-20270101T171200Z", 20),
            ("daily-20270101T120000Z", 30),
            ("daily-20270101T120000Z.2", 40),
            // Not theirs: an update's, and one still being made.
            ("update-v0.7.0-v0.8.0-20270101T120000Z", 1),
            ("daily-20270102T120000Z.partial", 1),
        ] {
            write(&format!("shard.db.backup-{id}"), bytes).unwrap();
            write(&format!("accounts/auth.db.backup-{id}"), 1).unwrap();
        }
        // The accounts of this one are gone.
        write("shard.db.backup-daily-20270103T120000Z", 1).unwrap();

        let listed: Vec<(String, u64, bool)> = list(&dir)
            .into_iter()
            .map(|b| (b.id, b.bytes, b.before_restore))
            .collect();
        assert_eq!(
            listed,
            [
                ("before-restore-20270101T171200Z".to_owned(), 21, true),
                ("daily-20270101T120000Z.2".to_owned(), 41, false),
                ("daily-20270101T120000Z".to_owned(), 31, false),
                ("daily-20261231T120000Z".to_owned(), 11, false),
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backups_name_says_when_it_was_made() {
        assert_eq!(seconds_at("19700101T000000Z"), Some(0));
        assert_eq!(seconds_at("20270101T120000Z"), Some(1_798_804_800));
        assert_eq!(seconds_at("20280229T235959Z.3"), Some(1_835_481_599));
        for bad in [
            "",
            "20270101",
            "20271301T000000Z",
            "2027010éT120000Z",
            "20270101T120000Z.x",
        ] {
            assert_eq!(seconds_at(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_world_on_an_older_empyrean_shows_no_backups() {
        assert!(!made_by("0.7.0", false));
        assert!(!made_by("0.6.12", false));
        assert!(made_by("0.7.1", false) && made_by("0.8.0", false));
        assert!(made_by("0.7.0", true), "a build of the code as it is now");
        assert!(!made_by("unknown", false));
    }
}
