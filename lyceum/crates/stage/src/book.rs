//! Which slot of the card holds which thing, and what must still be written there.
//!
//! The book is the view's own copy of the card's records. Everything that changes a thing goes
//! through it, so a change costs the one record it changes however many things there are, a
//! record set to what it already is costs nothing, and what goes to the card is known without a
//! card.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;

use crate::thing::{flag, Record, What};

/// Records this close together are written as one run: a gap costs less than another write.
const GAP: usize = 16;

/// Which of the host's things stand out, as the host says it.
pub(crate) type Out = Box<dyn Fn(u64) -> bool + Send>;

/// Every thing of a view, by what it is and by its slot.
#[derive(Default)]
pub(crate) struct Book {
    records: Vec<Record>,
    held: Vec<Option<What>>,
    /// How often the changes had been asked for when what a slot holds came there.
    since: Vec<u64>,
    asked: u64,
    slots: HashMap<What, u32, BuildHasherDefault<Mix>>,
    /// The empty slots, the next to be filled last.
    free: Vec<u32>,
    /// The slots the card must still be told of.
    changed: Vec<u32>,
    selected: usize,
    /// Which of the host's things stand out, when not all do.
    out: Option<Out>,
    /// A bit for each slot, set for a host's thing that doesn't stand out, and the words of them
    /// the card must still be told of.
    faint: Vec<u32>,
    faded: Option<Range<usize>>,
}

impl std::fmt::Debug for Book {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Book")
            .field("slots", &self.records.len())
            .field("changed", &self.changed.len())
            .finish_non_exhaustive()
    }
}

impl Book {
    /// Make room for `more` things, and for half as many that may come one by one after them.
    pub fn reserve(&mut self, more: usize) {
        let more = more + more / 2;
        self.records.reserve(more);
        self.held.reserve(more);
        self.since.reserve(more);
        self.slots.reserve(more);
        self.changed.reserve(more);
    }

    /// Hold `what` as `record`, or let it go. Says whether that changed anything.
    pub fn set(&mut self, what: What, record: Option<Record>) -> bool {
        let slot = self.slots.get(&what).copied();
        match (slot, record) {
            (None, None) => false,
            (Some(slot), Some(record)) => {
                if self.records[slot as usize] == record {
                    return false;
                }
                self.write(slot, record);
                true
            }
            (Some(slot), None) => {
                self.write(slot, Record::default());
                self.held[slot as usize] = None;
                self.slots.remove(&what);
                self.free.push(slot);
                true
            }
            (None, Some(record)) => {
                let slot = self.free.pop().unwrap_or_else(|| {
                    self.records.push(Record::default());
                    self.held.push(None);
                    self.since.push(0);
                    // LINT-OK: a card holds a few million records at most.
                    #[allow(clippy::cast_possible_truncation)]
                    let last = self.records.len() as u32 - 1;
                    last
                });
                self.write(slot, record);
                self.held[slot as usize] = Some(what);
                self.since[slot as usize] = self.asked;
                self.slots.insert(what, slot);
                self.fade(slot as usize, self.is_faint(what));
                true
            }
        }
    }

    fn write(&mut self, slot: u32, record: Record) {
        let picked = |r: &Record| usize::from(r.flags() & flag::SELECTED != 0);
        let old = &mut self.records[slot as usize];
        self.selected = self.selected + picked(&record) - picked(old);
        *old = record;
        self.changed.push(slot);
    }

    /// Let only those of the host's things stand out that `out` says do, now and when more are
    /// set; with none all are alike.
    pub fn stand_out(&mut self, out: Option<Out>) {
        self.out = out;
        for slot in 0..self.held.len() {
            let faint = self.held[slot].is_some_and(|w| self.is_faint(w));
            self.fade(slot, faint);
        }
    }

    /// Whether some things may be faint.
    pub const fn has_faint(&self) -> bool {
        self.out.is_some()
    }

    fn is_faint(&self, what: What) -> bool {
        match (&self.out, what) {
            (Some(out), What::Thing(number)) => !out(number),
            _ => false,
        }
    }

    fn fade(&mut self, slot: usize, faint: bool) {
        let (word, bit) = (slot / 32, 1 << (slot % 32));
        if word >= self.faint.len() {
            self.faint.resize(word + 1, 0);
        }
        if (self.faint[word] & bit != 0) != faint {
            self.faint[word] ^= bit;
            let run = self.faded.take().unwrap_or(word..word);
            self.faded = Some(run.start.min(word)..run.end.max(word + 1));
        }
    }

    /// A bit for each slot whose thing is faint, and the words that changed since this was last
    /// asked. Slots past the end have none.
    pub fn faded(&mut self) -> (&[u32], Option<Range<usize>>) {
        let run = self.faded.take();
        (&self.faint, run)
    }

    /// The record of `what`, if it is held.
    pub fn record(&self, what: What) -> Option<&Record> {
        self.records.get(*self.slots.get(&what)? as usize)
    }

    /// What slot `slot` held when the changes were last asked for, and its record as it is now;
    /// nothing once that is gone, whatever has the slot since.
    pub fn at(&self, slot: u32) -> Option<(What, &Record)> {
        let i = slot as usize;
        let what = (*self.held.get(i)?)?;
        (self.since[i] < self.asked).then_some((what, &self.records[i]))
    }

    /// The numbers of the host's things.
    pub fn numbers(&self) -> Vec<u64> {
        let number = |w: &Option<What>| match w {
            Some(What::Thing(number)) => Some(*number),
            _ => None,
        };
        self.held.iter().filter_map(number).collect()
    }

    /// Every slot, empty ones among them.
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// How many things are selected.
    pub const fn selected(&self) -> usize {
        self.selected
    }

    /// The runs of slots changed since this was last asked.
    pub fn changes(&mut self) -> Vec<Range<usize>> {
        self.asked += 1;
        self.changed.sort_unstable();
        let mut runs: Vec<Range<usize>> = Vec::new();
        for slot in self.changed.drain(..) {
            let slot = slot as usize;
            match runs.last_mut() {
                Some(run) if slot < run.end + GAP => run.end = run.end.max(slot + 1),
                _ => runs.push(slot..slot + 1),
            }
        }
        runs
    }

    /// Whether anything changed since the changes were last asked for.
    pub fn is_changed(&self) -> bool {
        !self.changed.is_empty() || self.faded.is_some()
    }
}

/// A quick hash for the few small numbers a [`What`] is.
#[derive(Default)]
pub(crate) struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 32
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }

    fn write_u16(&mut self, v: u16) {
        self.write_u64(u64::from(v));
    }

    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(23) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }

    fn write_isize(&mut self, v: isize) {
        self.write_u64(v.cast_unsigned() as u64);
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's view)
    use super::*;

    const fn thing(number: u64) -> What {
        What::Thing(number)
    }

    fn record(cell: u32) -> Record {
        Record {
            cell,
            model: 1,
            ..Record::default()
        }
    }

    /// The one run of slots from `first` to before `end`.
    fn run(first: usize, end: usize) -> Vec<Range<usize>> {
        vec![Range { start: first, end }]
    }

    /// A book of the things 0 to 99, all told of.
    fn hundred() -> Book {
        let mut book = Book::default();
        for i in 0..100 {
            book.set(thing(i.into()), Some(record(i)));
        }
        assert_eq!(book.changes(), run(0, 100));
        book
    }

    #[test]
    fn only_what_changed_is_told_and_once() {
        let mut book = hundred();
        assert!(!book.set(thing(7), Some(record(7))), "it is that already");
        assert!(!book.is_changed());
        assert!(book.set(thing(7), Some(record(700))));
        assert!(book.set(thing(7), Some(record(701))));
        assert_eq!(book.changes(), run(7, 8));
        assert_eq!(book.changes(), []);
    }

    #[test]
    fn what_lies_close_together_is_told_as_one_run() {
        let mut book = hundred();
        for i in [40, 90, 41, 50, 20] {
            book.set(thing(i.into()), Some(record(i + 1000)));
        }
        assert_eq!(book.changes(), [20..21, 40..51, 90..91]);
    }

    #[test]
    fn a_slot_let_go_is_empty_until_something_takes_it() {
        let mut book = hundred();
        assert!(book.set(thing(30), None));
        assert!(!book.set(thing(30), None));
        assert_eq!(book.records()[30], Record::default());
        assert_eq!(book.record(thing(30)), None);
        book.set(thing(500), Some(record(5)));
        assert_eq!(book.records().len(), 100, "no slot more");
        assert_eq!(book.record(thing(500)), Some(&book.records()[30]));
        assert_eq!(book.numbers().len(), 100);
    }

    #[test]
    fn a_slot_is_named_by_what_it_held_when_it_was_told_of() {
        let mut book = hundred();
        assert_eq!(book.at(30).map(|(w, _)| w), Some(thing(30)));
        book.set(thing(30), None);
        assert_eq!(book.at(30), None);
        // Another thing has its slot, and the last picture doesn't show it there.
        book.set(thing(500), Some(record(5)));
        assert_eq!(book.at(30), None);
        book.changes();
        assert_eq!(book.at(30).map(|(w, _)| w), Some(thing(500)));
        assert_eq!(book.at(100), None);
    }

    #[test]
    fn it_knows_how_many_are_selected() {
        let mut book = hundred();
        let picked = |i: u32| Record {
            looks: flag::SELECTED << 24,
            ..record(i)
        };
        for i in [3, 4, 5] {
            book.set(thing(i.into()), Some(picked(i)));
        }
        book.set(thing(4), Some(record(4)));
        book.set(thing(5), None);
        assert_eq!(book.selected(), 1);
    }
}
