//! Lists of numbers as they are kept on disk: columns whose neighbors are near each other, each
//! number written as its distance from the one before, and the whole deflated.

use std::io::{Read as _, Write as _};
use std::path::Path;

use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;

/// The most bytes a list has before it is deflated: some twenty times what any month's needs.
const MOST: u64 = 256 << 20;

/// Writes a list.
pub(crate) struct Writer(Vec<u8>);

impl Writer {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn number(&mut self, mut n: u32) {
        while n >= 0x80 {
            self.0.push((n & 0x7F) as u8 | 0x80);
            n >>= 7;
        }
        self.0.push((n & 0x7F) as u8);
    }

    pub fn text(&mut self, text: &str) {
        self.number(u32::try_from(text.len()).unwrap_or(0));
        self.0.extend_from_slice(text.as_bytes());
    }

    /// A column of numbers, as long as it is.
    pub fn column(&mut self, all: impl ExactSizeIterator<Item = u32>) {
        self.number(u32::try_from(all.len()).unwrap_or(u32::MAX));
        let mut before = 0;
        for n in all {
            // The distance to the nearer side, its sign lowest.
            let far = n.wrapping_sub(before).cast_signed();
            self.number((far << 1 ^ far >> 31).cast_unsigned());
            before = n;
        }
    }

    /// The bytes to keep, beginning with `magic`.
    pub fn finish(self, magic: [u8; 8]) -> std::io::Result<Vec<u8>> {
        let mut out = DeflateEncoder::new(magic.to_vec(), Compression::default());
        out.write_all(&self.0)?;
        out.finish()
    }
}

/// Reads a list. Whatever isn't one reads as nothing.
pub(crate) struct Reader {
    bytes: Vec<u8>,
    at: usize,
}

impl Reader {
    /// The list in the file at `path` that begins with `magic`.
    pub fn open(path: &Path, magic: [u8; 8]) -> Option<Self> {
        Self::new(&std::fs::read(path).ok()?, magic)
    }

    pub fn new(kept: &[u8], magic: [u8; 8]) -> Option<Self> {
        let mut bytes = Vec::new();
        DeflateDecoder::new(kept.strip_prefix(&magic)?)
            .take(MOST)
            .read_to_end(&mut bytes)
            .ok()?;
        Some(Self { bytes, at: 0 })
    }

    pub fn number(&mut self) -> Option<u32> {
        let mut out = 0;
        for shift in (0..35).step_by(7) {
            let b = *self.bytes.get(self.at)?;
            self.at += 1;
            out |= u32::from(b & 0x7F).checked_shl(shift)?;
            if b & 0x80 == 0 {
                return Some(out);
            }
        }
        None
    }

    pub fn text(&mut self) -> Option<String> {
        let len = self.number()? as usize;
        let end = self.at.checked_add(len)?;
        let text = std::str::from_utf8(self.bytes.get(self.at..end)?).ok()?;
        self.at = end;
        Some(text.to_owned())
    }

    pub fn column(&mut self) -> Option<Vec<u32>> {
        let len = self.number()? as usize;
        // Each takes a byte at least, so a length that can't be is no reason to make room for it.
        if len > self.bytes.len() - self.at {
            return None;
        }
        let mut before = 0u32;
        (0..len)
            .map(|_| {
                let n = self.number()?;
                before = before.wrapping_add(n >> 1 ^ (n & 1).wrapping_neg());
                Some(before)
            })
            .collect()
    }
}

/// Puts `bytes` in the file at `path` whole: whoever reads it finds the old ones or the new.
pub(crate) fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let new = path.with_extension(format!("new-{}", std::process::id()));
    let written = std::fs::File::create(&new).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    let done = written.and_then(|()| std::fs::rename(&new, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how the editor keeps lists of records)
    use super::*;

    #[test]
    fn a_list_reads_as_it_was_written() {
        let numbers = [0, 1, 2, 0xFFFF_FFFF, 0x8000_0000, 5, 5, 0x7FFF_FFFF, 0];
        let mut w = Writer::new();
        w.text("June 2003");
        w.column(numbers.into_iter());
        w.column(std::iter::empty());
        w.number(300);
        let kept = w.finish(*b"a list 1").unwrap();
        let mut r = Reader::new(&kept, *b"a list 1").unwrap();
        assert_eq!(r.text().as_deref(), Some("June 2003"));
        assert_eq!(r.column().as_deref(), Some(&numbers[..]));
        assert_eq!(r.column().as_deref(), Some(&[][..]));
        assert_eq!(r.number(), Some(300));
        assert_eq!(r.number(), None);
    }

    #[test]
    fn what_is_no_list_reads_as_nothing() {
        assert!(Reader::new(b"another file", *b"a list 1").is_none());
        assert!(Reader::new(
            b"a list 1 and then no bytes that were deflated",
            *b"a list 1"
        )
        .is_none());
        // One that says it is longer than it is.
        let mut w = Writer::new();
        w.number(u32::MAX);
        let kept = w.finish(*b"a list 1").unwrap();
        assert_eq!(Reader::new(&kept, *b"a list 1").unwrap().column(), None);
    }
}
