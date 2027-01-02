//! Not ACE: `empyrean-server backup`, which lists the backups of the players and accounts
//! ([`empyrean_server::world_backup`]) and restores one on a stopped server.
//!
//! `--list` prints each backup's name, newest first, and the bytes it takes. `--restore <name>`
//! puts that one back; what it replaces is kept as a backup too, whose name is printed. `--json` is
//! for the launcher: the last line printed is then `{"ok": true, "result": ...}` or
//! `{"ok": false, "error": "..."}`.

use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use empyrean_common::clock::{Clock, SystemClock};
use empyrean_server::{database_manager, world_backup};
use empyrean_store::upgrade::size_text;
use empyrean_store::world_backups::{self, Work};

const USAGE: &str =
    "usage: empyrean-server backup --list|--restore <backup> [--config <empyrean.toml>] [--json]";

/// What the command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
struct Request {
    restore: Option<String>,
    config: Option<String>,
    json: bool,
}

impl Request {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut request = Self::default();
        let mut list = false;
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
            match arg.as_str() {
                "--list" => list = true,
                "--json" => request.json = true,
                "--restore" => request.restore = Some(value()?),
                "--config" => request.config = Some(value()?),
                _ => return Err(format!("unknown argument {arg}")),
            }
        }
        if list == request.restore.is_some() {
            return Err("give either --list or --restore".to_owned());
        }
        Ok(request)
    }
}

/// `empyrean-server backup ...`.
pub fn command(args: impl Iterator<Item = String>) -> ExitCode {
    let request = match Request::parse(args) {
        Ok(request) => request,
        Err(why) => {
            eprintln!("{why}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let answer = run(&request);
    let ok = answer.is_ok();
    if request.json {
        let value = match answer {
            Ok((_, result)) => serde_json::json!({ "ok": true, "result": result }),
            Err(error) => serde_json::json!({ "ok": false, "error": error }),
        };
        println!("{value}");
    } else {
        match answer {
            Ok((said, _)) => println!("{said}"),
            Err(why) => eprintln!("{why}"),
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Does what is asked: what a person reads, and what a program does.
fn run(request: &Request) -> Result<(String, serde_json::Value), String> {
    let (config, paths, _) =
        crate::program::load_config(request.config.as_deref()).map_err(|e| e.to_string())?;
    let files = [
        database_manager::configured_shard_db_path(&config, &paths),
        database_manager::configured_auth_db_path(&config, &paths),
    ];
    let Some(id) = &request.restore else {
        let all = world_backups::list(&files);
        let lines: Vec<String> = all
            .iter()
            .map(|b| format!("{}  {}", b.id, size_text(b.bytes)))
            .collect();
        let said = if lines.is_empty() {
            "There are no backups.".to_owned()
        } else {
            lines.join("\n")
        };
        let ids: Vec<&str> = all.iter().map(|b| b.id.as_str()).collect();
        return Ok((said, serde_json::json!(ids)));
    };
    if let Some(why) = crate::server_update::server_running(&config) {
        return Err(format!("Stop the server first: {why}"));
    }
    let kept = world_backups::restore(
        &files,
        id,
        &Work {
            now: SystemClock::new().utc_now(),
            free_space: &world_backup::free_space,
            rest: &|_| {},
            stop: &Arc::new(AtomicBool::new(false)),
        },
    )
    .map_err(|why| format!("The backup was not restored: {why}"))?;
    Ok((
        format!("Restored {id}. The players and accounts it replaced are kept as {kept}."),
        serde_json::json!(kept),
    ))
}

#[cfg(test)]
mod tests {
    //! Divergence: V-daily-backup
    //! The command line asks for the list or for one backup, never both or neither.

    use super::Request;

    #[test]
    fn a_backup_is_listed_or_restored_and_never_both_or_neither() {
        let parse = |line: &str| Request::parse(line.split_whitespace().map(str::to_owned));
        assert_eq!(parse("--list"), Ok(Request::default()));
        assert_eq!(
            parse("--restore daily-20270101T120000Z --config a.toml --json"),
            Ok(Request {
                restore: Some("daily-20270101T120000Z".to_owned()),
                config: Some("a.toml".to_owned()),
                json: true,
            })
        );
        for bad in ["", "--list --restore x", "--restore", "--list --quickly"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }
}
