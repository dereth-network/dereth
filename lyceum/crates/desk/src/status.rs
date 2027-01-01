//! What becomes of a change, in one line: how long it holds, then what it breaks.

use std::collections::BTreeSet;

use lyceum_annals::tell::count;
use lyceum_annals::{End, Fault, ItemId, Read, What, Wrong};

use crate::doer::Became;
use crate::draw::capital;
use crate::page::game::news;
use crate::panel::Now;

/// What the line at the bottom says, and whether the person should look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Said {
    pub words: String,
    pub look: bool,
    /// The change it is about, when that was done to one thing and can be done to others.
    pub alone: Option<usize>,
    /// The change it is about and the month whose world on file ends it, when it can be kept past
    /// that.
    pub keep: Option<(usize, usize)>,
    /// The month that was open when it was said, and the things it is about.
    pub at: usize,
    pub items: BTreeSet<ItemId>,
}

impl Said {
    /// Whether it still is about what is open: the month `at`, and the thing at the right.
    pub fn is_of(&self, at: usize, thing: Option<ItemId>) -> bool {
        self.at == at && thing.is_none_or(|t| self.items.is_empty() || self.items.contains(&t))
    }

    /// Whether there is anything to say or to do.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.alone.is_none() && self.keep.is_none()
    }
}

/// What became of the last change, for the person who made it.
pub(crate) fn became(now: &Now<'_>, b: &Became) -> Said {
    let act = now.picture.work.act(b.act);
    let makes = act.is_some_and(|a| matches!(a.what, What::Make { .. }));
    let mut said = Vec::new();
    let all: usize = b.holds.until.values().map(BTreeSet::len).sum();
    // In the last month nothing is said of the later ones.
    let at = act.and_then(|a| now.world.annals.layer(&a.month));
    let is_last = at.is_some_and(|at| at + 1 == now.world.months.len());
    let ends = b.holds.until.iter().rev();
    for (end, items) in ends.filter(|(end, _)| !(is_last && **end == End::Never)) {
        let n = items.len();
        let who = if n == all {
            "Applies".to_owned()
        } else {
            format!("{} affected", count(n, "entry"))
        };
        said.push(match end {
            End::Never => format!("{who} in all later months"),
            End::Own(l) => {
                // A rule of the game ends where the game itself has news of it.
                let why = match act.and_then(|a| news(now, a)) {
                    Some((at, is)) if at == *l => format!("when the game changes it to {is}"),
                    _ => "when this change ends".to_owned(),
                };
                format!("{who} until {}, {why}", now.month(*l))
            }
            End::Later(l) => format!("{who} until the next change in {}", now.month(*l)),
            End::File(l) => {
                let month = now.month(*l);
                let has = if makes {
                    "doesn't have it"
                } else {
                    "has a different value"
                };
                format!("{who} until {month}, where the reference world {has}")
            }
            End::Gone(l) if n == 1 => format!("{who} until {}, when it's removed", now.month(*l)),
            End::Gone(l) => format!("{who} until {}, when they're removed", now.month(*l)),
            End::Same(l) => format!(
                "{who} until {}, which already has the same value",
                now.month(*l)
            ),
        });
    }
    if let Some((first, _)) = b.holds.carried.first_key_value() {
        let more = b.holds.carried.len() - 1;
        let more = match more {
            0 => String::new(),
            n => format!(", and {}", count(n, "more month")),
        };
        said.push(format!(
            "also replaces the old value in {}{more}",
            now.month(*first)
        ));
    }
    let mut words: Vec<String> = Vec::new();
    if !said.is_empty() {
        words.push(capital(&said.join("; ")));
    }
    let new = &b.checked.new;
    // Nobody has got to what a new thing looks like and lives by, or to what gives it, when it is
    // made.
    let to_do = |f: &Fault| {
        use Wrong::{NoModel, Unfinished, Ungiven};
        let left = matches!(f.wrong, NoModel | Unfinished { .. } | Ungiven);
        left && !now.world.annals.knows(f.item)
    };
    let unfinished = new.iter().all(to_do);
    if unfinished {
        let view = now.view();
        let say = |f: &Fault| f.say(&view, now.picture.refs(), &now.picture.words);
        let first = |wrong: Wrong| new.iter().find(|f| f.wrong == wrong).map(say);
        words.extend(first(Wrong::NoModel).map(|what| capital(&what)));
        let lacks = |f: &&Fault| matches!(f.wrong, Wrong::Unfinished { .. });
        // Of several things what the first of them lacks.
        let mut lacks = new.iter().filter(lacks).peekable();
        let one = lacks.peek().map(|f| f.item);
        let lacks = lacks.filter(|f| Some(f.item) == one).map(say);
        let lacks: Vec<String> = lacks.collect();
        words.extend((!lacks.is_empty()).then(|| capital(&lacks.join("; "))));
        // One line has no room for more, and it comes after all that.
        let unused = first(Wrong::Ungiven).filter(|_| lacks.is_empty());
        words.extend(unused.map(|what| format!("Unused so far: {what}")));
    } else if let Some(first) =
        (new.iter().find(|f| f.is_refused(&now.world.annals))).or(new.first())
    {
        let view = now.view();
        let what = first.say(&view, now.picture.refs(), &now.picture.words);
        let more = match new.len() {
            1 => String::new(),
            n => format!(" and {}", count(n - 1, "more problem")),
        };
        let breaks = match first.is_refused(&now.world.annals) {
            true => "This stops the server from loading",
            false => "This causes a problem",
        };
        words.push(format!("{breaks}: {what}{more}"));
    }
    let words = match words.is_empty() {
        true => String::new(),
        false => format!("{}.", words.join(". ")),
    };
    let on_file = b.holds.until.keys().find_map(|e| match e {
        End::File(l) => Some(*l),
        _ => None,
    });
    let stays = act.is_none_or(|a| a.stays);
    Said {
        words,
        look: !unfinished,
        alone: act
            .is_some_and(|a| matches!(a.what, What::Set { .. }))
            .then_some(b.act),
        keep: on_file.filter(|_| !stays).map(|l| (b.act, l)),
        at: now.at,
        items: b.holds.until.values().flatten().copied().collect(),
    }
}
