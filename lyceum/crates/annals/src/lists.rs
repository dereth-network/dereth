//! Lists compared entry by entry. A row sets a list whole, so a later month that adds one entry
//! writes all the others again; what a change does to a list is only the entries it adds, takes
//! out and replaces ([`difference`]), and those are what a later copy of the list needs
//! ([`carry`]). Entries are told apart by what they say, never by their place.

use std::collections::HashMap;

use crate::value::Val;

/// An entry as the annals keep it.
pub type Entry<'a> = &'a [u8];

/// The entries of the list kept as `v`; none of what isn't a list.
#[must_use]
pub fn entries(v: Val<'_>) -> Vec<Entry<'_>> {
    v.list().map(|l| l.parts().collect()).unwrap_or_default()
}

/// One place where a list differs from another: `took` of the first's entries, from its place
/// `from`, are `gave` of the second's, from its place `to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub from: usize,
    pub took: usize,
    pub to: usize,
    pub gave: usize,
}

/// How many pairs of entries of two lists are looked at to find what they have in common. The
/// longest of a world has some twelve hundred entries: only what somebody sends has more.
const PAIRS: usize = 1 << 24;

/// Where `now` differs from `was`: as few entries taken and given as there can be, in order. Of
/// lists too long for that all between their common ends is one difference.
#[must_use]
pub fn difference(was: &[Entry<'_>], now: &[Entry<'_>]) -> Vec<Hunk> {
    let ahead = was.iter().zip(now).take_while(|(a, b)| a == b).count();
    let behind = was[ahead..]
        .iter()
        .rev()
        .zip(now[ahead..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (
        &was[ahead..was.len() - behind],
        &now[ahead..now.len() - behind],
    );
    if (a.len() + 1).saturating_mul(b.len() + 1) > PAIRS {
        return vec![Hunk {
            from: ahead,
            took: a.len(),
            to: ahead,
            gave: b.len(),
        }];
    }
    // How many entries the ends of the two, from each place on, have in common.
    let wide = b.len() + 1;
    let mut common = vec![0_u32; (a.len() + 1) * wide];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i * wide + j] = if a[i] == b[j] {
                common[(i + 1) * wide + j + 1] + 1
            } else {
                common[(i + 1) * wide + j].max(common[i * wide + j + 1])
            };
        }
    }
    let mut out: Vec<Hunk> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let takes =
            i < a.len() && (j == b.len() || common[(i + 1) * wide + j] >= common[i * wide + j + 1]);
        let (from, to) = (ahead + i, ahead + j);
        match out.last_mut() {
            Some(h) if h.from + h.took == from && h.to + h.gave == to => {
                h.took += usize::from(takes);
                h.gave += usize::from(!takes);
            }
            _ => out.push(Hunk {
                from,
                took: usize::from(takes),
                to,
                gave: usize::from(!takes),
            }),
        }
        if takes {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// What became of a change of a list done again to another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carried<'a> {
    /// The other list with the change in.
    pub list: Vec<Entry<'a>>,
    /// Entries the change takes out or replaces that the other doesn't have: they were changed
    /// there, or taken out already.
    pub missed: Vec<Entry<'a>>,
}

/// What turns the list `was` into `now`, done to `other`: an entry taken out is taken out where it
/// is, one replaced is replaced there, and one added goes in after the entry it follows, unless
/// `other` has it already.
#[must_use]
pub fn carry<'a>(was: &[Entry<'a>], now: &[Entry<'a>], other: &[Entry<'a>]) -> Carried<'a> {
    let mut list: Vec<Entry<'a>> = other.to_vec();
    let mut missed = Vec::new();
    let hunks = difference(was, now);
    // How many more of each entry `other` may be given: as many as `now` has, less those it has
    // and keeps.
    let mut room: HashMap<Entry<'a>, isize> = HashMap::new();
    let mut has: HashMap<Entry<'a>, usize> = HashMap::new();
    for e in now {
        *room.entry(e).or_default() += 1;
    }
    for e in other {
        *room.entry(e).or_default() -= 1;
        *has.entry(e).or_default() += 1;
    }
    for old in hunks.iter().flat_map(|h| &was[h.from..h.from + h.took]) {
        match has.get_mut(old).filter(|n| **n > 0) {
            Some(n) => {
                *n -= 1;
                *room.entry(old).or_default() += 1;
            }
            None => missed.push(*old),
        }
    }
    let near = |list: &[Entry<'a>], e: Entry<'a>, at: usize| {
        list.iter()
            .enumerate()
            .filter(|(_, x)| **x == e)
            .map(|(i, _)| i)
            .min_by_key(|i| i.abs_diff(at))
    };
    // From the end, so the places before a hunk are still `was`'s own.
    for h in hunks.iter().rev() {
        let took = &was[h.from..h.from + h.took];
        let gave = &now[h.to..h.to + h.gave];
        for (n, old) in took.iter().enumerate().rev() {
            let Some(i) = near(&list, old, h.from + n) else {
                continue;
            };
            // A replaced entry's place is the new one's.
            match gave.get(n) {
                Some(new) if room.get(new).is_some_and(|r| *r > 0) => {
                    list[i] = new;
                    *room.entry(new).or_default() -= 1;
                }
                _ => {
                    list.remove(i);
                }
            }
        }
        // What is given beyond what was taken goes in as it stands in `now`.
        for (n, new) in gave.iter().enumerate().skip(h.took) {
            if room.get(new).is_none_or(|r| *r <= 0) {
                continue;
            }
            let after = now[..h.to + n]
                .iter()
                .enumerate()
                .rev()
                .find_map(|(i, e)| near(&list, e, i).map(|i| i + 1));
            let before = || {
                let mut next = now[h.to + n + 1..].iter();
                next.find_map(|e| near(&list, e, 0))
            };
            let i = after.or_else(before).unwrap_or(list.len());
            list.insert(i, new);
            *room.entry(new).or_default() -= 1;
        }
    }
    Carried { list, missed }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(s: &str) -> Vec<Entry<'_>> {
        s.split_whitespace().map(str::as_bytes).collect()
    }

    fn text(l: &[Entry<'_>]) -> String {
        l.iter()
            .map(|e| std::str::from_utf8(e).unwrap())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn done(was: &str, now: &str, other: &str) -> (String, String) {
        let (was, now, other) = (list(was), list(now), list(other));
        let c = carry(&was, &now, &other);
        (text(&c.list), text(&c.missed))
    }

    #[test]
    fn a_difference_is_the_fewest_entries_that_make_it() {
        let d = |a: &str, b: &str| {
            difference(&list(a), &list(b))
                .iter()
                .map(|h| (h.from, h.took, h.to, h.gave))
                .collect::<Vec<_>>()
        };
        assert_eq!(d("a b c", "a b c"), []);
        assert_eq!(d("a b c", "a b c d"), [(3, 0, 3, 1)]);
        assert_eq!(d("a b c", "a c"), [(1, 1, 1, 0)]);
        assert_eq!(d("a b c", "a x c"), [(1, 1, 1, 1)]);
        assert_eq!(
            d("a b c d", "x b d y"),
            [(0, 1, 0, 1), (2, 1, 2, 0), (4, 0, 3, 1)]
        );
        assert_eq!(d("", "a"), [(0, 0, 0, 1)]);
    }

    #[test]
    fn a_change_of_a_list_is_carried_into_a_later_copy_of_it() {
        // A shop gets a kit; a later month's copy of its wares has grown since.
        assert_eq!(
            done("a b", "a kit b", "a b c d"),
            ("a kit b c d".into(), String::new())
        );
        assert_eq!(
            done("a b", "a b kit", "a b c d"),
            ("a b kit c d".into(), String::new())
        );
        assert_eq!(
            done("a b", "kit a b", "x a b"),
            ("x kit a b".into(), String::new())
        );
        // One taken out, one replaced.
        assert_eq!(
            done("a b c", "a c", "a b c d"),
            ("a c d".into(), String::new())
        );
        assert_eq!(
            done("a b c", "a B c", "a b c d"),
            ("a B c d".into(), String::new())
        );
        // One the later copy has already is not put in twice, unless there are to be two.
        assert_eq!(
            done("a", "a kit", "a kit b"),
            ("a kit b".into(), String::new())
        );
        assert_eq!(done("a", "a a", "a b"), ("a a b".into(), String::new()));
        // Into an empty list, and one that shares nothing.
        assert_eq!(done("a", "a kit", ""), ("kit".into(), String::new()));
        assert_eq!(done("a", "a kit", "x y"), ("x y kit".into(), String::new()));
    }

    #[test]
    fn what_a_later_copy_no_longer_has_is_said() {
        assert_eq!(done("a b c", "a c", "a c"), ("a c".into(), "b".into()));
        assert_eq!(
            done("a b c", "a B c", "a x c"),
            ("a x c".into(), "b".into())
        );
    }

    /// Whatever the lists are, carrying a change into the list it was made of makes the changed
    /// list, and carrying no change changes nothing.
    #[test]
    fn a_change_carried_into_its_own_list_is_the_change() {
        let mut seed = 7_u64;
        let mut below = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let mut some = |most: u64| -> String {
            let n = below(most);
            (0..n)
                .map(|_| ["a", "b", "c", "d", "e", "f"][usize::try_from(below(6)).unwrap()])
                .collect::<Vec<_>>()
                .join(" ")
        };
        for _ in 0..20_000 {
            let (was, now, other) = (some(8), some(8), some(8));
            let mut got = list(&done(&was, &now, &was).0)
                .into_iter()
                .map(<[u8]>::to_vec)
                .collect::<Vec<_>>();
            let mut want = list(&now)
                .into_iter()
                .map(<[u8]>::to_vec)
                .collect::<Vec<_>>();
            got.sort();
            want.sort();
            assert_eq!(got, want, "{was:?} -> {now:?}");
            assert_eq!(done(&was, &was, &other), (other.clone(), String::new()));
        }
    }
}
