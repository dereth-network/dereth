//! How far the opening of a world is. Its files are read once and kept, which takes a second from
//! then on; the first time it may take a minute, and whoever waits wants to see that it goes on.

use std::sync::atomic::{AtomicUsize, Ordering};

/// How many files of rows have to be read, and how many were.
#[derive(Debug, Default)]
pub struct Far {
    read: AtomicUsize,
    all: AtomicUsize,
}

impl Far {
    /// So many files more have to be read.
    pub(crate) fn expect(&self, files: usize) {
        self.all.fetch_add(files, Ordering::Relaxed);
    }

    /// So many more were read.
    pub(crate) fn read(&self, files: usize) {
        self.read.fetch_add(files, Ordering::Relaxed);
    }

    /// How many files were read, and how many have to be as far as it is known: none when all of
    /// the world was kept from before.
    #[must_use]
    pub fn files(&self) -> (usize, usize) {
        let read = self.read.load(Ordering::Relaxed);
        (read, self.all.load(Ordering::Relaxed).max(read))
    }
}
