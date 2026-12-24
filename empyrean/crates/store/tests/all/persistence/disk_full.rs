//! Divergence: V55
//! ACE: Source/ACE.Database/ShardDatabase.cs::DoSaveBiota
//! A batch that finds the disk full is rolled back whole, and each of its jobs is tried once more,
//! alone, in its own transaction, as ACE tries a failed save once more: a job that commits reports
//! true; one that fails again reports false, with ACE's two failure lines and nothing of it
//! written. Nothing is written outside a transaction or twice, the writer goes on, and the next
//! batch commits once there is room. A transaction lost for another reason stops the writer.
//! Fixture: SQLite shard files in a temporary folder, on a disk the test fills and empties by
//! capping the database's page count.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use empyrean_common::clock::VirtualClock;
use empyrean_common::dotnet::DotNetDict;
use empyrean_entity::enums::{PropertyInt, PropertyString};
use empyrean_entity::Biota;
use empyrean_store::models::shard::Biota as DbBiota;
use empyrean_store::models::shard::Character;
use empyrean_store::serialized_shard_database::Callback;
use empyrean_store::shard_database::{BiotaQuery, CharacterQuery, PopulatedCollectionFlags};
use empyrean_store::{ShardDatabase, ShardHandle, SqliteShard, StoreError};

use crate::support::log_capture::capture;

/// The stand-in for the world: records what the callbacks saw.
#[derive(Debug, Default)]
struct World {
    log: Vec<String>,
}

/// The disk under a shard file.
#[derive(Debug, Default)]
struct Disk {
    /// No room: the database cannot grow by a page.
    full: AtomicBool,
    /// The write that finds the disk full runs with a statement journal (as a write through a
    /// trigger, of several rows or with a cascade does), so SQLite rolls back only that statement
    /// and the transaction goes on. Without one, SQLite rolls the whole transaction back itself.
    statement_journal: bool,
    /// The next write of this biota (when not 0) finds its transaction rolled back by SQLite, for
    /// a reason other than a full disk.
    lose_transaction_at: AtomicUsize,
}

/// A SQLite shard on a [`Disk`]. While the disk is full, the database is capped at its size when
/// a batch begins, so a write that needs another page fails with SQLite's own `SQLITE_FULL`.
#[derive(Debug)]
struct OnDisk {
    inner: SqliteShard,
    disk: Arc<Disk>,
}

impl OnDisk {
    /// While the disk is full, the database cannot grow past its size now.
    fn cap(&self) {
        let c = self.inner.connection();
        let cap: i64 = if self.disk.full.load(Ordering::SeqCst) {
            c.query_row("PRAGMA page_count", [], |r| r.get(0))
                .expect("page count")
        } else {
            i64::from(u32::MAX >> 1)
        };
        c.pragma_update(None, "max_page_count", cap)
            .expect("cap the database");
    }
}

impl ShardDatabase for OnDisk {
    fn load_biota_row(&mut self, id: u32) -> Result<Option<DbBiota>, StoreError> {
        self.inner.load_biota_row(id)
    }
    fn load_biota_collections(
        &mut self,
        b: &mut DbBiota,
        f: PopulatedCollectionFlags,
    ) -> Result<(), StoreError> {
        self.inner.load_biota_collections(b, f)
    }
    fn write_biota(&mut self, b: &mut DbBiota) -> Result<(), StoreError> {
        let id = usize::try_from(b.id).unwrap();
        if self
            .disk
            .lose_transaction_at
            .compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            self.inner
                .connection()
                .execute_batch("ROLLBACK")
                .expect("roll back");
        }
        self.inner.write_biota(b)
    }
    fn delete_biota(&mut self, id: u32) -> Result<(), StoreError> {
        self.inner.delete_biota(id)
    }
    fn query_biota_ids(&mut self, q: BiotaQuery) -> Result<Vec<u32>, StoreError> {
        self.inner.query_biota_ids(q)
    }
    fn count_biotas(&mut self) -> Result<i64, StoreError> {
        self.inner.count_biotas()
    }
    fn query_characters(&mut self, q: CharacterQuery<'_>) -> Result<Vec<Character>, StoreError> {
        self.inner.query_characters(q)
    }
    fn load_character_properties(&mut self, c: &mut Character) -> Result<(), StoreError> {
        self.inner.load_character_properties(c)
    }
    fn write_character(&mut self, c: &Character) -> Result<(), StoreError> {
        self.inner.write_character(c)
    }
    fn begin_batch(&mut self) -> Result<(), StoreError> {
        self.cap();
        self.inner.begin_batch()
    }
    fn begin_retry(&mut self) -> Result<(), StoreError> {
        self.cap();
        self.inner.begin_retry()
    }
    fn commit_batch(&mut self) -> Result<(), StoreError> {
        self.inner.commit_batch()
    }
    fn rollback_batch(&mut self) {
        self.inner.rollback_batch();
    }
}

/// A shard file of its own, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "empyrean-store-disk-full-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("make the folder");
        Self(dir)
    }

    fn shard(&self) -> PathBuf {
        self.0.join("shard.db")
    }

    fn visible(&self) -> Vec<(u32, i64)> {
        visible(&self.shard())
    }
}

/// Biota ids, each with how many int rows it has.
type Visible = Vec<(u32, i64)>;

/// The biota ids any reader of the shard file sees, each with how many int rows it has.
fn visible(shard: &Path) -> Visible {
    let c = rusqlite::Connection::open(shard).expect("open a reader");
    let mut stmt = c
        .prepare(
            "SELECT id, (SELECT COUNT(*) FROM biota_properties_int WHERE object_Id = biota.id) \
             FROM biota ORDER BY id",
        )
        .expect("prepare");
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .expect("query");
    rows.collect::<Result<_, _>>().expect("rows")
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn on_disk(folder: &Folder, disk: &Arc<Disk>) -> Box<dyn ShardDatabase> {
    let inner = SqliteShard::open(folder.shard()).expect("open the shard");
    if disk.statement_journal {
        inner
            .connection()
            .execute_batch(
                "CREATE TEMP TABLE strings_written (n); \
                 CREATE TEMP TRIGGER journal AFTER INSERT ON main.biota_properties_string \
                 BEGIN INSERT INTO strings_written VALUES (1); END;",
            )
            .expect("add the trigger");
    }
    Box::new(OnDisk {
        inner,
        disk: Arc::clone(disk),
    })
}

const ID: u32 = 0x8000_0000;

/// A small save: one int property, which fits in the pages the database has.
fn small(n: u32) -> Biota {
    let mut ints = DotNetDict::new();
    ints.insert(PropertyInt(1), i32::try_from(n).unwrap());
    Biota {
        id: ID + n,
        weenie_class_id: 1,
        properties_int: Some(ints),
        ..Default::default()
    }
}

/// A save that needs new pages: a long description besides its int.
fn large(n: u32) -> Biota {
    let mut b = small(n);
    let mut strings = DotNetDict::new();
    strings.insert(PropertyString(16), "x".repeat(40_000));
    b.properties_string = Some(strings);
    b
}

fn note(tag: &'static str) -> Option<Callback<World, bool>> {
    Some(Box::new(move |w: &mut World, ok| {
        w.log.push(format!("{tag} {ok}"))
    }))
}

/// How long a test waits for the database thread before calling it hung.
const HANG: Duration = Duration::from_secs(60);

/// Runs the callbacks the database thread hands back until `n` have run.
fn wait_for(h: &ShardHandle<World>, w: &mut World, n: usize) {
    let start = Instant::now();
    while w.log.len() < n {
        h.drain(w);
        assert!(start.elapsed() < HANG, "the database thread hung");
        std::thread::yield_now();
    }
}

#[test]
fn a_disk_full_batch_tries_each_job_once_alone_and_reports_the_ones_that_still_fail_false() {
    for statement_journal in [false, true] {
        let folder = Folder::new(if statement_journal {
            "statement"
        } else {
            "transaction"
        });
        let disk = Arc::new(Disk {
            statement_journal,
            ..Disk::default()
        });
        let mut h: ShardHandle<World> =
            ShardHandle::new(on_disk(&folder, &disk), Arc::new(VirtualClock::default()));
        h.start();
        let label = if statement_journal {
            "only the statement rolled back"
        } else {
            "the transaction rolled back"
        };

        disk.full.store(true, Ordering::SeqCst);
        {
            // The thread takes a first job and waits for the database; the jobs queued after it
            // then run as one batch.
            let held = h.base_database();
            h.get_max_guid_found_in_range(ID, ID + 0xFFFF, None);
            while h.queue_count() > 0 {
                std::thread::yield_now();
            }
            h.save_biota(small(1), note("1"));
            h.save_biota(large(2), note("2"));
            h.save_biota(small(3), note("3"));
            h.save_biotas_in_parallel(vec![small(5), large(6), small(7)], note("5-7"), false);
            drop(held);
        }
        let mut w = World::default();
        wait_for(&h, &mut w, 4);
        assert_eq!(
            w.log,
            ["1 true", "2 false", "3 true", "5-7 false"],
            "{label}: each job tried once more alone; the ones that still fail report false"
        );
        assert_eq!(
            folder.visible(),
            [1, 3].map(|n| (ID + n, 1)),
            "{label}: no failed job is written, in part or whole; the rest are written once"
        );
        assert!(!h.is_writer_stopped(), "{label}: the writer goes on");

        disk.full.store(false, Ordering::SeqCst);
        h.save_biota(large(8), note("8"));
        wait_for(&h, &mut w, 5);
        assert_eq!(w.log[4], "8 true", "{label}: the next batch commits");
        assert_eq!(folder.visible(), [1, 3, 8].map(|n| (ID + n, 1)));
        h.stop();
    }
}

/// Not ACE: writes made together are one job, so when one of them finds the disk full none is
/// written, though the others would fit.
#[test]
fn writes_made_together_are_all_undone_when_one_finds_the_disk_full() {
    struct Server {
        shard: ShardHandle<Server>,
        log: Vec<String>,
    }
    let note = |tag: &'static str| -> Option<Callback<Server, bool>> {
        Some(Box::new(move |s, ok| s.log.push(format!("{tag} {ok}"))))
    };
    for statement_journal in [false, true] {
        let folder = Folder::new(if statement_journal {
            "together-statement"
        } else {
            "together-transaction"
        });
        let disk = Arc::new(Disk {
            statement_journal,
            ..Disk::default()
        });
        let clock = Arc::new(VirtualClock::default());
        let mut s = Server {
            shard: ShardHandle::synchronous(on_disk(&folder, &disk), clock),
            log: Vec::new(),
        };
        s.shard.save_biota(small(1), None);
        for full in [true, false] {
            disk.full.store(full, Ordering::SeqCst);
            ShardHandle::together(
                &mut s,
                |s| &s.shard,
                |s| {
                    s.shard.remove_biota(ID + 1, note("1"));
                    s.shard.save_biota(large(2), note("2"));
                    s.shard.save_biota(small(3), note("3"));
                },
            );
            for c in s.shard.take_completed() {
                c(&mut s);
            }
            let ok = !full;
            assert_eq!(s.log, ["1", "2", "3"].map(|n| format!("{n} {ok}")));
            s.log.clear();
            let there: &[u32] = if full { &[1] } else { &[2, 3] };
            let there: Vec<_> = there.iter().map(|n| (ID + n, 1)).collect();
            assert_eq!(folder.visible(), there);
        }
    }
}

#[test]
fn a_save_that_fails_on_a_full_disk_logs_aces_two_failure_lines_and_nothing_more() {
    for statement_journal in [false, true] {
        let folder = Folder::new(if statement_journal {
            "lines-statement"
        } else {
            "lines-transaction"
        });
        let disk = Arc::new(Disk {
            statement_journal,
            ..Disk::default()
        });
        let h: ShardHandle<World> =
            ShardHandle::synchronous(on_disk(&folder, &disk), Arc::new(VirtualClock::default()));

        let ((), lines) = capture(|| {
            disk.full.store(true, Ordering::SeqCst);
            h.save_biotas_in_parallel(vec![small(1), large(2), small(3)], note("full"), false);
            disk.full.store(false, Ordering::SeqCst);
            h.save_biota(large(4), note("room"));
        });

        let database: Vec<(log::Level, &str)> = lines
            .iter()
            .filter(|(_, l)| l.starts_with("[DATABASE]"))
            .map(|(level, l)| (*level, l.as_str()))
            .collect();
        assert_eq!(
            database,
            [
                (
                    log::Level::Error,
                    "[DATABASE] DoSaveBiota 0x80000002: failed first attempt with exception: SQLite: database or disk is full"
                ),
                (
                    log::Level::Error,
                    "[DATABASE] DoSaveBiota 0x80000002: failed second attempt with exception: SQLite: database or disk is full"
                ),
            ],
            "statement journal {statement_journal}"
        );
        let mut w = World::default();
        h.drain(&mut w);
        assert_eq!(w.log, ["full false", "room true"]);
        assert!(!h.is_writer_stopped());
        assert_eq!(folder.visible(), [(ID + 4, 1)]);
    }
}

#[test]
fn a_transaction_lost_for_another_reason_stops_the_writer_and_nothing_is_written_outside_it() {
    let folder = Folder::new("other");
    let disk = Arc::new(Disk::default());
    let h: ShardHandle<World> =
        ShardHandle::synchronous(on_disk(&folder, &disk), Arc::new(VirtualClock::default()));
    disk.lose_transaction_at
        .store(usize::try_from(ID + 2).unwrap(), Ordering::SeqCst);
    h.save_biotas_in_parallel(vec![small(1), small(2), small(3)], note("batch"), false);
    h.save_biota(small(4), note("4"));

    let mut w = World::default();
    h.drain(&mut w);
    assert_eq!(w.log, ["batch false", "4 false"]);
    assert!(h.is_writer_stopped());
    assert_eq!(
        folder.visible(),
        [],
        "no save of the batch was written on its own after its transaction was lost"
    );
}
