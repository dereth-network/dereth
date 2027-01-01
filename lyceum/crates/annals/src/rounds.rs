//! A change that comes a second time: which of its acts are the ones that came before.
//!
//! Nothing in a file says so. Its sender goes on with their work: they add to it, take out of it
//! and call things otherwise, and a file can claim anything. So the acts are held against each
//! other by what they do, then by what they are called, then by what they are about.

use std::collections::{BTreeMap, HashMap, VecDeque};

use crate::verdict::{Verdict, Verdicts};
use crate::work::{acts_of, Act, What};

/// An act that came before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Then {
    /// Its place among those that came then.
    pub act: usize,
    /// It does what it did then.
    pub same: bool,
}

/// How many acts the two pieces of work ([`crate::Work::table`]) begin with that do the same.
#[must_use]
pub fn begin_alike(a: &toml::Table, b: &toml::Table) -> usize {
    let (a, b) = (acts_of(a), acts_of(b));
    a.iter().zip(&b).take_while(|(a, b)| a.does_as(b)).count()
}

/// Of each act of the piece of work `now`, which act of `then` it was; none, when it is new.
#[must_use]
pub fn held(then: &toml::Table, now: &toml::Table) -> Vec<Option<Then>> {
    /// What acts are told apart by, each way finer than the next.
    fn by(way: usize, a: &Act) -> Option<(String, String)> {
        let about = match &a.what {
            What::Rule(r) => format!("rule {}", r.of),
            what => what.item().unwrap_or_default().to_owned(),
        };
        let title = a.title.trim();
        let key = match way {
            0 => return Some((a.month.clone(), about)),
            1 => title,
            _ => about.as_str(),
        };
        (!key.is_empty()).then(|| (a.month.clone(), key.to_owned()))
    }
    let (then, now) = (acts_of(then), acts_of(now));
    let mut out: Vec<Option<Then>> = vec![None; now.len()];
    let mut left: Vec<bool> = vec![true; then.len()];
    for way in 0..3 {
        let mut there: HashMap<(String, String), VecDeque<usize>> = HashMap::new();
        for (n, a) in then.iter().enumerate().filter(|(n, _)| left[*n]) {
            if let Some(key) = by(way, a) {
                there.entry(key).or_default().push_back(n);
            }
        }
        for (a, out) in now.iter().zip(&mut out).filter(|(_, o)| o.is_none()) {
            let Some(all) = by(way, a).and_then(|key| there.get_mut(&key)) else {
                continue;
            };
            let is = |n: &usize| way > 0 || then[*n].does_as(a);
            if let Some(n) = all.iter().position(is).and_then(|k| all.remove(k)) {
                left[n] = false;
                *out = Some(Then {
                    act: n,
                    same: way == 0,
                });
            }
        }
    }
    out
}

/// What was `said` of the acts that came before, of each act that they are now.
#[must_use]
pub fn carried(held: &[Option<Then>], said: &[(usize, Verdict)]) -> Vec<Verdicts> {
    let mut by: BTreeMap<usize, Verdicts> = BTreeMap::new();
    for (n, v) in said {
        by.entry(*n).or_default().say(v.clone());
    }
    let of = |then: &Option<Then>| then.and_then(|t| by.get(&t.act)).cloned();
    held.iter().map(|t| of(t).unwrap_or_default()).collect()
}
