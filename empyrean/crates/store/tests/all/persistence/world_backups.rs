//! Divergence: V-daily-backup
//! A world's players and accounts are backed up together while they are written to, as they were at
//! one moment; the copy is checked; nothing is left of one that stops, fails or finds no room; each
//! kind of backup pushes out only its own; restoring one puts the databases back and keeps the
//! ones it replaces, damaged or not.
//! Fixture: temporary SQLite files with a small synthetic table, and an injected clock.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use empyrean_common::backups::{self, BEFORE_RESTORE, DAILY};
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_store::upgrade::{self, UpgradePolicy};
use empyrean_store::world_backups::{self, back_up, restore, NotMade, Work, ROOM_LEFT};
use rusqlite::Connection;

/// A fresh folder for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("world-backups")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A database with one row of `text`, open as the server keeps it.
fn database(file: &Path, text: &str) -> Connection {
    let conn = Connection::open(file).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.execute_batch("CREATE TABLE hero (name TEXT NOT NULL);")
        .unwrap();
    add(&conn, text);
    conn
}

fn add(conn: &Connection, text: &str) {
    conn.execute("INSERT INTO hero VALUES (?1)", [text])
        .unwrap();
}

/// The names in the database at `file`, each at most ten letters of it.
fn names(file: &Path) -> Vec<String> {
    let conn = Connection::open(file).unwrap();
    let mut rows = conn
        .prepare("SELECT substr(name, 1, 10) FROM hero ORDER BY rowid")
        .unwrap();
    let names = rows.query_map([], |r| r.get(0)).unwrap();
    names.map(Result::unwrap).collect()
}

/// Everything in `dir`, sorted.
fn all_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn day(day: i32) -> DotNetDateTime {
    DotNetDateTime::new_hms(2027, 1, day, 12, 0, 0)
}

/// Runs `f` with a [`Work`] of plenty of room at noon of `on`.
fn at<R>(on: i32, f: impl FnOnce(&Work) -> R) -> R {
    f(&Work {
        now: day(on),
        free_space: &|_| Some(u64::MAX),
        rest: &|_| {},
        stop: &Arc::new(AtomicBool::new(false)),
    })
}

#[test]
fn both_databases_are_backed_up_as_they_were_when_it_began_while_the_server_writes() {
    let dir = scratch("while-written");
    let files = [dir.join("shard.db"), dir.join("auth.db")];
    // Large enough for several steps, and still in the write-ahead log.
    let shard = database(&files[0], &"Asheron".repeat(3 << 20));
    let auth = database(&files[1], "account");
    let rests = Cell::new(0);
    let made = back_up(
        &files,
        7,
        &Work {
            now: day(1),
            free_space: &|_| Some(u64::MAX),
            rest: &|_| {
                rests.set(rests.get() + 1);
                assert!(rests.get() < 100, "it begins again at each write");
                add(&shard, "Bael");
                add(&auth, "another");
            },
            stop: &Arc::new(AtomicBool::new(false)),
        },
    )
    .unwrap();

    assert!(rests.get() >= 4, "{} rests", rests.get());
    assert!(made.bytes > 21 << 20, "{}", made.bytes);
    assert_eq!(made.id, "daily-20270101T120000Z");
    let copies = [
        dir.join("shard.db.backup-daily-20270101T120000Z"),
        dir.join("auth.db.backup-daily-20270101T120000Z"),
    ];
    assert_eq!(names(&copies[0]), ["AsheronAsh"]);
    assert_eq!(names(&copies[1]), ["account"]);
    let listed = world_backups::list(&files);
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].made.ticks(), listed[0].bytes),
        (day(1).ticks(), made.bytes)
    );

    // What was written meanwhile is in the database, and in the next one.
    assert_eq!(names(&files[0]).len(), 1 + rests.get());
    let next = at(2, |work| back_up(&files, 7, work)).unwrap();
    let next = backups::named(&files[0], &next.id);
    assert_eq!(names(&next).len(), 1 + rests.get());
    drop((shard, auth));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn each_kind_of_backup_pushes_out_only_its_own() {
    let dir = scratch("own-only");
    let file = dir.join("shard.db");
    let conn = database(&file, "Asheron");
    drop(conn);
    let unfinished = [
        "shard.db.backup-shard-v1-v2-20260101T000000Z.partial",
        "shard.db.backup-daily-20260101T000000Z.partial",
        "shard.db.backup-daily-20260101T000000Z.partial-wal",
    ];
    for n in unfinished {
        std::fs::write(dir.join(n), b"x").unwrap();
    }
    let others = [
        "shard.db.backup-before-restore-20260101T000000Z",
        "shard.db.backup-shard-v1-v2-20260101T000000Z",
        "shard.db.backup-update-v1-v2-20260102T000000Z",
        "shard.db.backup-daily-notes-20260102T000000Z",
    ];
    for n in others {
        std::fs::write(dir.join(n), b"x").unwrap();
    }
    for d in 1..=4 {
        // The accounts are in the same file, which is copied once.
        at(d, |work| back_up(&[file.clone(), file.clone()], 2, work)).unwrap();
    }
    assert_eq!(
        backups::list_of(&file, None, DAILY),
        [3, 4].map(|d| dir.join(format!("shard.db.backup-daily-2027010{d}T120000Z")))
    );
    for n in others {
        assert!(dir.join(n).exists(), "{n} was removed");
    }
    assert!(dir.join(unfinished[0]).exists(), "an upgrade's own");
    assert!(!dir.join(unfinished[1]).exists() && !dir.join(unfinished[2]).exists());

    // Nor does the backup before an update take a daily one, or count it among its three.
    for _ in 0..4 {
        upgrade::snapshot(&file, "update-v2-v3", &UpgradePolicy::default()).unwrap();
    }
    assert_eq!(backups::list(&file, None).len(), 3);
    assert_eq!(backups::list_of(&file, None, DAILY).len(), 2);
    assert!(dir.join(others[0]).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_backup_with_too_little_room_or_that_stops_or_fails_leaves_nothing_and_takes_no_older_one() {
    let dir = scratch("nothing-left");
    let files = [dir.join("auth.db"), dir.join("shard.db")];
    let auth = database(&files[0], "account");
    let shard = database(&files[1], &"Asheron".repeat(3 << 20));
    at(1, |work| back_up(&files, 1, work)).unwrap();
    let before = all_in(&dir);

    let stop = Arc::new(AtomicBool::new(false));
    let mut work = Work {
        now: day(2),
        free_space: &|_| Some(ROOM_LEFT + (20 << 20)),
        rest: &|_| stop.store(true, Ordering::Relaxed),
        stop: &stop,
    };
    let why = back_up(&files, 1, &work).unwrap_err();
    assert!(matches!(why, NotMade::NoRoom { .. }), "{why}");
    let said = why.to_string();
    assert!(
        said.starts_with("the disk has 276 MiB free, and a backup needs 27"),
        "{said}"
    );
    assert_eq!(all_in(&dir), before);

    work.free_space = &|_| None;
    assert_eq!(back_up(&files, 1, &work).unwrap_err(), NotMade::Stopped);
    assert_eq!(all_in(&dir), before);

    // The second of the two can't be read: the first, copied by then, goes too.
    drop((auth, shard));
    std::fs::write(&files[1], [b'x'; 8192]).unwrap();
    let why = at(2, |work| back_up(&files, 1, work)).unwrap_err();
    assert!(
        matches!(&why, NotMade::Failed(w) if w.contains("shard.db")),
        "{why}"
    );
    let left = all_in(&dir);
    assert_eq!(
        left.iter().filter(|n| n.contains(".backup-")).count(),
        2,
        "{left:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A page that went bad on the disk is copied as it is, and the check finds it.
#[test]
fn a_damaged_database_makes_no_backup() {
    let dir = scratch("damaged");
    let file = dir.join("shard.db");
    let conn = database(&file, "Asheron");
    for i in 0..2000 {
        add(&conn, &format!("hero {i}"));
    }
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
        .unwrap();
    drop(conn);
    let mut bytes = std::fs::read(&file).unwrap();
    let middle = bytes.len() / 2 / 4096 * 4096;
    bytes[middle..middle + 4096].fill(0xFF);
    std::fs::write(&file, bytes).unwrap();

    let why = at(1, |work| back_up(std::slice::from_ref(&file), 7, work)).unwrap_err();
    assert!(why.to_string().contains("the copy is damaged"), "{why}");
    assert_eq!(all_in(&dir), ["shard.db"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn restoring_a_backup_puts_both_databases_back_and_keeps_the_ones_it_replaces() {
    let dir = scratch("restore");
    let files = [dir.join("shard.db"), dir.join("auth.db")];
    let (shard, auth) = (
        database(&files[0], "Asheron"),
        database(&files[1], "account"),
    );
    let daily = at(1, |work| back_up(&files, 7, work)).unwrap();
    add(&shard, "Bael");
    add(&auth, "another");
    drop((shard, auth));

    let kept = at(2, |work| restore(&files, &daily.id, work)).unwrap();
    assert_eq!(names(&files[0]), ["Asheron"]);
    assert_eq!(names(&files[1]), ["account"]);
    assert_eq!(kept, "before-restore-20270102T120000Z");
    let listed = world_backups::list(&files);
    assert_eq!(
        listed
            .iter()
            .map(|b| (b.id.as_str(), b.before_restore))
            .collect::<Vec<_>>(),
        [(kept.as_str(), true), (daily.id.as_str(), false)]
    );

    // Restoring that one undoes it.
    at(3, |work| restore(&files, &kept, work)).unwrap();
    assert_eq!(names(&files[0]), ["Asheron", "Bael"]);
    assert_eq!(names(&files[1]), ["account", "another"]);

    // Of these, the newest three stay, and no daily one goes for them.
    for d in 4..9 {
        at(d, |work| restore(&files, &daily.id, work)).unwrap();
    }
    assert_eq!(backups::list_of(&files[1], None, BEFORE_RESTORE).len(), 3);
    assert_eq!(backups::list_of(&files[1], None, DAILY).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// When the databases are broken, or gone, is when a backup is wanted most. What a server that
/// never stopped cleanly wrote last is in the log beside its database, and is kept with it.
#[test]
fn a_backup_can_be_restored_over_a_damaged_or_missing_database_or_one_cut_off() {
    let dir = scratch("over-damage");
    let files = [dir.join("shard.db"), dir.join("auth.db")];
    let (shard, auth) = (
        database(&files[0], "Asheron"),
        database(&files[1], "account"),
    );
    let daily = at(1, |work| back_up(&files, 7, work)).unwrap();

    // Cut off: the files as they are while still open, the last row in the log alone.
    add(&shard, "Bael");
    let log = |f: &Path| backups::companions(f)[1].clone();
    let cut_off = [&files[0], &log(&files[0])].map(|f| (f.clone(), std::fs::read(f).unwrap()));
    drop((shard, auth));
    for (file, bytes) in &cut_off {
        std::fs::write(file, bytes).unwrap();
    }
    let kept = at(2, |work| restore(&files, &daily.id, work)).unwrap();
    assert_eq!(names(&files[0]), ["Asheron"]);
    at(3, |work| restore(&files, &kept, work)).unwrap();
    assert_eq!(
        names(&files[0]),
        ["Asheron", "Bael"],
        "its log came back with it"
    );

    std::fs::write(&files[0], b"no database").unwrap();
    std::fs::remove_file(&files[1]).unwrap();
    at(4, |work| restore(&files, &daily.id, work)).unwrap();
    assert_eq!(names(&files[0]), ["Asheron"]);
    assert_eq!(names(&files[1]), ["account"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_backup_or_one_that_is_not_whole_is_not_restored_and_the_databases_stay() {
    let dir = scratch("bad-backup");
    let files = [dir.join("shard.db"), dir.join("auth.db")];
    drop((
        database(&files[0], "Asheron"),
        database(&files[1], "account"),
    ));
    let daily = at(1, |work| back_up(&files, 7, work)).unwrap();
    let auth = backups::named(&files[1], &daily.id);
    std::fs::write(&auth, b"no database").unwrap();
    let before = all_in(&dir);
    assert!(at(2, |work| restore(&files, &daily.id, work)).is_err());
    assert_eq!(all_in(&dir), before);
    assert_eq!(names(&files[0]), ["Asheron"]);
    assert_eq!(names(&files[1]), ["account"]);

    std::fs::remove_file(&auth).unwrap();
    assert!(world_backups::list(&files).is_empty());
    assert!(at(2, |work| restore(&files, &daily.id, work)).is_err());
    assert_eq!(names(&files[0]), ["Asheron"]);
    let _ = std::fs::remove_dir_all(&dir);
}
