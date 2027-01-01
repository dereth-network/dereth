//! Some of a world's months: runs of layers, and what is in one lot of them and not in another.

/// Runs of layers, in order and apart, each from its first layer to before its last.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Months {
    /// The first run, held here because there is seldom another; empty when there is none.
    first: (u16, u16),
    rest: Vec<(u16, u16)>,
}

impl Months {
    pub const NONE: Self = Self {
        first: (0, 0),
        rest: Vec::new(),
    };

    /// The layers from `from` to before `until`.
    #[must_use]
    pub fn run(from: u16, until: u16) -> Self {
        let mut out = Self::NONE;
        out.push((from, until));
        out
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.first.0 == self.first.1
    }

    /// The first of them.
    #[must_use]
    pub fn first(&self) -> Option<u16> {
        (!self.is_empty()).then_some(self.first.0)
    }

    /// Whether layer `at` is one of them.
    #[must_use]
    pub fn has(&self, at: usize) -> bool {
        self.runs()
            .any(|(from, until)| usize::from(from) <= at && at < usize::from(until))
    }

    /// Each run, from its first layer to before its last.
    pub fn runs(&self) -> impl Iterator<Item = (u16, u16)> + '_ {
        let first = (!self.is_empty()).then_some(self.first);
        first.into_iter().chain(self.rest.iter().copied())
    }

    /// The layers from `from` to before `until` as well.
    pub fn add(&mut self, from: u16, until: u16) {
        if self.rest.last().unwrap_or(&self.first).0 <= from {
            self.push((from, until));
        } else {
            *self = std::mem::take(self).or(&Self::run(from, until));
        }
    }

    /// A run that starts no sooner than the last does.
    fn push(&mut self, run: (u16, u16)) {
        if run.0 >= run.1 {
            return;
        }
        if self.is_empty() {
            self.first = run;
            return;
        }
        let last = self.rest.last_mut().unwrap_or(&mut self.first);
        // Runs that touch are one.
        if run.0 <= last.1 {
            last.1 = last.1.max(run.1);
        } else {
            self.rest.push(run);
        }
    }

    /// They in words, each layer as `called` has it: `from May 2003 until June 2004 and 2 more
    /// times`, `in May 2003`. A run that ends with the last layer goes on: `from May 2003 on`.
    #[must_use]
    pub fn said(&self, layers: usize, called: impl Fn(usize) -> String) -> String {
        let mut runs = self.runs();
        let Some((from, until)) = runs.next() else {
            return String::new();
        };
        let (from, until) = (usize::from(from), usize::from(until));
        let first = if until >= layers {
            format!("from {} onward", called(from))
        } else if until == from + 1 {
            format!("in {}", called(from))
        } else {
            format!("from {} until {}", called(from), called(until))
        };
        let more = match runs.count() {
            0 => String::new(),
            1 => " and once more".to_owned(),
            n => format!(" and {n} more times"),
        };
        format!("{first}{more}")
    }

    /// Those of either.
    #[must_use]
    pub fn or(self, other: &Self) -> Self {
        if other.is_empty() {
            return self;
        }
        let mut out = Self::NONE;
        let (mut a, mut b) = (self.runs().peekable(), other.runs().peekable());
        loop {
            let next = match (a.peek(), b.peek()) {
                (Some(x), Some(y)) if y < x => b.next(),
                (Some(_), _) => a.next(),
                (None, _) => b.next(),
            };
            match next {
                Some(run) => out.push(run),
                None => return out,
            }
        }
    }

    /// Those of both.
    #[must_use]
    pub fn and(&self, other: &Self) -> Self {
        let mut out = Self::NONE;
        let (mut a, mut b) = (self.runs().peekable(), other.runs().peekable());
        while let (Some(x), Some(y)) = (a.peek(), b.peek()) {
            out.push((x.0.max(y.0), x.1.min(y.1)));
            if x.1 < y.1 {
                a.next();
            } else {
                b.next();
            }
        }
        out
    }

    /// Those that aren't `other`'s.
    #[must_use]
    pub fn less(&self, other: &Self) -> Self {
        let mut out = Self::NONE;
        for (first, until) in self.runs() {
            let mut from = first;
            for (f, u) in other.runs().filter(|r| r.1 > first && r.0 < until) {
                out.push((from, f));
                from = u;
            }
            out.push((from, until));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The months whose bits `bits` has.
    fn of(bits: u32) -> Months {
        let mut out = Months::NONE;
        for n in (0..10).filter(|n| bits >> n & 1 == 1) {
            out.add(n, n + 1);
        }
        out
    }

    #[test]
    fn months_are_what_their_layers_are() {
        let bits = |m: &Months| (0..10).filter(|n| m.has(*n)).fold(0, |b, n| b | 1 << n);
        for a in (0..1024_u32).step_by(3) {
            let x = of(a);
            assert_eq!(bits(&x), a);
            assert_eq!(
                x.first().map(u32::from),
                (a != 0).then(|| a.trailing_zeros())
            );
            // Runs that touch are one.
            let runs: Vec<(u16, u16)> = x.runs().collect();
            assert!(runs.windows(2).all(|w| w[0].1 < w[1].0), "{x:?}");
            for b in (0..1024_u32).step_by(7) {
                let y = of(b);
                assert_eq!(x.and(&y), of(a & b), "{x:?} and {y:?}");
                assert_eq!(x.less(&y), of(a & !b), "{x:?} less {y:?}");
                assert_eq!(x.clone().or(&y), of(a | b), "{x:?} or {y:?}");
            }
            // In whatever order they come.
            for (from, until) in [(0, 2), (3, 7), (4, 4), (9, 10)] {
                let mut y = x.clone();
                y.add(from, until);
                let more = (from..until).fold(a, |b, n| b | 1 << n);
                assert_eq!(y, of(more), "{x:?} and {from}..{until}");
            }
        }
        assert!(Months::run(3, 3).is_empty() && Months::run(3, 3) == Months::NONE);
        let said = |bits| of(bits).said(10, |at| at.to_string());
        assert_eq!(said(0), "");
        assert_eq!(said(0b11_1000_0000), "from 7 onward");
        assert_eq!(said(0b00_0000_1110), "from 1 until 4");
        assert_eq!(said(0b10_0000_0110), "from 1 until 3 and once more");
        assert_eq!(said(0b10_1010_0001), "in 0 and 3 more times");
        assert_eq!(said(0b10_0000_0000), "from 9 onward");
    }
}
