//! Divergence: V-daily-backup
//! The day's backup is due once the day's time has passed since the last one, by the computer's own
//! clock: once on the days the clocks change, and after a sleep; a day it fails on is skipped, and
//! a server asked for a backup makes one at once.
//! Fixture: an injected clock and time zone, and small temporary SQLite files.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use empyrean_common::clock::{Clock, VirtualClock};
use empyrean_common::database_configuration::DatabaseConfiguration;
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_server::world_backup::{self, time_of_day, Backups, Schedule};
use empyrean_store::world_backups::{self, NotMade};

fn utc(day: i32, hour: i32, minute: i32) -> DotNetDateTime {
    DotNetDateTime::new_hms(2026, 11, day, hour, minute, 0)
}

const AT_FOUR: Schedule = Schedule {
    daily: true,
    at: 4 * 60,
    keep: 7,
};

/// Five hours behind UTC.
fn east(_: DotNetDateTime) -> i32 {
    -5 * 3600
}

/// A computer at four hours behind UTC until the first of the month, 6:00 UTC, and five after: at
/// 2:00 its clocks go back to 1:00.
fn falls_back(t: DotNetDateTime) -> i32 {
    if t.ticks() < utc(1, 6, 0).ticks() {
        -4 * 3600
    } else {
        -5 * 3600
    }
}

#[test]
fn a_backup_is_due_once_the_days_time_has_passed_since_the_last() {
    let due = |now, last| AT_FOUR.is_due(now, last, &east);
    // 4:00 there is 9:00 UTC.
    assert_eq!(
        AT_FOUR.last_time(utc(10, 8, 59), &east).ticks(),
        utc(9, 9, 0).ticks()
    );
    assert_eq!(
        AT_FOUR.last_time(utc(10, 9, 0), &east).ticks(),
        utc(10, 9, 0).ticks()
    );
    assert!(due(utc(10, 15, 0), None), "never backed up");
    assert!(!due(utc(10, 8, 59), Some(utc(9, 9, 1))));
    assert!(due(utc(10, 9, 0), Some(utc(9, 9, 1))));
    assert!(!due(utc(10, 9, 2), Some(utc(10, 9, 1))));
    // Not running at 4:00, or asleep: made up for, and once.
    assert!(due(utc(10, 23, 0), Some(utc(9, 23, 0))));
    assert!(!due(utc(10, 23, 30), Some(utc(10, 23, 0))));
    // One asked for just before 4:00 is the day's; one of the evening before is not.
    assert!(!due(utc(10, 9, 0), Some(utc(10, 8, 30))));
    assert!(due(utc(10, 9, 0), Some(utc(10, 2, 0))));
    // One named for a day to come was made while the clock was wrong.
    assert!(due(utc(10, 9, 0), Some(utc(28, 9, 0))));
    let off = Schedule {
        daily: false,
        ..AT_FOUR
    };
    assert!(!off.is_due(utc(10, 9, 0), None, &east));
}

#[test]
fn the_day_the_clocks_change_has_one_backup_even_at_an_hour_that_comes_twice_or_never() {
    // 1:30 comes at 5:30 UTC, and again at 6:30.
    let half_past_one = Schedule { at: 90, ..AT_FOUR };
    let (mut last, mut made) = (Some(utc(1, 0, 0).add_hours(-18.5)), Vec::new());
    let mut now = utc(1, 0, 0);
    while now.ticks() < utc(3, 0, 0).ticks() {
        if half_past_one.is_due(now, last, &falls_back) {
            made.push(now);
            last = Some(now);
        }
        now = now.add_minutes(1.0);
    }
    assert_eq!(
        made.iter().map(|t| t.ticks()).collect::<Vec<_>>(),
        [utc(1, 5, 30), utc(2, 6, 30)].map(DotNetDateTime::ticks)
    );

    // Going forward, from 2:00 to 3:00 at 7:00 UTC, there is no 2:30.
    let forward = |t: DotNetDateTime| {
        if t.ticks() < utc(1, 7, 0).ticks() {
            -5 * 3600
        } else {
            -4 * 3600
        }
    };
    let half_past_two = Schedule { at: 150, ..AT_FOUR };
    let mut last = Some(utc(1, 0, 0).add_hours(-16.0));
    let mut made = Vec::new();
    let mut now = utc(1, 0, 0);
    while now.ticks() < utc(3, 0, 0).ticks() {
        if half_past_two.is_due(now, last, &forward) {
            made.push(now.day());
            last = Some(now);
        }
        now = now.add_minutes(1.0);
    }
    assert_eq!(made, [1, 2]);
}

#[test]
fn the_settings_say_when_and_a_time_that_is_none_is_four_oclock() {
    assert_eq!(time_of_day("4:00"), Some(240));
    assert_eq!(time_of_day("04:05"), Some(245));
    assert_eq!(time_of_day("23:59"), Some(1439));
    for bad in ["", "4", "24:00", "4:60", "4:5", "-1:00", "4:+5", ":30"] {
        assert_eq!(time_of_day(bad), None, "{bad:?}");
    }
    let config = DatabaseConfiguration::default();
    assert_eq!(Schedule::of(&config), AT_FOUR, "on, unless turned off");
    let config = DatabaseConfiguration {
        daily_backup: false,
        backup_time: "noon".to_owned(),
        backups_kept: 0,
        ..config
    };
    assert_eq!(
        Schedule::of(&config),
        Schedule {
            daily: false,
            keep: 1,
            ..AT_FOUR
        }
    );
}

/// A world's two databases in a fresh folder, and its backups on a clock at 15:00 UTC.
fn world(name: &str) -> (PathBuf, Arc<VirtualClock>, Backups) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("server-backups")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let files = vec![dir.join("shard.db"), dir.join("auth.db")];
    for file in &files {
        let conn = rusqlite::Connection::open(file).unwrap();
        conn.execute_batch("CREATE TABLE hero (name TEXT);")
            .unwrap();
    }
    let clock = Arc::new(VirtualClock::new(utc(10, 15, 0)));
    let backups = Backups {
        files,
        schedule: AT_FOUR,
        clock: clock.clone(),
        offset: Box::new(east),
        free_space: |_| None,
        tried: None,
    };
    (dir, clock, backups)
}

#[test]
fn a_server_makes_one_backup_a_day_and_a_day_without_room_for_one_is_skipped() {
    let (dir, clock, mut backups) = world("one-a-day");
    let stop = Arc::new(AtomicBool::new(false));
    assert!(backups.look(&stop).unwrap().is_ok(), "the first");
    assert!(backups.look(&stop).is_none());

    // A server started again that day goes by the files.
    backups.tried = None;
    assert!(backups.look(&stop).is_none());

    clock.set_utc(utc(11, 9, 0));
    backups.free_space = |_| Some(1 << 20);
    let made = backups.look(&stop).unwrap();
    assert!(matches!(made, Err(NotMade::NoRoom { .. })), "{made:?}");
    clock.advance(Duration::from_secs(3600));
    assert!(backups.look(&stop).is_none(), "not again that day");

    backups.free_space = |_| None;
    clock.set_utc(utc(12, 9, 0));
    assert!(backups.look(&stop).unwrap().is_ok());
    assert_eq!(world_backups::list(&backups.files).len(), 2);

    // The world as it was before one was restored is not the day's backup.
    clock.set_utc(utc(13, 9, 0));
    let id = world_backups::list(&backups.files)[0].id.clone();
    let work = world_backups::Work {
        now: clock.utc_now(),
        free_space: &|_| None,
        rest: &|_| {},
        stop: &stop,
    };
    world_backups::restore(&backups.files, &id, &work).unwrap();
    assert!(backups.look(&stop).unwrap().is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_backup_asked_for_is_made_at_once_and_answered() {
    let (dir, _, mut backups) = world("asked");
    backups.schedule.daily = false;
    let files = backups.files.clone();
    let cut_short = dir.join("shard.db.backup-daily-20260101T000000Z.partial");
    std::fs::write(&cut_short, b"x").unwrap();
    let running = world_backup::start(backups).unwrap();
    let (answer, answered) = mpsc::channel();
    running
        .asker()
        .send(Box::new(move |said| answer.send(said).unwrap()))
        .unwrap();
    let said = answered.recv_timeout(Duration::from_secs(120)).unwrap();
    assert_eq!(
        said,
        Ok("Backed up the players and accounts (16 KiB).".to_owned())
    );
    assert_eq!(world_backups::list(&files).len(), 1);
    assert!(!cut_short.exists(), "what the last run left is gone");
    running.end();
    let _ = std::fs::remove_dir_all(&dir);
}
