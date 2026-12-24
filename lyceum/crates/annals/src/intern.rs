//! Byte strings held once each and named by their place: a world's lineage says the same names and
//! the same values millions of times.

/// A count or a place as the four bytes the annals keep it in.
///
/// # Panics
/// Past four billion, far more than a world's rows.
pub(crate) fn small(n: usize) -> u32 {
    u32::try_from(n).expect("a world's annals hold fewer than four billion of anything")
}

/// Byte strings, each held once.
#[derive(Clone, Debug, Default)]
pub struct Interned {
    bytes: Vec<u8>,
    /// Where each string ends in `bytes`; it starts where the one before it ends.
    ends: Vec<u32>,
    hashes: Vec<u32>,
    /// Open addressing by hash: a string's place plus one, or 0 for an empty slot.
    slots: Vec<u32>,
}

impl Interned {
    #[must_use]
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// The bytes held, all told.
    #[must_use]
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// The string named `id`.
    #[must_use]
    pub fn get(&self, id: u32) -> &[u8] {
        let i = id as usize;
        let from = i.checked_sub(1).map_or(0, |p| self.ends[p] as usize);
        &self.bytes[from..self.ends[i] as usize]
    }

    /// The string named `id`, of text.
    #[must_use]
    pub fn text(&self, id: u32) -> &str {
        std::str::from_utf8(self.get(id)).unwrap_or_default()
    }

    /// The name of `s`, when it is held.
    #[must_use]
    pub fn find(&self, s: &[u8]) -> Option<u32> {
        if self.slots.is_empty() {
            return None;
        }
        self.slot(hash(s), s).1
    }

    /// The name of `s`, held from here on.
    pub fn intern(&mut self, s: &[u8]) -> u32 {
        self.intern_hashed(hash(s), s)
    }

    /// The name in `self` of each of `other`'s strings, all held from here on.
    pub(crate) fn absorb(&mut self, other: &Self) -> Vec<u32> {
        self.absorb_after(other, 0)
    }

    /// [`Interned::absorb`], of `other`'s strings after the first `held`, which are `self`'s own
    /// first.
    pub(crate) fn absorb_after(&mut self, other: &Self, held: usize) -> Vec<u32> {
        (0..small(held))
            .chain((held..other.len()).map(|i| {
                let i = small(i);
                self.intern_hashed(other.hashes[i as usize], other.get(i))
            }))
            .collect()
    }

    fn intern_hashed(&mut self, h: u32, s: &[u8]) -> u32 {
        // At most seven slots of eight are taken.
        if (self.ends.len() + 1) * 8 > self.slots.len() * 7 {
            self.grow();
        }
        let (slot, found) = self.slot(h, s);
        if let Some(id) = found {
            return id;
        }
        let id = small(self.ends.len());
        self.bytes.extend_from_slice(s);
        self.ends.push(small(self.bytes.len()));
        self.hashes.push(h);
        self.slots[slot] = id + 1;
        id
    }

    /// The slot `s` is in or would go in, and its name when it is held.
    fn slot(&self, h: u32, s: &[u8]) -> (usize, Option<u32>) {
        let mask = self.slots.len() - 1;
        let mut i = h as usize & mask;
        loop {
            match self.slots[i] {
                0 => return (i, None),
                n if self.hashes[n as usize - 1] == h && self.get(n - 1) == s => {
                    return (i, Some(n - 1))
                }
                _ => i = (i + 1) & mask,
            }
        }
    }

    fn grow(&mut self) {
        self.index((self.slots.len() * 2).max(64));
    }

    /// The table of slots made afresh with `size` of them, a power of two.
    fn index(&mut self, size: usize) {
        self.slots = vec![0; size];
        let mask = size - 1;
        for (n, h) in self.hashes.iter().enumerate() {
            let mut i = *h as usize & mask;
            while self.slots[i] != 0 {
                i = (i + 1) & mask;
            }
            self.slots[i] = small(n) + 1;
        }
    }

    /// What a cache keeps: the bytes, where each string ends, and their hashes.
    pub(crate) fn parts(&self) -> (&[u8], &[u32], &[u32]) {
        (&self.bytes, &self.ends, &self.hashes)
    }

    /// The strings a cache kept ([`Interned::parts`]), found by name but not by their bytes:
    /// what they are absorbed from.
    pub(crate) fn of_parts(bytes: Vec<u8>, ends: Vec<u32>, hashes: Vec<u32>) -> Option<Self> {
        let sound = ends.len() == hashes.len()
            && ends.windows(2).all(|w| w[0] <= w[1])
            && ends.last().copied().unwrap_or(0) as usize == bytes.len();
        sound.then_some(Self {
            bytes,
            ends,
            hashes,
            slots: Vec::new(),
        })
    }
}

/// A string's hash: its words folded in one at a time by a wide multiplication.
fn hash(s: &[u8]) -> u32 {
    fn mix(x: u64) -> u64 {
        let m = u128::from(x ^ 0x2D35_8DCC_AA6C_78A5) * 0x8BB8_4B93_962E_ACC9_u128;
        let b = m.to_le_bytes();
        let half = |r: std::ops::Range<usize>| {
            let mut w = [0; 8];
            w.copy_from_slice(&b[r]);
            u64::from_le_bytes(w)
        };
        half(0..8) ^ half(8..16)
    }
    let mut h = s.len() as u64;
    let (words, rest) = s.as_chunks::<8>();
    for w in words {
        h = mix(h ^ u64::from_le_bytes(*w));
    }
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    let h = mix(h ^ u64::from_le_bytes(last)).to_le_bytes();
    u32::from_le_bytes([h[4], h[5], h[6], h[7]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_string_is_held_once_and_found_again() {
        let mut t = Interned::default();
        assert_eq!(t.find(b"x"), None);
        let ids: Vec<u32> = (0..1000)
            .map(|i| t.intern(format!("name {i}").as_bytes()))
            .collect();
        assert_eq!(ids, (0..1000).collect::<Vec<u32>>());
        for i in 0..1000 {
            let s = format!("name {i}");
            assert_eq!(t.intern(s.as_bytes()), i);
            assert_eq!(t.find(s.as_bytes()), Some(i));
            assert_eq!(t.text(i), s);
        }
        assert_eq!(t.len(), 1000);
        assert_eq!(t.find(b"name 1000"), None);
        assert_eq!(t.intern(b""), 1000);
        assert_eq!(t.get(1000), b"");
    }

    #[test]
    fn absorbing_names_the_same_strings_the_same() {
        let (mut a, mut b) = (Interned::default(), Interned::default());
        for s in ["one", "two", "three"] {
            a.intern(s.as_bytes());
        }
        for s in ["three", "four", "one"] {
            b.intern(s.as_bytes());
        }
        assert_eq!(a.absorb(&b), [2, 3, 0]);
        let (bytes, ends, hashes) = b.parts();
        let c = Interned::of_parts(bytes.to_vec(), ends.to_vec(), hashes.to_vec()).unwrap();
        assert_eq!(a.absorb(&c), [2, 3, 0]);
        assert!(Interned::of_parts(vec![1], vec![2], vec![0]).is_none());
    }
}
