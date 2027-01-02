//! Not ACE: the players and accounts are backed up once a day while the server runs
//! (`database.daily_backup`), and when `backup-world` asks.
//!
//! A thread of its own makes the backup ([`empyrean_store::world_backups`]), so the world never
//! waits for one: it copies a few MiB, rests as long as that took, and goes on. Once a minute it
//! looks at the clock, and a backup is due when the last one is older than the last time it was
//! `database.backup_time`. So a server that wasn't running then, or a computer that was asleep,
//! gets one soon after, and one that restarts often gets one a day all the same. One that fails, or
//! that the disk has no room for, is said in the log, and tried again at the next day's time.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDateTime, TimeZone};
use empyrean_common::clock::Clock;
use empyrean_common::database_configuration::{DatabaseConfiguration, DEFAULT_BACKUP_TIME};
use empyrean_common::dotnet::datetime::{DotNetDateTime, TICKS_PER_SECOND};
use empyrean_store::upgrade::size_text;
use empyrean_store::world_backups::{self, NotMade, Work, WorldBackup};

/// How long the thread waits after start-up, and between two looks at the clock.
const LOOK_EVERY: Duration = Duration::from_secs(60);

/// The shortest and the longest rest between two steps of a copy.
const REST: (Duration, Duration) = (Duration::from_millis(5), Duration::from_secs(1));

const HOUR: f64 = 3600.0;

/// A backup made this long before the day's time is that day's: one asked for just before it, or
/// the one made when the clocks go back and the same time comes twice.
const CLOSE_ENOUGH: f64 = 2.0 * HOUR;

/// Seconds this computer's own time is ahead of UTC at a moment in UTC.
pub type Offset = dyn Fn(DotNetDateTime) -> i32 + Send;

/// When backups are made, and how many are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    /// Once a day; off, only when asked.
    pub daily: bool,
    /// The time of day, in minutes since midnight by this computer's clock.
    pub at: u32,
    /// How many are kept.
    pub keep: usize,
}

/// A time of day, `H:MM`, in minutes since midnight.
#[must_use]
pub fn time_of_day(text: &str) -> Option<u32> {
    let (hour, minute) = text.trim().split_once(':')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !digits(hour) || !digits(minute) || minute.len() != 2 {
        return None;
    }
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

impl Schedule {
    /// What `[database]` says; a time it can't be is said in the log, and the default taken.
    #[must_use]
    pub fn of(config: &DatabaseConfiguration) -> Self {
        let at = time_of_day(&config.backup_time).unwrap_or_else(|| {
            log::warn!(
                "database.backup_time is {:?}, which is not a time of day from \"0:00\" to \"23:59\"; using \"{DEFAULT_BACKUP_TIME}\"",
                config.backup_time
            );
            time_of_day(DEFAULT_BACKUP_TIME).unwrap_or_default()
        });
        Self {
            daily: config.daily_backup,
            at,
            keep: usize::try_from(config.backups_kept.max(1)).unwrap_or(usize::MAX),
        }
    }

    /// The last time it was this time of day, in UTC, at `now` (UTC), as the clock shows it now: an
    /// hour off for a time before the clocks changed, which [`CLOSE_ENOUGH`] allows for.
    #[must_use]
    pub fn last_time(&self, now: DotNetDateTime, offset: &Offset) -> DotNetDateTime {
        let shifted = |t: DotNetDateTime, by: i32| t.add_ticks(i64::from(by) * TICKS_PER_SECOND);
        let ahead = offset(now);
        let of_day = |day: DotNetDateTime| shifted(day.add_minutes(f64::from(self.at)), -ahead);
        let today = shifted(now, ahead).date();
        let time = of_day(today);
        if time.ticks() > now.ticks() {
            of_day(today.add_days(-1.0))
        } else {
            time
        }
    }

    /// Whether the day's backup is due at `now` (UTC), when the last was made at `last`.
    #[must_use]
    pub fn is_due(
        &self,
        now: DotNetDateTime,
        last: Option<DotNetDateTime>,
        offset: &Offset,
    ) -> bool {
        if !self.daily {
            return false;
        }
        let close = self.last_time(now, offset).add_seconds(-CLOSE_ENOUGH);
        // One from a later day was made while the clock was wrong.
        let wrong = now.add_days(1.0);
        !last.is_some_and(|t| t.ticks() >= close.ticks() && t.ticks() <= wrong.ticks())
    }
}

/// Seconds this computer's own time is ahead of UTC at `utc`.
#[must_use]
pub fn local_offset(utc: DotNetDateTime) -> i32 {
    use chrono::Offset as _;
    let seconds = (utc.ticks() - DotNetDateTime::UNIX_EPOCH.ticks()).div_euclid(TICKS_PER_SECOND);
    let utc: NaiveDateTime = chrono::DateTime::from_timestamp(seconds, 0)
        .unwrap_or_default()
        .naive_utc();
    Local.offset_from_utc_datetime(&utc).fix().local_minus_utc()
}

/// How many bytes are free where `dir` is.
#[must_use]
pub fn free_space(dir: &Path) -> Option<u64> {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    fs4::available_space(dir).ok()
}

/// Rests as long as the last step took.
pub fn rest(took: Duration) {
    std::thread::sleep(took.clamp(REST.0, REST.1));
}

/// Told how a backup that was asked for went.
pub type Answer = Box<dyn FnOnce(Result<String, String>) + Send>;

/// The backups of one server.
pub struct Backups {
    /// The shard and authentication databases.
    pub files: Vec<PathBuf>,
    /// When they are made.
    pub schedule: Schedule,
    /// The server's clock.
    pub clock: Arc<dyn Clock>,
    /// How far this computer's time is ahead of UTC.
    pub offset: Box<Offset>,
    /// How many bytes are free where a folder is.
    pub free_space: fn(&Path) -> Option<u64>,
    /// When one was last begun, whether or not it was made.
    pub tried: Option<DotNetDateTime>,
}

impl std::fmt::Debug for Backups {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Backups")
            .field("files", &self.files)
            .field("schedule", &self.schedule)
            .field("tried", &self.tried)
            .finish_non_exhaustive()
    }
}

impl Backups {
    /// Makes the day's backup when it is due, and says in the log how it went.
    pub fn look(&mut self, stop: &Arc<AtomicBool>) -> Option<Result<WorldBackup, NotMade>> {
        let now = self.clock.utc_now();
        let made = world_backups::list(&self.files)
            .into_iter()
            .find(|b| !b.before_restore)
            .map(|b| b.made);
        let last = made.max_by_ticks(self.tried);
        self.schedule
            .is_due(now, last, &*self.offset)
            .then(|| self.make(stop))
    }

    /// Makes one now, and says in the log how it went.
    pub fn make(&mut self, stop: &Arc<AtomicBool>) -> Result<WorldBackup, NotMade> {
        let now = self.clock.utc_now();
        self.tried = Some(now);
        let began = Instant::now();
        let made = world_backups::back_up(
            &self.files,
            self.schedule.keep,
            &Work {
                now,
                free_space: &self.free_space,
                rest: &rest,
                stop,
            },
        );
        match &made {
            Ok(backup) => {
                let all = world_backups::list(&self.files);
                let kept: Vec<u64> = all
                    .iter()
                    .filter(|b| !b.before_restore)
                    .map(|b| b.bytes)
                    .collect();
                log::info!(
                    "Backed up the players and accounts as {} ({} in {:.0} s). The {} kept take {}",
                    backup.id,
                    size_text(backup.bytes),
                    began.elapsed().as_secs_f64(),
                    kept.len(),
                    size_text(kept.iter().sum())
                );
            }
            Err(NotMade::Stopped) => {}
            Err(why) => log::warn!("No backup of the players and accounts was made: {why}"),
        }
        made
    }
}

/// The later of two moments, either of which may be missing.
trait MaxByTicks {
    fn max_by_ticks(self, other: Self) -> Self;
}

impl MaxByTicks for Option<DotNetDateTime> {
    fn max_by_ticks(self, other: Self) -> Self {
        self.into_iter().chain(other).max_by_key(|t| t.ticks())
    }
}

/// The thread that makes the backups.
#[derive(Debug)]
pub struct Running {
    asks: Sender<Answer>,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

/// Starts the thread, which first removes what a backup cut short by the last run left.
///
/// # Errors
/// When the system starts no thread.
pub fn start(mut backups: Backups) -> std::io::Result<Running> {
    let (asks, asked) = mpsc::channel::<Answer>();
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("Backups".to_owned())
        .spawn(move || {
            world_backups::clear_unfinished(&backups.files);
            loop {
                let ask = asked.recv_timeout(LOOK_EVERY);
                if stopping.load(Ordering::Relaxed) {
                    return;
                }
                match ask {
                    Ok(answer) => {
                        answer(match backups.make(&stopping) {
                            Ok(b) => Ok(format!(
                                "Backed up the players and accounts ({}).",
                                size_text(b.bytes)
                            )),
                            Err(why) => Err(format!("No backup was made: {why}.")),
                        });
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        backups.look(&stopping);
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        })?;
    Ok(Running { asks, stop, thread })
}

impl Running {
    /// What asks for a backup now.
    #[must_use]
    pub fn asker(&self) -> Sender<Answer> {
        self.asks.clone()
    }

    /// Stops the backup being made, if one is: what it wrote is removed.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Stops, and waits until the databases are no longer open here.
    pub fn end(self) {
        self.stop();
        // An answer nobody waits for wakes the thread.
        let _ = self.asks.send(Box::new(|_| {}));
        if self.thread.join().is_err() {
            log::error!("The backup thread ended with a panic");
        }
    }
}
