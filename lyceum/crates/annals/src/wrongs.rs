//! What is wrong, told so that a person reads it: things that are wrong alike as one line, and
//! where that would be many lines, everything that is wrong in one way.

use std::collections::{BTreeMap, BTreeSet};

use crate::draft::View;
use crate::faults::{no_model, unfinished, ungiven, Fault, Wrong};
use crate::refs::Refs;
use crate::run::Read;
use crate::tell::{called, count_of, number};
use crate::words::{month, Words};

/// So many lines are told as they are.
const FEW: usize = 6;

/// Whether `f` is that something the world has is given by nothing any more: that is lost, where
/// one that is new and isn't given yet is only wrong.
#[must_use]
pub fn is_loss(view: &View<'_>, f: &Fault) -> bool {
    let first = f.months.first().map(usize::from);
    let had = |at: usize| view.annals.knows(f.item) && view.annals.state(f.item, at).present;
    f.wrong == Wrong::Ungiven && first.is_some_and(had)
}

/// `all` by the lines that tell of it ([`said`]), the most things first.
#[must_use]
pub fn gathered(view: &View<'_>, all: Vec<Fault>) -> Vec<Vec<Fault>> {
    let alike = Fault::alike(all);
    if alike.len() <= FEW {
        return alike;
    }
    let mut by: BTreeMap<_, Vec<Fault>> = BTreeMap::new();
    for f in alike.into_iter().flatten() {
        // Of what may be lacking each is told by itself.
        let lacks = match f.wrong {
            Wrong::Unfinished { need } => need,
            _ => 0,
        };
        let key = (view.kind_of(f.item), f.field, way(&f.wrong), lacks);
        by.entry(key).or_default().push(f);
    }
    let mut out: Vec<Vec<Fault>> = by.into_values().collect();
    out.sort_by_key(|all| std::cmp::Reverse(all.len()));
    out
}

/// One line of what was [`gathered`]: what is wrong with whom, and when. One thing is named,
/// several are counted.
#[must_use]
pub fn said(view: &View<'_>, refs: &Refs, words: &Words, all: &[Fault]) -> (String, String) {
    let Some(first) = all.first() else {
        return <(String, String)>::default();
    };
    let at = usize::from(first.months.first().unwrap_or(0));
    let kind = view.kind_of(first.item);
    let who = match all.len() {
        1 => called(view, words, first.item, at),
        n => count_of(&view.annals.schema, n, kind, None),
    };
    let when = if all.iter().all(|f| f.months == first.months) {
        let layers = &view.annals.layers;
        first.months.said(layers.len(), |l| month(&layers[l]))
    } else {
        "starting in different months".to_owned()
    };
    // What is wrong with each of several by itself is said of them all.
    let each = all.len() > 1 && {
        use Wrong::{NoModel, Unfinished, Ungiven};
        matches!(first.wrong, Ungiven | NoModel | Unfinished { .. })
    };
    let alike = |f: &Fault| (f.field, &f.wrong) == (first.field, &first.wrong);
    if !each && all.iter().all(alike) {
        return (format!("{who}: {}", first.say(view, refs, words)), when);
    }
    let field = first
        .field
        .map(|f| words.field(view, kind, view.name(f), at));
    let field = field.unwrap_or_else(|| "it".to_owned());
    let what: BTreeSet<&Wrong> = all.iter().map(|f| &f.wrong).collect();
    let things = match what.len() {
        1 => "missing content".to_owned(),
        n => format!("{} missing entries", number(n)),
    };
    let what = match first.wrong {
        Wrong::NotThere { .. } => format!("{field} refers to {things}"),
        Wrong::NotInGame { .. } => format!(
            "{field} is set to something that isn't in the game at \
                                            that time"
        ),
        Wrong::NotInFiles { .. } => {
            format!("{field} is set to something that isn't in the DAT files at that time")
        }
        Wrong::Apart { .. } => format!("{field} links to other landblocks"),
        Wrong::Misnamed { .. } => format!(
            "{field} doesn't match the name of the content it \
                                           belongs to"
        ),
        Wrong::Twice { .. } => "duplicates at the same position".to_owned(),
        Wrong::Ungiven => ungiven(&view.annals.schema, kind, true).to_owned(),
        Wrong::NoModel => no_model(view, words, (kind, at), true),
        Wrong::Unfinished { need } => unfinished(view, words, (kind, at), need, true),
    };
    (format!("{who}: {what}"), when)
}

/// In which way something is wrong.
const fn way(wrong: &Wrong) -> u8 {
    match wrong {
        Wrong::NotThere { .. } => 0,
        Wrong::NotInGame { .. } => 1,
        Wrong::Apart { .. } => 2,
        Wrong::Misnamed { .. } => 3,
        Wrong::Twice { .. } => 4,
        Wrong::Ungiven => 5,
        Wrong::NotInFiles { .. } => 6,
        Wrong::NoModel => 7,
        Wrong::Unfinished { .. } => 8,
    }
}
