//! What whoever keeps the world said the last time somebody sent the same change. It is read from
//! what they have kept themselves, never from the file that came: that can say what its sender
//! likes. What the sender answers to a question is theirs to say, and stands beside it.

use std::collections::BTreeSet;

use lyceum_annals::change::About;
use lyceum_annals::rounds::{carried, held, Then};
use lyceum_annals::{Act, Change, Reply, Say, Verdict, Work};

use crate::judged::Judged;

/// What was said in the round before of what has come again.
#[derive(Debug, Default)]
pub(crate) struct Before {
    /// What was said of each change that is here now.
    pub said: Judged,
    /// The numbers of those that do something else than they did then.
    changed: BTreeSet<usize>,
    /// The numbers of those that do the same for another reason.
    anew: BTreeSet<usize>,
    /// What was asked: of which change that is here now, with what is answered; no answer, none.
    pub asked: Vec<(usize, Verdict, String)>,
    /// What was left or asked of changes that aren't here any more, with what is answered.
    pub gone: Vec<(Act, Verdict, String)>,
    /// What the file answers to questions that nothing here says were asked.
    pub others: Vec<Reply>,
}

/// Something that was said of a change, and where: in which revision of it, of its change with
/// which number.
#[derive(Clone, Debug)]
struct Told {
    revision: u32,
    act: usize,
    verdict: Verdict,
}

impl Told {
    /// What is left of it once `newer` was said of the same change: `None`, nothing.
    fn beside(mut self, newer: &Verdict) -> Option<Self> {
        let own = &mut self.verdict;
        if newer.field.is_some() && newer.field != own.field {
            return Some(self);
        }
        match (newer.things.is_empty(), own.things.is_empty()) {
            (true, _) => None,
            // Said of some things, it says nothing of the others.
            (false, true) => Some(self),
            (false, false) => {
                own.things.retain(|t| !newer.things.contains(t));
                (!own.things.is_empty()).then_some(self)
            }
        }
    }
}

/// What was said of each act of the last of `rounds`, there or, where nothing was, before.
fn told(rounds: &[Change]) -> Vec<Vec<Told>> {
    let mut out: Vec<Vec<Told>> = Vec::new();
    let mut last: Option<&Change> = None;
    for round in rounds {
        let acts = round.each();
        let was = last.map(|l| held(&l.work, &round.work));
        let was = was.unwrap_or_default();
        let before = |n: usize| was.get(n).copied().flatten().map(|h| out[h.act].clone());
        let all = acts.iter().enumerate().map(|(n, act)| {
            let mut all = before(n).unwrap_or_default();
            for v in act.verdicts.iter() {
                all = all.into_iter().filter_map(|t| t.beside(v)).collect();
            }
            all.extend(act.verdicts.iter().map(|v| Told {
                revision: round.about.revision,
                act: n,
                verdict: v.clone(),
            }));
            all
        });
        out = all.collect();
        last = Some(round);
    }
    out
}

impl Before {
    /// Of the change that is `about` and does `work` now: `rounds` is what became of it each time it
    /// came before, the first first.
    pub fn of(rounds: &[Change], about: &About, work: &Work) -> Self {
        let none = Change::default();
        let then = rounds.last().unwrap_or(&none);
        let acts = then.each();
        let held: Vec<Option<Then>> = held(&then.work, &work.table());
        let mut replies = about.replies.clone();
        let mut out = Self::default();
        let mut all = Vec::new();
        for (n, (act, told)) in acts.iter().zip(told(rounds)).enumerate() {
            let now = held.iter().position(|h| h.is_some_and(|h| h.act == n));
            for told in &told {
                let v = &told.verdict;
                all.push((n, v.clone()));
                if v.say == Say::Take {
                    continue;
                }
                let question = Reply::to(told.revision, told.act, v);
                let reply = replies.iter().position(|r| r.is_to(&question));
                let reply = reply.filter(|_| v.say == Say::Ask);
                let reply = reply.map(|at| replies.remove(at).text.trim().to_owned());
                let reply = reply.unwrap_or_default();
                match now {
                    Some(now) if v.say == Say::Ask => out.asked.push((now, v.clone(), reply)),
                    Some(_) => {}
                    None => out.gone.push((act.clone(), v.clone(), reply)),
                }
            }
        }
        out.said = Judged::of(carried(&held, &all));
        for (n, (held, act)) in held.iter().zip(work.acts()).enumerate() {
            match held {
                Some(h) if !h.same => _ = out.changed.insert(n),
                Some(h) if acts[h.act].why != act.why => _ = out.anew.insert(n),
                _ => {}
            }
        }
        out.others = replies;
        out
    }

    /// Whether nothing was said: it comes for the first time, or nobody here kept what was.
    pub fn is_none(&self) -> bool {
        self.said.is_none()
    }

    /// Whether the change with the number `n` does something else than it did then.
    pub fn is_changed(&self, n: usize) -> bool {
        self.changed.contains(&n)
    }

    /// Whether the change with the number `n` does what it did then, for another reason.
    pub fn is_said_anew(&self, n: usize) -> bool {
        self.anew.contains(&n)
    }

    /// Whether the thing `item` of the change with the number `n` was left or asked then, or a
    /// field of it: it isn't taken with the rest.
    pub fn waits(&self, n: usize, item: &str) -> bool {
        self.said.act(n).is_some_and(|of| {
            let not_taken = |v: &Verdict| v.say != Say::Take;
            let field = |v: &Verdict| v.field.is_some() && v.things.contains(item);
            of.of(item, None).is_some_and(not_taken) || of.iter().any(|v| not_taken(v) && field(v))
        })
    }

    /// Whether all of the change with the number `n` was left or asked then.
    pub fn waits_whole(&self, n: usize) -> bool {
        let whole = self.said.act(n).and_then(|of| of.whole());
        whole.is_some_and(|v| v.say != Say::Take)
    }
}
