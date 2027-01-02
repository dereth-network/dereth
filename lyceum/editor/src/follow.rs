//! Follows what Edit Content saves of a world while its land is edited: the person works in both
//! windows side by side, and who they put down in one is to stand in the other.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use lyceum_foundry::standing::{stamp, stamps, Stamps};

/// How often the files are looked at.
const EVERY: Duration = Duration::from_millis(500);

/// The world's files as they were last read or saved here, if they aren't to be read again whatever
/// they are, and as they were at the last look.
#[derive(Debug, Default)]
struct Seen {
    known: Option<Stamps>,
    last: Option<Stamps>,
}

impl Seen {
    /// Whether the files, which are `now`, are to be read again: another program saved some, and is
    /// done with it, as they are the same at two looks.
    fn look(&mut self, now: Stamps) -> bool {
        let is_done = self.last.as_ref() == Some(&now);
        let reads = is_done && self.known.as_ref() != Some(&now);
        if reads {
            self.known = Some(now.clone());
        }
        self.last = Some(now);
        reads
    }

    /// `files` were written here, or removed.
    fn wrote<'f>(&mut self, files: impl IntoIterator<Item = &'f Path>) {
        let Some(known) = &mut self.known else {
            return;
        };
        for f in files {
            match stamp(f) {
                Some(s) => known.insert(f.to_owned(), Some(s)),
                None => known.remove(f),
            };
        }
    }
}

/// Looks at the world's files as long as it is held, and reads what they make when another program
/// saved some.
#[derive(Debug)]
pub struct Follow<T> {
    seen: Arc<Mutex<Seen>>,
    came: Receiver<(Stamps, T)>,
    _held: Sender<()>,
}

fn lock(seen: &Mutex<Seen>) -> MutexGuard<'_, Seen> {
    seen.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: Send + 'static> Follow<T> {
    /// Follows the world in the folder `home`, whose files were `known` when it was read, and reads
    /// it with `read`.
    pub fn start(home: PathBuf, known: Stamps, read: impl Fn() -> T + Send + 'static) -> Self {
        let (held, ends) = channel::<()>();
        let (tx, came) = channel();
        let seen = Arc::new(Mutex::new(Seen {
            known: Some(known),
            last: None,
        }));
        let shared = Arc::clone(&seen);
        let spawned = std::thread::Builder::new()
            .name("follow content".into())
            .spawn(move || {
                while ends.recv_timeout(EVERY) == Err(RecvTimeoutError::Timeout) {
                    let now = stamps(&home);
                    let reads = lock(&shared).look(now.clone());
                    if reads && tx.send((now, read())).is_err() {
                        return;
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::warn!("what Edit Content saves isn't followed: {e}");
        }
        Self {
            seen,
            came,
            _held: held,
        }
    }

    /// What was read last, once it was, and the files as they were then.
    pub fn came(&self) -> Option<(Stamps, T)> {
        self.came.try_iter().last()
    }

    /// The editor itself wrote `files`, or removed them: they are no reason to read.
    pub fn wrote<'f>(&self, files: impl IntoIterator<Item = &'f Path>) {
        lock(&self.seen).wrote(files);
    }

    /// Has them read again whatever they are.
    pub fn again(&self) {
        lock(&self.seen).known = None;
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (when another program's files are read is this editor's own)
    use super::*;

    fn files(all: &[(&str, u64)]) -> Stamps {
        let then = std::time::SystemTime::UNIX_EPOCH;
        let of = |(name, len): &(&str, u64)| (PathBuf::from(name), Some((then, *len)));
        all.iter().map(of).collect()
    }

    #[test]
    fn a_world_is_read_again_once_a_file_another_program_saves_stays_the_same() {
        let mut seen = Seen {
            known: Some(files(&[("a", 1)])),
            last: None,
        };
        assert!(!seen.look(files(&[("a", 1)])));
        assert!(!seen.look(files(&[("a", 1)])), "nothing was saved");
        assert!(!seen.look(files(&[("a", 2)])), "it may still be writing");
        assert!(!seen.look(files(&[("a", 3)])));
        assert!(seen.look(files(&[("a", 3)])));
        assert!(!seen.look(files(&[("a", 3)])), "once is enough");
        assert!(!seen.look(files(&[])));
        assert!(seen.look(files(&[])), "a file that is gone is a change");
        assert!(!seen.look(files(&[])));
        seen.known = None;
        assert!(seen.look(files(&[])), "it is asked to, with no file there");
        assert!(!seen.look(files(&[])));
    }

    #[test]
    fn what_the_editor_saves_itself_is_not_read_again_and_what_another_program_saved_with_it_is() {
        let dir = std::env::temp_dir().join(format!("lyceum-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pack")).unwrap();
        let file = |name: &str| dir.join("pack").join(name);
        for name in ["pack.toml", "gone.toml", "theirs.toml"] {
            std::fs::write(file(name), "").unwrap();
        }
        let mut seen = Seen {
            known: Some(stamps(&dir)),
            last: None,
        };
        std::fs::write(file("mine.toml"), "x").unwrap();
        std::fs::remove_file(file("gone.toml")).unwrap();
        let (mine, gone) = (file("mine.toml"), file("gone.toml"));
        seen.wrote([mine.as_path(), &gone]);
        assert!(!seen.look(stamps(&dir)));
        assert!(!seen.look(stamps(&dir)));

        std::fs::write(file("theirs.toml"), "xy").unwrap();
        std::fs::write(&mine, "xyz").unwrap();
        seen.wrote([mine.as_path()]);
        assert!(!seen.look(stamps(&dir)));
        assert!(seen.look(stamps(&dir)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
