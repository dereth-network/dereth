//! What whoever keeps the world says of what someone sent, as they have said it by now. A verdict is
//! seen in the frame it is said in, however long it takes to do the changes again without what it
//! leaves.

use std::collections::{BTreeSet, VecDeque};

use lyceum_annals::{Say, Verdict, Verdicts, Work};

use crate::doer::Order;

/// The verdicts of each change that was sent.
#[derive(Debug, Default)]
pub(crate) struct Judged {
    of: Vec<Verdicts>,
    /// Those that were said and aren't in the changes yet, in their order.
    waits: VecDeque<Vec<(usize, Verdict)>>,
    /// Another whenever something else is said.
    revision: u64,
}

/// What is said of several things together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Standing {
    /// How many of them are taken, left and asked, and of how many nothing is said.
    pub said: [usize; 3],
    pub unsaid: usize,
    /// How many have a field of which something else is said than of the thing.
    pub parts: usize,
}

/// Which of several things something is said of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Among {
    /// Those nothing is said of yet.
    Unsaid,
    All,
    /// Those this is said of already: it is said again, with another word.
    Said(Say),
}

impl Standing {
    pub fn all(&self) -> usize {
        self.said.iter().sum::<usize>() + self.unsaid
    }

    /// What is said of all of them, when it is one thing.
    pub fn whole(&self) -> Option<Say> {
        let mut each = Say::ALL.into_iter().zip(self.said);
        let one = each.find(|(_, n)| *n > 0 && *n == self.all());
        one.filter(|_| self.parts == 0).map(|(s, _)| s)
    }

    pub fn add(&mut self, say: Option<Say>) {
        match say {
            Some(Say::Take) => self.said[0] += 1,
            Some(Say::Leave) => self.said[1] += 1,
            Some(Say::Ask) => self.said[2] += 1,
            None => self.unsaid += 1,
        }
    }

    pub fn join(&mut self, other: &Self) {
        for (a, b) in self.said.iter_mut().zip(other.said) {
            *a += b;
        }
        self.unsaid += other.unsaid;
        self.parts += other.parts;
    }
}

/// Some of what was sent.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Part<'t> {
    /// The number of the change it is of.
    pub act: usize,
    /// The things of the change, by their names; all there are, when it is the change as a whole.
    pub things: &'t [&'t str],
    pub whole: bool,
    /// The field of them; `None`, all of each.
    pub field: Option<&'t str>,
    /// It is a question of its own: that all around it is taken doesn't answer it.
    pub own: bool,
}

impl<'t> Part<'t> {
    /// What `of`, what is said of its change, says of the thing `item` of it.
    fn said<'v>(&self, of: &'v Verdicts, item: &str) -> Option<&'v Verdict> {
        let said = of.of(item, self.field)?;
        let own = || of.own(item, self.field);
        if self.own && said.say == Say::Take {
            return own();
        }
        Some(said)
    }
}

impl Judged {
    /// What `work` says.
    pub fn new(work: &Work) -> Self {
        let mut out = Self::default();
        out.follow(work);
        out
    }

    /// `said` of each change, by its number.
    pub fn of(said: Vec<Verdicts>) -> Self {
        Self {
            of: said,
            ..Self::default()
        }
    }

    /// Whether nothing is said of anything.
    pub fn is_none(&self) -> bool {
        self.of.iter().all(Verdicts::is_empty)
    }

    /// The changes are `work` now, with whatever isn't in them yet said over it.
    pub fn follow(&mut self, work: &Work) {
        let sent = work.acts().take(work.received());
        self.of = sent.map(|a| a.verdicts.clone()).collect();
        let waits = std::mem::take(&mut self.waits);
        waits.iter().for_each(|v| self.put(v));
        self.waits = waits;
        self.revision += 1;
    }

    /// `order` is asked for.
    pub fn ask(&mut self, order: &Order) {
        if let Order::Judge(all) = order {
            self.put(all);
            self.waits.push_back(all.clone());
            self.revision += 1;
        }
    }

    /// `order` was answered.
    pub fn answered(&mut self, order: &Order) {
        if matches!(order, Order::Judge(_)) {
            self.waits.pop_front();
        }
    }

    fn put(&mut self, all: &[(usize, Verdict)]) {
        for (n, v) in all {
            if let Some(of) = self.of.get_mut(*n) {
                of.say(v.clone());
            }
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What is said of the change with the number `n`.
    pub fn act(&self, n: usize) -> Option<&Verdicts> {
        self.of.get(n)
    }

    /// What is said of `part`.
    pub fn standing(&self, part: Part<'_>) -> Standing {
        let mut out = Standing::default();
        let Some(of) = self.of.get(part.act) else {
            return out;
        };
        let whole = of.whole().map(|v| v.say);
        // Mostly nothing is said but of the whole.
        let plain = !part.own && of.iter().all(Verdict::is_whole);
        let fields = of
            .iter()
            .filter(|v| v.field.is_some() && part.field.is_none());
        let fields: BTreeSet<(&str, Say)> = fields
            .flat_map(|v| v.things.iter().map(|t| (t.as_str(), v.say)))
            .collect();
        for t in part.things {
            let say = if plain {
                whole
            } else {
                part.said(of, t).map(|v| v.say)
            };
            out.add(say);
            let mut own = fields.range((*t, Say::ALL[0])..).take_while(|f| f.0 == *t);
            out.parts += usize::from(own.any(|f| Some(f.1) != say));
        }
        // One that changes nothing here is said something of all the same.
        if out.all() == 0 {
            out.add(whole);
        }
        out
    }

    /// The word that was said with `say` of `part`: `None`, several.
    pub fn why(&self, part: Part<'_>, say: Say) -> Option<String> {
        let of = self.of.get(part.act)?;
        let own = part.things.iter().filter_map(|t| part.said(of, t));
        let all: BTreeSet<&str> = own
            .chain(of.whole().filter(|_| part.whole))
            .filter(|v| v.say == say)
            .map(|v| v.why.as_str())
            .collect();
        let mut all = all.into_iter();
        let first = all.next().unwrap_or_default().to_owned();
        all.next().is_none().then_some(first)
    }

    /// What is to be said for `say`, with the word `why`, to be what is said of those `among`
    /// `part`, and of nothing else.
    pub fn say(&self, part: Part<'_>, among: Among, say: Say, why: &str) -> Vec<(usize, Verdict)> {
        let Some(of) = self.of.get(part.act) else {
            return Vec::new();
        };
        let verdict = |things: BTreeSet<String>, field: Option<&str>| Verdict {
            say,
            why: why.to_owned(),
            things,
            field: field.map(str::to_owned),
        };
        let is = |v: Option<&Verdict>| match among {
            Among::Unsaid => v.is_none(),
            Among::All => true,
            Among::Said(s) => v.is_some_and(|v| v.say == s),
        };
        if !(part.whole && is(of.whole())) {
            let things = part.things.iter();
            let things = things.filter(|t| is(part.said(of, t)));
            let things: BTreeSet<String> = things.map(|t| (*t).to_owned()).collect();
            if things.is_empty() {
                return Vec::new();
            }
            let mut out = vec![verdict(things.clone(), part.field)];
            if among == Among::All && part.field.is_none() {
                // Of all of a thing is of each of its fields too.
                for v in of.iter().filter(|v| v.field.is_some()) {
                    let own: BTreeSet<String> = v.things.intersection(&things).cloned().collect();
                    if !own.is_empty() {
                        out.push(verdict(own, v.field.as_deref()));
                    }
                }
            }
            return out.into_iter().map(|v| (part.act, v)).collect();
        }
        let mut out = vec![verdict(BTreeSet::new(), None)];
        // What is said of some of it alone stands, unless it is said of that too.
        for v in of.iter().filter(|v| !v.is_whole()) {
            out.push(if among != Among::Unsaid && is(Some(v)) {
                verdict(v.things.clone(), v.field.as_deref())
            } else {
                v.clone()
            });
        }
        out.into_iter().map(|v| (part.act, v)).collect()
    }

    /// What is to be said no more for nothing to be said of just `part`.
    pub fn unsay(&self, part: Part<'_>) -> Vec<(usize, Verdict)> {
        let all = self.of.get(part.act).into_iter().flat_map(Verdicts::iter);
        let all = all.filter_map(|v| {
            if v.is_whole() || part.whole {
                return part.whole.then(|| v.clone());
            }
            if part.field.is_some() && v.field.as_deref() != part.field {
                return None;
            }
            let own = part.things.iter().filter(|t| v.things.contains(**t));
            let things: BTreeSet<String> = own.map(|t| (*t).to_owned()).collect();
            (!things.is_empty()).then(|| Verdict {
                things,
                ..v.clone()
            })
        });
        all.map(|v| (part.act, v)).collect()
    }
}
