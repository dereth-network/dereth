//! Finding by typing: a few words, or the beginnings of them, in any order.

use std::ops::Range;

/// What was typed to find something. A text fits when every word of it is somewhere in the text,
/// whatever the case of the letters. Quotes around the words mean nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    words: Vec<Vec<char>>,
}

impl Words {
    /// The words of `typed`.
    #[must_use]
    pub fn new(typed: &str) -> Self {
        Self {
            words: typed
                .split(|c: char| c.is_whitespace() || c == '"')
                .filter(|w| !w.is_empty())
                .map(|w| w.chars().flat_map(char::to_lowercase).collect())
                .collect(),
        }
    }

    /// Nothing was typed: everything fits.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// How far `text` is from what was typed, or nothing when a word isn't in it. The nearest
    /// come first in a list sorted by it: a text that begins with a word, then one with a word
    /// that begins so, then one that only has the letters.
    #[must_use]
    pub fn distance(&self, text: &str) -> Option<u32> {
        let mut far = 0;
        for word in &self.words {
            let mut best = None;
            for (range, begins) in Spots::new(text, word) {
                let d = match (range.start, begins) {
                    (0, _) => 0,
                    (_, true) => 2,
                    (_, false) => 8,
                };
                best = Some(best.map_or(d, |b: u32| b.min(d)));
                if best == Some(0) {
                    break;
                }
            }
            far += best?;
        }
        // Of two that fit as well, the one with less besides.
        let rest = text.chars().count();
        Some(far * 256 + u32::try_from(rest.min(255)).unwrap_or(255))
    }

    /// The same of names that stand in an order of their own, like months: of those that fit as
    /// well, the one that comes first there.
    #[must_use]
    pub fn in_order<N: AsRef<str>>(&self, names: impl IntoIterator<Item = N>) -> Vec<usize> {
        let mut near: Vec<(u32, usize)> = (names.into_iter().enumerate())
            .filter_map(|(i, n)| Some((self.distance(n.as_ref())? / 256, i)))
            .collect();
        near.sort_unstable();
        near.into_iter().map(|(_, i)| i).collect()
    }

    /// The places of the names that fit, the nearest first. When nothing was typed it is all of
    /// them, as they come.
    #[must_use]
    pub fn among<N: AsRef<str>>(&self, names: impl IntoIterator<Item = N>) -> Vec<usize> {
        let names = names.into_iter().enumerate();
        let mut near: Vec<(u32, usize)> = names
            .filter_map(|(i, n)| Some((self.distance(n.as_ref())?, i)))
            .collect();
        if !self.is_empty() {
            near.sort_unstable();
        }
        near.into_iter().map(|(_, i)| i).collect()
    }

    /// Where the words are in `text`, in order and none over another.
    #[must_use]
    pub fn spots(&self, text: &str) -> Vec<Range<usize>> {
        let mut all: Vec<Range<usize>> = Vec::new();
        for word in &self.words {
            // Where a word begins with it, or else the first place that has the letters.
            let mut first = None;
            for (range, begins) in Spots::new(text, word) {
                if begins {
                    first = Some(range);
                    break;
                }
                first.get_or_insert(range);
            }
            all.extend(first);
        }
        all.sort_by_key(|r| (r.start, r.end));
        let mut out: Vec<Range<usize>> = Vec::new();
        for r in all {
            match out.last_mut() {
                Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                _ => out.push(r),
            }
        }
        out
    }
}

/// The places of a word in a text, and whether a word of the text begins there.
struct Spots<'a> {
    text: &'a str,
    word: &'a [char],
    at: usize,
}

impl<'a> Spots<'a> {
    fn new(text: &'a str, word: &'a [char]) -> Self {
        Self { text, word, at: 0 }
    }

    /// Where the word ends, when it stands at `start`.
    fn end(&self, start: usize) -> Option<usize> {
        let mut wanted = self.word.iter();
        let mut next = wanted.next()?;
        for (i, c) in self.text[start..].char_indices() {
            let end = start + i + c.len_utf8();
            for low in c.to_lowercase() {
                if low != *next {
                    return None;
                }
                match wanted.next() {
                    Some(n) => next = n,
                    None => return Some(end),
                }
            }
        }
        None
    }
}

impl Iterator for Spots<'_> {
    type Item = (Range<usize>, bool);

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(c) = self.text[self.at..].chars().next() {
            let start = self.at;
            self.at += c.len_utf8();
            if let Some(end) = self.end(start) {
                let before = self.text[..start].chars().next_back();
                let begins = before.is_none_or(|b| !b.is_alphanumeric());
                return Some((start..end, begins));
            }
        }
        None
    }
}
