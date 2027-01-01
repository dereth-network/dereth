//! The month a person works in, while what they look at is of another: a line of a review has the
//! window show its own month, and there is a way back.

/// Where a person works, and where they were taken from there.
#[derive(Debug, Default)]
pub(crate) struct Away {
    /// The month they work in, and the one that is shown for what they look at.
    of: Option<(usize, usize)>,
    /// They were told of it once.
    told: bool,
}

impl Away {
    /// The month at `at` is shown for what the person looks at, where they were in the one at `now`.
    /// Whether they are to be told: the first time that takes them away from where they work.
    pub fn go(&mut self, now: usize, at: usize) -> bool {
        let works = self.works(now).unwrap_or(now);
        self.of = Some((works, at));
        works != at && !std::mem::replace(&mut self.told, true)
    }

    /// The month the person works in, when the one at `now` is only shown for what they look at. One
    /// they went to themselves is where they work.
    pub fn works(&self, now: usize) -> Option<usize> {
        let away = self.of.filter(|(works, at)| *at == now && works != at);
        away.map(|(works, _)| works)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_goes_from_line_to_line_works_where_they_did() {
        let mut a = Away::default();
        assert_eq!(a.works(5), None);
        assert!(a.go(5, 2), "it is told");
        assert!(!a.go(2, 3), "once");
        assert_eq!(a.works(3), Some(5));
        // Back to it by a line, and away again.
        a.go(3, 5);
        assert_eq!(a.works(5), None);
        a.go(5, 2);
        assert_eq!(a.works(2), Some(5));
        // They go to one themselves: that is where they work then.
        assert_eq!(a.works(7), None);
        a.go(7, 2);
        assert_eq!(a.works(2), Some(7));
    }
}
