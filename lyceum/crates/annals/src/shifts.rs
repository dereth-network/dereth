//! What becomes of an act somebody sent when others that were sent with it are left: a rule for
//! every sword finds one more, when what was to make that an axe isn't done. Nobody said anything
//! of the rule, and it does something else than its sender has seen.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;

use crate::draft::View;
use crate::run::Read;
use crate::store::ItemId;
use crate::tell::{count, number, FEW};
use crate::verdict::{Say, Verdict};
use crate::words::Words;
use crate::work::{Act, Work};

/// What an act does now otherwise than it did as it was sent, for what is decided of the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shift {
    /// The place of the act.
    pub act: usize,
    /// How many things it does something to as it was sent, and now.
    pub sent: usize,
    pub now: usize,
    /// The things it does something to only now, and those it did something to only as it was sent,
    /// though nobody has left them.
    pub more: BTreeSet<String>,
    pub less: BTreeSet<String>,
    /// Those it makes something else of than it did.
    pub other: BTreeSet<String>,
}

/// Everything `work` does otherwise than it did as it was `sent`, act by act, where that is not what
/// is said of the act itself. Of each of the two, the world it is done over is told with it.
#[must_use]
pub fn shifts(sent: (&View<'_>, &Work), now: (&View<'_>, &Work)) -> Vec<Shift> {
    let ((sent, as_sent), (view, work)) = (sent, now);
    let received = work.acts().take(work.received());
    let judged = |a: &Act| a.verdicts.iter().any(|v: &Verdict| v.say != Say::Take);
    let left: Vec<usize> = received
        .enumerate()
        .filter(|(_, a)| judged(a))
        .map(|(n, _)| n)
        .collect();
    if left.is_empty() {
        return Vec::new();
    }
    // What acts were to do to a thing that something else is done to, or nothing, now.
    let near = left.iter().flat_map(|n| as_sent.items_of(*n));
    let near: BTreeSet<String> = near.map(|i| sent.item_name(i).to_owned()).collect();
    // One before them may do now what one that is left said otherwise of.
    let all = (0..work.received()).into_par_iter().filter_map(|n| {
        let act = work.act(n)?;
        if act.verdicts.leaves_all() {
            return None;
        }
        let names = |view: &View<'_>, work: &Work| -> BTreeMap<String, ItemId> {
            let all = work.items_of(n).into_iter();
            all.map(|i| (view.item_name(i).to_owned(), i)).collect()
        };
        let (was, is) = (names(sent, as_sent), names(view, work));
        let own = |name: &str| {
            let mut all = act.verdicts.iter().filter(|v| v.say != Say::Take);
            all.any(|v| v.is_whole() || v.things.contains(name))
        };
        let at = view.annals.layer(&act.month)?;
        // What the act itself says of the thing, as each of the two reads.
        let says = |view: &View<'_>, work: &Work, item: ItemId| -> BTreeMap<String, String> {
            let state = view.state(item, at);
            let fields = state.fields.iter();
            let fields = fields.filter(|f| work.act_of(item, at, Some(f.name)) == Some(n));
            fields
                .map(|f| {
                    let value = view.value(f.value).to_toml().to_string();
                    (view.name(f.name).to_owned(), value)
                })
                .collect()
        };
        let other = is.iter().filter(|(name, now)| {
            near.contains(*name)
                && !own(name)
                && was
                    .get(*name)
                    .is_some_and(|was| says(sent, as_sent, *was) != says(view, work, **now))
        });
        let shift = Shift {
            act: n,
            sent: was.len(),
            now: is.len(),
            more: is
                .keys()
                .filter(|i| !was.contains_key(*i))
                .cloned()
                .collect(),
            less: was
                .keys()
                .filter(|i| !is.contains_key(*i) && !own(i))
                .cloned()
                .collect(),
            other: other.map(|(name, _)| name.clone()).collect(),
        };
        let none = shift.more.is_empty() && shift.less.is_empty() && shift.other.is_empty();
        (!none).then_some(shift)
    });
    all.collect()
}

impl Shift {
    /// It in words: *it changes Scimitar as well now (165 things, 164 as it was sent)*. `title`
    /// says what a thing is called.
    #[must_use]
    pub fn said(&self, title: impl Fn(&str) -> String) -> String {
        let named = |all: &BTreeSet<String>| {
            let first: Vec<String> = all.iter().take(FEW).map(|i| title(i)).collect();
            let first = first.join(", ");
            match all.len().saturating_sub(FEW) {
                0 => first,
                more => format!("{first} and {} more", number(more)),
            }
        };
        let (more, less) = (self.more.len(), self.less.len());
        let mut out = Vec::new();
        if more + less > 0 {
            // Where some of it is left by itself too, the numbers would tell of that as well.
            let adds = self.now + less == self.sent + more;
            let numbers = adds.then_some((self.now, self.sent));
            out.push(reaches(&named(&self.more), &named(&self.less), numbers));
        }
        if !self.other.is_empty() {
            let n = self.other.len();
            let come = if n == 1 { "comes" } else { "come" };
            let n = count(n, "entry");
            out.push(format!(
                "{n} {come} out different than when sent: {}",
                named(&self.other)
            ));
        }
        out.join(". ")
    }

    /// [`Shift::said`] with the things as the world of `view` calls them; those it hasn't got as
    /// `sent` does, whose words are the second.
    #[must_use]
    pub fn told(&self, view: (&View<'_>, &Words), sent: (&View<'_>, &Words), at: usize) -> String {
        self.said(|name| {
            let of = |(view, words): (&View<'_>, &Words)| {
                let item = view.item(name)?;
                view.state(item, at)
                    .present
                    .then(|| words.title(view, item, at))
            };
            of(view)
                .or_else(|| of(sent))
                .unwrap_or_else(|| name.to_owned())
        })
    }
}

/// That a change does something to `more` as well by now and not to `less` any more, things by
/// their names, for what was decided of others; `numbers`: how many it changes now, and how many
/// as it was sent.
pub(crate) fn reaches(more: &str, less: &str, numbers: Option<(usize, usize)>) -> String {
    let what = match (more.is_empty(), less.is_empty()) {
        (true, _) => format!("it no longer changes {less}"),
        (_, true) => format!("it now also changes {more}"),
        _ => format!("it now also changes {more}, but no longer {less}"),
    };
    match numbers {
        Some((0, _)) => format!("{what}, so it has no effect"),
        Some((now, sent)) => {
            let now = count(now, "entry");
            format!("{what} ({now}, {} when sent)", number(sent))
        }
        None => what,
    }
}
